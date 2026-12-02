//! The scene, rendered into a texture that the editor's viewport shows.

use kinetic_render::{wgpu, Frame, Gpu, Renderer, TARGET_FORMAT};

/// The same bytes as [`TARGET_FORMAT`], read without sRGB decoding.
const SHOWN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// A texture the size of the viewport, registered with egui under one id for its whole
/// life, so the user interface can refer to it before it is drawn into.
pub(crate) struct SceneTexture {
    renderer: Renderer,
    target: Option<Target>,
    id: Option<egui::TextureId>,
}

struct Target {
    view: wgpu::TextureView,
    size: (u32, u32),
}

impl std::fmt::Debug for SceneTexture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SceneTexture")
            .field("size", &self.target.as_ref().map(|t| t.size))
            .finish_non_exhaustive()
    }
}

impl SceneTexture {
    pub fn new(gpu: &Gpu) -> Self {
        Self { renderer: Renderer::new(&gpu.device, TARGET_FORMAT), target: None, id: None }
    }

    /// The egui texture, once the scene has been drawn at least once.
    pub fn id(&self) -> Option<egui::TextureId> {
        self.id
    }

    /// Encodes drawing the average of `frames` (one, or motion blur samples) into the
    /// texture at `size` pixels (both non-zero), resizing it first if needed. Returns true when the texture was just registered with egui, so
    /// the user interface has not shown it yet and needs another frame.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        ui_renderer: &mut egui_wgpu::Renderer,
        encoder: &mut wgpu::CommandEncoder,
        size: (u32, u32),
        frames: &[Frame],
    ) -> bool {
        let mut first = false;
        if self.target.as_ref().is_none_or(|t| t.size != size) {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kinetic viewport"),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: TARGET_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[SHOWN_FORMAT],
            });
            // The renderer writes through an sRGB view, so it blends in linear light and
            // stores sRGB bytes. egui treats texture samples as already gamma-encoded, so it
            // reads the same bytes through a plain view; through the sRGB view it would
            // decode them once more and show the scene too dark.
            let view = texture.create_view(&Default::default());
            let shown = texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(SHOWN_FORMAT),
                ..Default::default()
            });
            // The texture is shown pixel for pixel, so the filter never matters much;
            // linear keeps it smooth during the one frame a resize may stretch it.
            let filter = wgpu::FilterMode::Linear;
            match self.id {
                Some(id) => ui_renderer.update_egui_texture_from_wgpu_texture(
                    &gpu.device,
                    &shown,
                    filter,
                    id,
                ),
                None => {
                    self.id =
                        Some(ui_renderer.register_native_texture(&gpu.device, &shown, filter));
                    first = true;
                }
            }
            self.target = Some(Target { view, size });
        }
        if let Some(target) = &self.target {
            let (device, queue) = (&gpu.device, &gpu.queue);
            self.renderer.draw_average(device, queue, encoder, &target.view, size, frames);
        }
        first
    }
}
