//! The pipeline: triangles painted with a solid colour or an image, in one pass.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::textures::TextureCache;
use crate::{Frame, Paint};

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

/// Draws [`Frame`]s into a texture view. Owns the pipeline, the multisampled buffer and
/// the image textures; does not own the target, so the same renderer serves windows,
/// exports and tests.
pub struct Renderer {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    camera: wgpu::Buffer,
    globals: wgpu::BindGroupLayout,
    images: wgpu::BindGroupLayout,
    textures: Option<TextureCache>,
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
        let camera = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kinetic camera"),
            size: std::mem::size_of::<Camera>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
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
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("kinetic paint"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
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
                module: &shader,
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
        });
        Self { format, pipeline, camera, globals, images, textures: None, msaa: None }
    }

    fn msaa_view(&mut self, device: &wgpu::Device, size: (u32, u32)) -> &wgpu::TextureView {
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
        // Just set above when it was missing.
        &self.msaa.as_ref().expect("msaa target exists").view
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

    /// Encodes one pass that clears `target` and draws `frame` into it.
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
        // Scene units to clip space: the visible rectangle spans [-1, 1] on both axes.
        let camera = Camera {
            scale: [(2.0 / frame.size.x) as f32, (2.0 / frame.size.y) as f32],
            _pad: [0.0; 2],
        };
        queue.write_buffer(&self.camera, 0, bytemuck::bytes_of(&camera));

        let layout = self.images.clone();
        let textures =
            self.textures.get_or_insert_with(|| TextureCache::new(device, queue, layout));
        textures.begin();

        // One run of indices per stretch of items sharing a texture, in drawing order.
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let mut paints: Vec<GpuPaint> = Vec::new();
        let mut runs: Vec<(Option<&kinetic_core::ImageData>, std::ops::Range<u32>)> = Vec::new();
        for item in &frame.items {
            let (paint, image) = match &item.paint {
                Paint::Solid => {
                    (GpuPaint::new(SOLID, item.offset, kinetic_core::DMat2::IDENTITY), None)
                }
                Paint::Image { data, size, inverse } => {
                    textures.prepare(device, queue, data);
                    let mut paint = GpuPaint::new(IMAGE, item.offset, *inverse);
                    paint.a = [size.x as f32, size.y as f32];
                    (paint, Some(&**data))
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
            let end = indices.len() as u32;
            match runs.last_mut() {
                Some((last, range)) if last.map(|i| i.hash()) == image.map(|i| i.hash()) => {
                    range.end = end
                }
                _ => runs.push((image, start..end)),
            }
        }
        if paints.is_empty() {
            // Storage bindings may not be empty.
            paints.push(Zeroable::zeroed());
        }
        let make = |label, contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        let paint_buffer =
            make("kinetic paints", bytemuck::cast_slice(&paints), wgpu::BufferUsages::STORAGE);
        let globals = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kinetic globals"),
            layout: &self.globals,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.camera.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: paint_buffer.as_entire_binding() },
            ],
        });
        let buffers = (!indices.is_empty()).then(|| {
            (
                make(
                    "kinetic vertices",
                    bytemuck::cast_slice(&vertices),
                    wgpu::BufferUsages::VERTEX,
                ),
                make("kinetic indices", bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            )
        });

        let bg = frame.background;
        let clear = wgpu::Color {
            r: f64::from(bg.r),
            g: f64::from(bg.g),
            b: f64::from(bg.b),
            a: f64::from(bg.a),
        };
        let msaa = self.msaa_view(device, size).clone();
        let textures = self.textures.as_ref().expect("made above");
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("kinetic frame"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &msaa,
                depth_slice: None,
                resolve_target: Some(target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    // The multisampled buffer is resolved into the target and not reused.
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if let Some((vertex_buffer, index_buffer)) = &buffers {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &globals, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for (image, range) in runs {
                let group = image.map_or(textures.white(), |i| textures.get(i));
                pass.set_bind_group(1, group, &[]);
                pass.draw_indexed(range, 0, 0..1);
            }
        }
    }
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
