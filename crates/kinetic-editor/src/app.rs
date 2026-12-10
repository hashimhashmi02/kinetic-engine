//! The editor window: winit events, the GPU, and egui drawn over the scene's texture. The
//! editor itself (state and layout) lives in [`crate::editor`].

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use kinetic_core::Timeline;
use kinetic_reload::{ReloadEvent, Reloader, SceneCrate};
use kinetic_render::wgpu;
use kinetic_render::{AdapterChoice, Gpu, MeshCache};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

use crate::editor::{Editor, Status};
use crate::settings::{Settings, WindowPlace};
use crate::sound::Sound;
use crate::viewport::SceneTexture;
use crate::EditorError;

struct View {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    scene: SceneTexture,
    /// Meshes from the last frame; nodes whose geometry did not change reuse them.
    meshes: MeshCache,
    egui: egui_winit::State,
    egui_renderer: egui_wgpu::Renderer,
}

struct App {
    instance: wgpu::Instance,
    title: String,
    editor: Editor,
    /// Loaded at start, saved when the window closes.
    settings: Settings,
    view: Option<View>,
    error: Option<EditorError>,
    /// Kept alive so the scene keeps being watched; dropped when the window closes.
    _reloader: Option<Reloader>,
    /// The scene's soundtrack, played with the playhead.
    sound: Sound,
    /// The scene crate's folder, which its soundtrack path is relative to.
    scene_dir: PathBuf,
}

impl App {
    /// Asks for the soundtrack the current timeline names, if any.
    fn load_sound(&mut self) {
        let path = self.editor.timeline.as_ref().and_then(|t| t.soundtrack.as_ref());
        self.sound.want(path.map(|p| self.scene_dir.join(p)));
        self.editor.sound = self.sound.state.clone();
    }
}

impl View {
    fn new(
        event_loop: &ActiveEventLoop,
        instance: &wgpu::Instance,
        title: &str,
        place: Option<WindowPlace>,
    ) -> Result<Self, EditorError> {
        let mut attributes = Window::default_attributes().with_title(title);
        // Where it was last time, if that is still on a screen. Otherwise 80% of the
        // screen, centred: a fixed logical size could fill a scaled laptop screen entirely
        // and push the title bar, with its minimize button, off screen.
        let on_screen = |p: &WindowPlace| {
            let (x, y) = (p.x + 40, p.y + 20);
            event_loop.available_monitors().any(|m| {
                let (at, size) = (m.position(), m.size());
                x >= at.x
                    && y >= at.y
                    && x < at.x + size.width as i32
                    && y < at.y + size.height as i32
            })
        };
        match (place.filter(on_screen), event_loop.primary_monitor()) {
            (Some(p), _) => {
                attributes = attributes
                    .with_inner_size(PhysicalSize::new(p.width.max(320), p.height.max(240)))
                    .with_position(PhysicalPosition::new(p.x, p.y))
                    .with_maximized(p.maximized);
            }
            (None, Some(monitor)) => {
                let (screen, origin) = (monitor.size(), monitor.position());
                let size = PhysicalSize::new(
                    (f64::from(screen.width) * 0.8) as u32,
                    (f64::from(screen.height) * 0.8) as u32,
                );
                let x = origin.x + (screen.width.saturating_sub(size.width) / 2) as i32;
                let y = origin.y + (screen.height.saturating_sub(size.height) / 2) as i32;
                attributes =
                    attributes.with_inner_size(size).with_position(PhysicalPosition::new(x, y));
            }
            (None, None) => {
                attributes = attributes.with_inner_size(LogicalSize::new(1280.0, 800.0))
            }
        }
        let window = Arc::new(
            event_loop.create_window(attributes).map_err(|e| EditorError::Window(e.to_string()))?,
        );
        let surface = instance
            .create_surface(window.clone())
            .map_err(|e| EditorError::Window(e.to_string()))?;
        let gpu =
            pollster::block_on(Gpu::request(instance, AdapterChoice::from_env(), Some(&surface)))
                .map_err(EditorError::Render)?;

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1))
            .ok_or_else(|| EditorError::Window("surface is not supported by the adapter".into()))?;
        config.present_mode = wgpu::PresentMode::AutoVsync;
        surface.configure(&gpu.device, &config);

        let context = egui::Context::default();
        // Dark whatever the system says: the scene is the bright thing on screen.
        context.set_theme(egui::Theme::Dark);
        let egui = egui_winit::State::new(
            context,
            egui::ViewportId::ROOT,
            &window,
            Some(window.scale_factor() as f32),
            window.theme(),
            Some(gpu.device.limits().max_texture_dimension_2d as usize),
        );
        let egui_renderer = egui_wgpu::Renderer::new(
            &gpu.device,
            config.format,
            egui_wgpu::RendererOptions::default(),
        );
        let scene = SceneTexture::new(&gpu);
        let meshes = MeshCache::new();
        Ok(Self { window, surface, config, gpu, scene, meshes, egui, egui_renderer })
    }
}

impl ApplicationHandler<ReloadEvent> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.view.is_none() {
            match View::new(event_loop, &self.instance, &self.title, self.settings.window) {
                Ok(view) => self.view = Some(view),
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(view) = self.view.as_mut() else { return };
        let response = view.egui.on_window_event(&view.window, &event);
        match event {
            WindowEvent::CloseRequested => {
                self.editor.remember(&mut self.settings);
                let size = view.window.inner_size();
                if let Ok(at) = view.window.outer_position() {
                    self.settings.window = Some(WindowPlace {
                        x: at.x,
                        y: at.y,
                        width: size.width,
                        height: size.height,
                        maximized: view.window.is_maximized(),
                    });
                }
                self.settings.save();
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                view.config.width = size.width.max(1);
                view.config.height = size.height.max(1);
                view.surface.configure(&view.gpu.device, &view.config);
                view.window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                self.editor.transport.tick();
                let t = &self.editor.transport;
                self.sound.update(t.time, t.playing, t.speed, self.editor.muted);
                if self.editor.sound != self.sound.state {
                    self.editor.sound = self.sound.state.clone();
                }
                let again = view.redraw(&mut self.editor);
                if again || self.editor.transport.playing || self.editor.animating() {
                    view.window.request_redraw();
                }
            }
            _ if response.repaint => view.window.request_redraw(),
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: ReloadEvent) {
        match event {
            ReloadEvent::Building => self.editor.status = Status::Building,
            ReloadEvent::Loaded { timeline, took } => {
                eprintln!("kinetic: scene loaded in {:.2} s", took.as_secs_f64());
                self.editor.load(*timeline);
                self.load_sound();
                self.editor.status = Status::Reloaded { took, at: Instant::now() };
            }
            ReloadEvent::Failed(text) => {
                eprintln!("kinetic: build failed, the previous version keeps playing\n{text}");
                self.editor.status = Status::Failed(text);
            }
        }
        if let Some(view) = &self.view {
            view.window.request_redraw();
        }
    }
}

impl View {
    /// Draws one frame of the whole window. Returns true when another frame is needed to
    /// show what this one prepared.
    fn redraw(&mut self, editor: &mut Editor) -> bool {
        let surface_texture = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => frame,
            // Minimised, resized mid-frame or lost: reconfigure and try on the next redraw.
            _ => {
                self.surface.configure(&self.gpu.device, &self.config);
                return false;
            }
        };
        let target = surface_texture.texture.create_view(&Default::default());
        let size = (self.config.width, self.config.height);

        // The interface first: it decides where the viewport is.
        let input = self.egui.take_egui_input(&self.window);
        let context = self.egui.egui_ctx().clone();
        let scene_id = self.scene.id();
        let output = context.run_ui(input, |ui| editor.ui(ui, scene_id));
        self.egui.handle_platform_output(&self.window, output.platform_output);
        let jobs = context.tessellate(output.shapes, output.pixels_per_point);
        let screen = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [size.0, size.1],
            pixels_per_point: output.pixels_per_point,
        };

        let (device, queue) = (&self.gpu.device, &self.gpu.queue);
        let mut encoder = device.create_command_encoder(&Default::default());

        // Then the scene, at the viewport's size in pixels.
        let pixels = editor.viewport.size() * output.pixels_per_point;
        let viewport = (pixels.x.round() as u32, pixels.y.round() as u32);
        let mut again = false;
        if viewport.0 > 0 && viewport.1 > 0 {
            let frames = editor.frames(viewport, &mut self.meshes);
            again = self.scene.draw(
                &self.gpu,
                &mut self.egui_renderer,
                &mut encoder,
                viewport,
                &frames,
            );
        }

        // egui insists every texture change is consumed, so drain rather than borrow.
        let mut textures = output.textures_delta;
        for (id, deltas) in textures.set.drain() {
            for delta in &deltas {
                self.egui_renderer.update_texture(device, queue, id, delta);
            }
        }
        let extra = self.egui_renderer.update_buffers(device, queue, &mut encoder, &jobs, &screen);
        {
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kinetic ui"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            self.egui_renderer.render(&mut pass, &jobs, &screen);
        }
        for id in textures.free.drain() {
            self.egui_renderer.free_texture(&id);
        }
        queue.submit(extra.into_iter().chain([encoder.finish()]));
        self.window.pre_present_notify();
        queue.present(surface_texture);
        again
    }
}

fn event_loop() -> Result<EventLoop<ReloadEvent>, EditorError> {
    let event_loop = EventLoop::<ReloadEvent>::with_user_event()
        .build()
        .map_err(|e| EditorError::Window(e.to_string()))?;
    event_loop.set_control_flow(ControlFlow::Wait);
    Ok(event_loop)
}

fn drive(event_loop: EventLoop<ReloadEvent>, mut app: App) -> Result<(), EditorError> {
    event_loop.run_app(&mut app).map_err(|e| EditorError::Window(e.to_string()))?;
    app.error.map_or(Ok(()), Err)
}

fn instance(event_loop: &EventLoop<ReloadEvent>) -> wgpu::Instance {
    let mut descriptor = wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(
        event_loop.owned_display_handle(),
    ));
    // On Windows the window presents through DX12 unless WGPU_BACKEND says otherwise: a
    // Vulkan swapchain on a laptop with switchable graphics made the whole screen flicker.
    if cfg!(windows) && std::env::var_os("WGPU_BACKEND").is_none() {
        descriptor.backends = wgpu::Backends::DX12;
    }
    wgpu::Instance::new(descriptor)
}

/// Opens an editor window playing `timeline` on a loop and runs until it is closed.
pub fn run(timeline: Timeline) -> Result<(), EditorError> {
    let event_loop = event_loop()?;
    let settings = Settings::load();
    let mut editor = Editor::new(Some(timeline), Status::Ready);
    editor.restore(&settings);
    let mut app = App {
        instance: instance(&event_loop),
        title: "Kinetic".into(),
        editor,
        settings,
        view: None,
        error: None,
        _reloader: None,
        sound: Sound::default(),
        // Without a scene crate, a soundtrack path is read from the current folder.
        scene_dir: PathBuf::new(),
    };
    app.load_sound();
    drive(event_loop, app)
}

/// Opens an editor window on the scene crate in `dir`, and rebuilds and reloads it every
/// time one of its files is saved. Runs until the window is closed.
pub fn run_scene(dir: &Path) -> Result<(), EditorError> {
    let scene = SceneCrate::open(dir).map_err(|e| EditorError::Scene(e.to_string()))?;
    let event_loop = event_loop()?;
    let proxy = event_loop.create_proxy();
    let scratch = std::env::temp_dir().join("kinetic").join("scratch");
    let reloader =
        Reloader::start(scene, SceneCrate::default_target_dir(), scratch, move |event| {
            // Only fails once the window has closed, when nobody is listening.
            let _ = proxy.send_event(event);
        })
        .map_err(|e| EditorError::Scene(e.to_string()))?;
    let name = dir
        .canonicalize()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| dir.display().to_string());
    // Remember this scene, so `kinetic preview` alone opens it next time.
    let mut settings = Settings::load();
    settings.last_scene = dir.canonicalize().ok().map(|p| {
        let text = p.to_string_lossy();
        PathBuf::from(text.strip_prefix(r"\\?\").unwrap_or(&text))
    });
    settings.save();
    let mut editor = Editor::new(None, Status::Building).named(&name, dir);
    editor.restore(&settings);
    let app = App {
        instance: instance(&event_loop),
        title: format!("Kinetic: {name}"),
        editor,
        settings,
        view: None,
        error: None,
        _reloader: Some(reloader),
        sound: Sound::default(),
        scene_dir: dir.to_path_buf(),
    };
    drive(event_loop, app)
}
