//! The post stack: offscreen layers, separable Gaussian blur between ping-pong targets,
//! and compositing layers back onto a canvas.

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

/// Layers are drawn in half floats: linear light with room above 1 for glows, and no
/// banding when blurred.
pub(crate) const LAYER_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Most taps on either side of a blur's centre; wider blurs space their taps out.
const MAX_TAPS: i32 = 192;

/// How a composited layer meets what is under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Blend {
    /// Premultiplied "over".
    Over,
    /// Added on top, for glows and for summing motion blur samples.
    Add,
    /// Replaces what was there.
    Replace,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    direction: [i32; 2],
    radius: i32,
    step: i32,
    sigma: f32,
    factor: f32,
    _pad: [f32; 2],
}

/// The textures one level of layer nesting draws into: a multisampled canvas, and three
/// single-sample textures the canvas resolves into and blurs ping-pong between.
pub(crate) struct Targets {
    pub msaa: wgpu::TextureView,
    pub a: wgpu::TextureView,
    pub b: wgpu::TextureView,
    pub c: wgpu::TextureView,
    size: (u32, u32),
}

/// Pipelines and targets for fullscreen passes, made as they are first needed.
pub(crate) struct Post {
    module: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    composites: HashMap<(wgpu::TextureFormat, u32, Blend), wgpu::RenderPipeline>,
    blur: Option<wgpu::RenderPipeline>,
    /// One set per nesting depth.
    targets: Vec<Targets>,
    /// Sums motion blur samples.
    accumulator: Option<(wgpu::TextureView, (u32, u32))>,
}

impl Post {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("post.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kinetic post"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kinetic post"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        Self {
            module,
            layout,
            pipeline_layout,
            composites: HashMap::new(),
            blur: None,
            targets: Vec::new(),
            accumulator: None,
        }
    }

    /// The targets for layers at nesting `depth`, `size` pixels large.
    pub fn targets(&mut self, device: &wgpu::Device, depth: usize, size: (u32, u32)) -> &Targets {
        while self.targets.len() <= depth {
            self.targets.push(make_targets(device, size));
        }
        if self.targets[depth].size != size {
            self.targets[depth] = make_targets(device, size);
        }
        &self.targets[depth]
    }

    /// A single-sample float texture for summing motion blur samples.
    pub fn accumulator(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        if self.accumulator.as_ref().is_none_or(|(_, s)| *s != size) {
            let view = texture(device, size, 1, "kinetic accumulator");
            self.accumulator = Some((view, size));
        }
        self.accumulator.as_ref().map(|(view, _)| view.clone()).expect("made above")
    }

    fn bind(
        &self,
        device: &wgpu::Device,
        source: &wgpu::TextureView,
        params: Params,
    ) -> wgpu::BindGroup {
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("kinetic post params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kinetic post"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry { binding: 1, resource: buffer.as_entire_binding() },
            ],
        })
    }

    /// Draws `source` times `factor` over the whole of `pass`, whose target has `format`
    /// and `samples` samples per pixel.
    #[allow(clippy::too_many_arguments)]
    pub fn composite(
        &mut self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        source: &wgpu::TextureView,
        factor: f32,
        blend: Blend,
        format: wgpu::TextureFormat,
        samples: u32,
    ) {
        let group = self.bind(device, source, Params { factor, ..Zeroable::zeroed() });
        let (module, layout) = (&self.module, &self.pipeline_layout);
        let pipeline = self.composites.entry((format, samples, blend)).or_insert_with(|| {
            pipeline(device, module, layout, "fs_composite", format, samples, blend)
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Blurs `source` into `into` along one axis with a Gaussian of `sigma` pixels.
    pub fn blur(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        source: &wgpu::TextureView,
        into: &wgpu::TextureView,
        horizontal: bool,
        sigma: f32,
    ) {
        let reach = (3.0 * sigma).ceil() as i32;
        let step = (reach + MAX_TAPS - 1) / MAX_TAPS;
        let params = Params {
            direction: if horizontal { [1, 0] } else { [0, 1] },
            radius: reach / step.max(1) * step.max(1),
            step: step.max(1),
            sigma,
            factor: 1.0,
            _pad: [0.0; 2],
        };
        let group = self.bind(device, source, params);
        let (module, layout) = (&self.module, &self.pipeline_layout);
        let pipeline = self.blur.get_or_insert_with(|| {
            pipeline(device, module, layout, "fs_blur", LAYER_FORMAT, 1, Blend::Replace)
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kinetic blur"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: into,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn texture(
    device: &wgpu::Device,
    size: (u32, u32),
    samples: u32,
    label: &str,
) -> wgpu::TextureView {
    let usage = if samples > 1 {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
    };
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: LAYER_FORMAT,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn make_targets(device: &wgpu::Device, size: (u32, u32)) -> Targets {
    Targets {
        msaa: texture(device, size, crate::SAMPLE_COUNT, "kinetic layer msaa"),
        a: texture(device, size, 1, "kinetic layer"),
        b: texture(device, size, 1, "kinetic layer ping"),
        c: texture(device, size, 1, "kinetic layer pong"),
        size,
    }
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    entry: &str,
    format: wgpu::TextureFormat,
    samples: u32,
    blend: Blend,
) -> wgpu::RenderPipeline {
    let blend = match blend {
        Blend::Over => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        Blend::Add => Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        Blend::Replace => None,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
