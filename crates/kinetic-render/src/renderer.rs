//! The renderer: painted triangles (solid colours and images), drawn in order onto a
//! multisampled canvas, with stretches of items drawn on their own layers for blur and
//! glow, and frames averaged for motion blur.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::post::{Blend, Post, LAYER_FORMAT};
use crate::textures::TextureCache;
use crate::{Frame, Layer, Paint};

/// Samples per pixel for antialiasing.
pub const SAMPLE_COUNT: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 2],
    color: [f32; 4],
    /// Index of the item's entry in the paint buffer.
    paint: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Camera {
    scale: [f32; 2],
    _pad: [f32; 2],
}

/// How the fragments of one item are coloured; matches `Paint` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct GpuPaint {
    /// Scene offset to node space: the columns of the inverse of the node's 2x2 transform.
    inverse: [f32; 4],
    /// The node's origin in scene units.
    origin: [f32; 2],
    kind: u32,
    count: u32,
    /// Image: its size. Later paints use these for their own geometry.
    a: [f32; 2],
    b: [f32; 2],
    stops: [[f32; 4]; 8],
    offsets: [[f32; 4]; 2],
}

const SOLID: u32 = 0;
const LINEAR: u32 = 1;
const RADIAL: u32 = 2;
const IMAGE: u32 = 3;

impl GpuPaint {
    fn new(kind: u32, origin: kinetic_core::DVec2, inverse: kinetic_core::DMat2) -> Self {
        let (x, y) = (inverse.x_axis, inverse.y_axis);
        Self {
            inverse: [x.x as f32, x.y as f32, y.x as f32, y.y as f32],
            origin: [origin.x as f32, origin.y as f32],
            kind,
            ..Zeroable::zeroed()
        }
    }
}

struct Msaa {
    view: wgpu::TextureView,
    size: (u32, u32),
}

/// A frame's geometry uploaded for drawing.
struct Prepared {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    globals: wgpu::BindGroup,
    /// Each item's stretch of the index buffer and the image it shows, if any.
    items: Vec<(Range<u32>, Option<u64>)>,
}

/// Where a stretch of items is drawn: a multisampled canvas that resolves into `resolve`.
#[derive(Clone)]
struct Canvas {
    msaa: wgpu::TextureView,
    resolve: wgpu::TextureView,
    format: wgpu::TextureFormat,
    clear: wgpu::Color,
}

/// Draws [`Frame`]s into a texture view. Owns its pipelines, the multisampled buffer, the
/// layer targets and the image textures; does not own the target, so the same renderer
/// serves windows, exports and tests.
pub struct Renderer {
    format: wgpu::TextureFormat,
    shader: wgpu::ShaderModule,
    pipeline_layout: wgpu::PipelineLayout,
    /// Paint pipelines for the target's format and for layers.
    paint: wgpu::RenderPipeline,
    paint_layer: Option<wgpu::RenderPipeline>,
    globals: wgpu::BindGroupLayout,
    images: wgpu::BindGroupLayout,
    textures: Option<TextureCache>,
    post: Option<Post>,
    msaa: Option<Msaa>,
}

impl std::fmt::Debug for Renderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Renderer").field("format", &self.format).finish_non_exhaustive()
    }
}

impl Renderer {
    /// Builds the pipeline for targets of `format`.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let globals = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kinetic globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let images = image_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kinetic paint"),
            bind_group_layouts: &[Some(&globals), Some(&images)],
            immediate_size: 0,
        });
        let paint = paint_pipeline(device, &shader, &pipeline_layout, format);
        Self {
            format,
            shader,
            pipeline_layout,
            paint,
            paint_layer: None,
            globals,
            images,
            textures: None,
            post: None,
            msaa: None,
        }
    }

    fn msaa_view(&mut self, device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        if self.msaa.as_ref().is_none_or(|m| m.size != size) {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kinetic msaa"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: SAMPLE_COUNT,
                dimension: wgpu::TextureDimension::D2,
                format: self.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            self.msaa = Some(Msaa { view: texture.create_view(&Default::default()), size });
        }
        self.msaa.as_ref().map(|m| m.view.clone()).expect("made above")
    }

    /// Images decoded into textures since the renderer was made. A frame that shows the
    /// same images as the one before decodes nothing.
    pub fn images_decoded(&self) -> u64 {
        self.textures.as_ref().map_or(0, TextureCache::decoded)
    }

    /// Image textures held.
    pub fn images_held(&self) -> usize {
        self.textures.as_ref().map_or(0, TextureCache::len)
    }

    /// Encodes drawing `frame` into `target`, cleared to the frame's background.
    ///
    /// `target` must be a single-sample view of this renderer's format, `size` pixels
    /// large (both non-zero).
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        frame: &Frame,
    ) {
        let prepared = self.prepare(device, queue, frame);
        let canvas = Canvas {
            msaa: self.msaa_view(device, size),
            resolve: target.clone(),
            format: self.format,
            clear: color(frame.background),
        };
        let layers = sorted_layers(frame);
        self.span(
            device,
            encoder,
            &prepared,
            frame,
            &canvas,
            0..frame.items.len(),
            &layers,
            0,
            size,
        );
    }

    /// Encodes the average of `frames` into `target`: motion blur, when they are the same
    /// scene at moments spread across a shutter interval. One frame draws as [`Self::draw`].
    #[allow(clippy::too_many_arguments)]
    pub fn draw_average(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        size: (u32, u32),
        frames: &[Frame],
    ) {
        match frames {
            [] => {}
            [frame] => self.draw(device, queue, encoder, target, size, frame),
            _ => {
                let accumulator = self.post(device).accumulator(device, size);
                let share = 1.0 / frames.len() as f32;
                for (k, frame) in frames.iter().enumerate() {
                    let prepared = self.prepare(device, queue, frame);
                    let t = self.post(device).targets(device, 0, size);
                    let canvas = Canvas {
                        msaa: t.msaa.clone(),
                        resolve: t.a.clone(),
                        format: LAYER_FORMAT,
                        clear: color(frame.background),
                    };
                    let sample = t.a.clone();
                    let layers = sorted_layers(frame);
                    let all = 0..frame.items.len();
                    self.span(device, encoder, &prepared, frame, &canvas, all, &layers, 1, size);
                    let load = if k == 0 {
                        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                    } else {
                        wgpu::LoadOp::Load
                    };
                    let mut pass = begin(encoder, &accumulator, None, load, "kinetic accumulate");
                    self.post(device).composite(
                        device,
                        &mut pass,
                        &sample,
                        share,
                        Blend::Add,
                        LAYER_FORMAT,
                        1,
                    );
                }
                let format = self.format;
                let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
                let mut pass = begin(encoder, target, None, clear, "kinetic average");
                self.post(device).composite(
                    device,
                    &mut pass,
                    &accumulator,
                    1.0,
                    Blend::Replace,
                    format,
                    1,
                );
            }
        }
    }

    fn post(&mut self, device: &wgpu::Device) -> &mut Post {
        self.post.get_or_insert_with(|| Post::new(device))
    }

    /// Uploads `frame`'s geometry and paints, and any images it shows.
    fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &Frame) -> Prepared {
        let layout = self.images.clone();
        let textures =
            self.textures.get_or_insert_with(|| TextureCache::new(device, queue, layout));
        textures.begin();
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut paints: Vec<GpuPaint> = Vec::new();
        let mut items = Vec::with_capacity(frame.items.len());
        for item in &frame.items {
            let (paint, image) = match &item.paint {
                Paint::Solid => {
                    (GpuPaint::new(SOLID, item.offset, kinetic_core::DMat2::IDENTITY), None)
                }
                Paint::Gradient { gradient, inverse } => {
                    let (kind, a, b) = match gradient.kind {
                        kinetic_core::GradientKind::Linear { from, to } => (LINEAR, from, to),
                        kinetic_core::GradientKind::Radial { center, radius } => {
                            (RADIAL, center, kinetic_core::DVec2::new(radius, 0.0))
                        }
                    };
                    let mut paint = GpuPaint::new(kind, item.offset, *inverse);
                    paint.a = [a.x as f32, a.y as f32];
                    paint.b = [b.x as f32, b.y as f32];
                    paint.count = gradient.stops().len() as u32;
                    for (i, stop) in gradient.stops().iter().enumerate() {
                        paint.stops[i] = stop.color.to_array();
                        paint.offsets[i / 4][i % 4] = stop.offset as f32;
                    }
                    (paint, None)
                }
                Paint::Image { data, size, inverse } => {
                    textures.prepare(device, queue, data);
                    let mut paint = GpuPaint::new(IMAGE, item.offset, *inverse);
                    paint.a = [size.x as f32, size.y as f32];
                    (paint, Some(data.hash()))
                }
            };
            let index = paints.len() as u32;
            paints.push(paint);
            let base = vertices.len() as u32;
            let color = item.color.to_array();
            let (ox, oy) = (item.offset.x as f32, item.offset.y as f32);
            vertices.extend(item.mesh.vertices.iter().map(|v| Vertex {
                position: [v[0] + ox, v[1] + oy],
                color,
                paint: index,
            }));
            let start = indices.len() as u32;
            indices.extend(item.mesh.indices.iter().map(|i| base + i));
            items.push((start..indices.len() as u32, image));
        }
        // Buffers and bindings may not be empty.
        if paints.is_empty() {
            paints.push(Zeroable::zeroed());
        }
        vertices.push(Zeroable::zeroed());
        indices.push(0);
        let make = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        // Scene units to clip space: the visible rectangle spans [-1, 1] on both axes.
        let camera = Camera {
            scale: [(2.0 / frame.size.x) as f32, (2.0 / frame.size.y) as f32],
            _pad: [0.0; 2],
        };
        let camera =
            make("kinetic camera", bytemuck::bytes_of(&camera), wgpu::BufferUsages::UNIFORM);
        let paints =
            make("kinetic paints", bytemuck::cast_slice(&paints), wgpu::BufferUsages::STORAGE);
        let globals = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kinetic globals"),
            layout: &self.globals,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: camera.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: paints.as_entire_binding() },
            ],
        });
        Prepared {
            vertices: make(
                "kinetic vertices",
                bytemuck::cast_slice(&vertices),
                wgpu::BufferUsages::VERTEX,
            ),
            indices: make(
                "kinetic indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            globals,
            items,
        }
    }

    /// Draws items `range` onto `canvas`, drawing each layer among them on its own at
    /// nesting `depth`, changing it, and compositing it back in its place. `layers` are
    /// those inside `range`, sorted so a layer comes before the layers it contains.
    #[allow(clippy::too_many_arguments)]
    fn span(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        prepared: &Prepared,
        frame: &Frame,
        canvas: &Canvas,
        range: Range<usize>,
        layers: &[Layer],
        depth: usize,
        size: (u32, u32),
    ) {
        let pixels_per_unit = (f64::from(size.0) / frame.size.x) as f32;
        let mut cursor = range.start;
        let mut first = true;
        let mut i = 0;
        while i < layers.len() {
            let layer = layers[i];
            let mut j = i + 1;
            while j < layers.len() && layers[j].end <= layer.end {
                j += 1;
            }
            self.items_pass(device, encoder, prepared, canvas, cursor..layer.start, first, false);
            first = false;

            let t = self.post(device).targets(device, depth, size);
            let (a, b, c, msaa) = (t.a.clone(), t.b.clone(), t.c.clone(), t.msaa.clone());
            let inner = Canvas {
                msaa,
                resolve: a.clone(),
                format: LAYER_FORMAT,
                clear: wgpu::Color::TRANSPARENT,
            };
            self.span(
                device,
                encoder,
                prepared,
                frame,
                &inner,
                layer.start..layer.end,
                &layers[i + 1..j],
                depth + 1,
                size,
            );

            // Blur the layer a -> b -> c, then the glow off whatever the base is.
            let post = self.post(device);
            let (mut base, mut spare) = (a, (b, c));
            if layer.blur > 0.0 {
                let sigma = layer.blur as f32 * pixels_per_unit;
                post.blur(device, encoder, &base, &spare.0, true, sigma);
                post.blur(device, encoder, &spare.0, &spare.1, false, sigma);
                (base, spare) = (spare.1.clone(), (spare.0.clone(), base.clone()));
            }
            let glow = if layer.glow > 0.0 {
                let sigma = layer.glow_radius as f32 * pixels_per_unit;
                if sigma > 0.0 {
                    post.blur(device, encoder, &base, &spare.0, true, sigma);
                    post.blur(device, encoder, &spare.0, &spare.1, false, sigma);
                    Some(spare.1.clone())
                } else {
                    Some(base.clone())
                }
            } else {
                None
            };
            let mut pass =
                begin(encoder, &canvas.msaa, None, wgpu::LoadOp::Load, "kinetic composite");
            post.composite(device, &mut pass, &base, 1.0, Blend::Over, canvas.format, SAMPLE_COUNT);
            if let Some(glow) = glow {
                let strength = layer.glow as f32;
                post.composite(
                    device,
                    &mut pass,
                    &glow,
                    strength,
                    Blend::Add,
                    canvas.format,
                    SAMPLE_COUNT,
                );
            }
            drop(pass);
            cursor = layer.end;
            i = j;
        }
        self.items_pass(device, encoder, prepared, canvas, cursor..range.end, first, true);
    }

    /// One pass drawing items `range` onto `canvas`: clearing it first or loading what is
    /// there, and resolving it at the end or keeping it for more.
    #[allow(clippy::too_many_arguments)]
    fn items_pass(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        prepared: &Prepared,
        canvas: &Canvas,
        range: Range<usize>,
        clear: bool,
        resolve: bool,
    ) {
        if range.is_empty() && !clear && !resolve {
            return;
        }
        if canvas.format == LAYER_FORMAT && self.paint_layer.is_none() {
            let pipeline =
                paint_pipeline(device, &self.shader, &self.pipeline_layout, LAYER_FORMAT);
            self.paint_layer = Some(pipeline);
        }
        let load = if clear { wgpu::LoadOp::Clear(canvas.clear) } else { wgpu::LoadOp::Load };
        let resolve_target = resolve.then_some(&canvas.resolve);
        let mut pass = begin(encoder, &canvas.msaa, resolve_target, load, "kinetic items");
        if range.is_empty() {
            return;
        }
        let pipeline = if canvas.format == LAYER_FORMAT {
            self.paint_layer.as_ref().expect("made above")
        } else {
            &self.paint
        };
        let textures = self.textures.as_ref().expect("prepared");
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &prepared.globals, &[]);
        pass.set_vertex_buffer(0, prepared.vertices.slice(..));
        pass.set_index_buffer(prepared.indices.slice(..), wgpu::IndexFormat::Uint32);
        // Consecutive items with the same texture draw in one call.
        let mut run: Option<(Option<u64>, Range<u32>)> = None;
        for (indices, image) in &prepared.items[range] {
            match &mut run {
                Some((last, r)) if last == image => r.end = indices.end,
                _ => {
                    if let Some((image, r)) = run.take() {
                        pass.set_bind_group(1, textures.get(image), &[]);
                        pass.draw_indexed(r, 0, 0..1);
                    }
                    run = Some((*image, indices.clone()));
                }
            }
        }
        if let Some((image, r)) = run {
            pass.set_bind_group(1, textures.get(image), &[]);
            pass.draw_indexed(r, 0, 0..1);
        }
    }
}

/// The frame's layers in drawing order: by first item, a layer before the ones it holds.
/// Layers that would cross another's edge are dropped.
fn sorted_layers(frame: &Frame) -> Vec<Layer> {
    let mut layers: Vec<Layer> = frame
        .layers
        .iter()
        .copied()
        .filter(|l| l.start < l.end && l.end <= frame.items.len())
        .collect();
    layers.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    let mut kept: Vec<Layer> = Vec::with_capacity(layers.len());
    let mut open: Vec<Layer> = Vec::new();
    for layer in layers {
        while open.last().is_some_and(|o| o.end <= layer.start) {
            open.pop();
        }
        if open.last().is_none_or(|o| layer.end <= o.end) {
            open.push(layer);
            kept.push(layer);
        }
    }
    kept
}

fn color(c: kinetic_core::LinearRgba) -> wgpu::Color {
    wgpu::Color { r: f64::from(c.r), g: f64::from(c.g), b: f64::from(c.b), a: f64::from(c.a) }
}

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    resolve: Option<&wgpu::TextureView>,
    load: wgpu::LoadOp<wgpu::Color>,
    label: &str,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: resolve,
            ops: wgpu::Operations {
                load,
                // A resolved canvas is not read again; one with more to come is kept.
                store: if resolve.is_some() {
                    wgpu::StoreOp::Discard
                } else {
                    wgpu::StoreOp::Store
                },
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

fn paint_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kinetic paint"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x4, 2 => Uint32],
            })],
        },
        primitive: wgpu::PrimitiveState {
            // 2D shapes have no back faces; tessellators do not promise a winding.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState { count: SAMPLE_COUNT, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The layout of the image bind group: a texture and a filtering sampler.
fn image_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("kinetic image"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}
