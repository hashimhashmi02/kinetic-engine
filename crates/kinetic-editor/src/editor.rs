//! The editor's state and its user interface, free of any window or GPU so it can be driven
//! in tests: a viewport in the middle, the timeline below it and the inspector beside it.

use std::time::{Duration, Instant};

use kinetic_core::color::palette;
use kinetic_core::{DVec2, Timeline};
use kinetic_render::{Frame, MeshCache};

use crate::transport::Transport;

/// How long the "reloaded" note stays on screen.
const TOAST: Duration = Duration::from_secs(2);

/// What the scene's builder last reported.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Status {
    /// Nothing to report.
    Ready,
    /// A build is running.
    Building,
    /// The last build failed; the previous timeline, if any, keeps playing.
    Failed(String),
    /// A new timeline arrived.
    Reloaded { took: Duration, at: Instant },
}

impl Status {
    /// Whether the overlay changes over time and needs frames even when paused.
    pub fn animating(&self) -> bool {
        match self {
            Self::Building => true,
            Self::Reloaded { at, .. } => at.elapsed() < TOAST,
            _ => false,
        }
    }
}

/// Everything the editor shows and edits.
#[derive(Debug)]
pub(crate) struct Editor {
    pub timeline: Option<Timeline>,
    pub transport: Transport,
    pub status: Status,
    /// Where the viewport was laid out in the last frame, in points.
    pub viewport: egui::Rect,
}

impl Editor {
    /// An editor on `timeline`, or on an empty stage until one arrives.
    pub fn new(timeline: Option<Timeline>, status: Status) -> Self {
        let duration = timeline.as_ref().map_or(0.0, |t| t.duration);
        Self {
            timeline,
            transport: Transport::new(duration),
            status,
            viewport: egui::Rect::NOTHING,
        }
    }

    /// A new version of the timeline arrived: keep the playhead where it was.
    pub fn load(&mut self, timeline: Timeline) {
        self.transport.retime(timeline.duration);
        self.timeline = Some(timeline);
    }

    /// What the viewport shows at the playhead, for a viewport `pixels` large: the scene
    /// fitted inside it without stretching, with more of the scene around it when the shapes
    /// differ. Before any timeline has loaded, an empty stage.
    pub fn frame(&self, pixels: (u32, u32), meshes: &mut MeshCache) -> Frame {
        let (w, h) = (f64::from(pixels.0.max(1)), f64::from(pixels.1.max(1)));
        let mut frame = match &self.timeline {
            Some(timeline) => {
                let state = timeline.evaluate(self.transport.time);
                let pixels_per_unit = (w / state.size.x).min(h / state.size.y).max(1e-6);
                // Flatten curves to a quarter of a pixel at the viewport's size.
                meshes.frame(&state, 0.25 / pixels_per_unit)
            }
            None => Frame {
                background: palette::ink(),
                size: DVec2::new(1280.0, 720.0),
                items: Vec::new(),
            },
        };
        let scale = (w / frame.size.x).min(h / frame.size.y);
        frame.size = DVec2::new(w, h) / scale;
        frame
    }

    /// Lays out the whole window. `scene` is the texture the scene was rendered into, if any;
    /// the viewport shows it stretched over its whole rectangle, so it must be rendered at
    /// the viewport's size, which [`Editor::viewport`] holds afterwards.
    pub fn ui(&mut self, ui: &mut egui::Ui, scene: Option<egui::TextureId>) {
        egui::Panel::right("inspector")
            .resizable(true)
            .default_size(280.0)
            .size_range(200.0..=560.0)
            .show(ui, |ui| self.inspector(ui));
        egui::Panel::bottom("timeline")
            .resizable(true)
            .default_size(220.0)
            .size_range(120.0..=600.0)
            .show(ui, |ui| self.timeline_panel(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| self.viewport_panel(ui, scene));
        self.status_overlay(ui.ctx());
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        ui.heading("Inspector");
        ui.separator();
        ui.weak("Click a shape in the viewport to inspect it.");
    }

    fn timeline_panel(&mut self, ui: &mut egui::Ui) {
        let transport = &mut self.transport;
        ui.horizontal(|ui| {
            if ui.button(if transport.playing { "Pause" } else { "Play" }).clicked() {
                transport.playing = !transport.playing;
            }
            let readout =
                ui.monospace(format!("{:6.2} / {:.2} s", transport.time, transport.duration));
            ui.spacing_mut().slider_width = (ui.available_width() - 16.0).max(80.0);
            let slider =
                egui::Slider::new(&mut transport.time, 0.0..=transport.duration).show_value(false);
            if ui.add(slider).labelled_by(readout.id).dragged() {
                // Scrubbing takes over from playback.
                transport.playing = false;
            }
        });
        ui.separator();
    }

    fn viewport_panel(&mut self, ui: &mut egui::Ui, scene: Option<egui::TextureId>) {
        let (rect, _response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        self.viewport = rect;
        if let Some(texture) = scene {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(texture, rect, uv, egui::Color32::WHITE);
        }
    }

    /// Draws the builder's status in the viewport's top-left corner.
    fn status_overlay(&self, ctx: &egui::Context) {
        let has_timeline = self.timeline.is_some();
        let area = egui::Area::new(egui::Id::unique("kinetic-status"))
            .fixed_pos(self.viewport.min + egui::vec2(12.0, 12.0))
            .interactable(true);
        match &self.status {
            Status::Ready => {}
            Status::Building => {
                area.show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(if has_timeline {
                                "Rebuilding the scene"
                            } else {
                                "Building the scene. The first build compiles its \
                                 dependencies and can take a minute."
                            });
                        });
                    });
                });
            }
            Status::Failed(text) => {
                area.show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).fill(egui::Color32::from_rgb(52, 16, 22)).show(
                        ui,
                        |ui| {
                            ui.set_max_width(760.0);
                            let headline = if has_timeline {
                                "Build failed. The previous version keeps playing."
                            } else {
                                "Build failed."
                            };
                            ui.label(
                                egui::RichText::new(headline)
                                    .strong()
                                    .color(egui::Color32::from_rgb(255, 176, 166)),
                            );
                            egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                                ui.label(egui::RichText::new(text).monospace());
                            });
                        },
                    );
                });
            }
            Status::Reloaded { took, at } => {
                if at.elapsed() < TOAST {
                    area.show(ctx, |ui| {
                        egui::Frame::popup(ui.style()).show(ui, |ui| {
                            ui.label(format!("Reloaded in {:.2} s", took.as_secs_f64()));
                        });
                    });
                }
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;
    use kinetic_core::color::palette;
    use kinetic_core::{Circle, Ease, Scene};

    /// A circle that slides across the stage over two seconds.
    pub fn timeline() -> Timeline {
        let mut s = Scene::new();
        let dot = s.add(Circle::new(80.0).fill(palette::red()).at((-300.0, 0.0)));
        s.play(dot.move_to((300.0, 0.0)), (2.0, Ease::Linear));
        s.build()
    }

    /// The editor in a 1280x800 window, laid out once.
    pub fn harness(editor: Editor) -> Harness<'static, Editor> {
        let mut harness = Harness::builder()
            .with_size(egui::vec2(1280.0, 800.0))
            .build_ui_state(|ui, editor: &mut Editor| editor.ui(ui, None), editor);
        harness.run();
        harness
    }

    #[test]
    fn the_viewport_sits_left_of_the_inspector_and_above_the_timeline() {
        let harness = harness(Editor::new(Some(timeline()), Status::Ready));
        let viewport = harness.state().viewport;
        let inspector = harness.get_by_label("Inspector").rect();
        let play = harness.get_by_label("Pause").rect();
        assert!(viewport.width() > 600.0 && viewport.height() > 400.0, "{viewport:?}");
        assert!(viewport.right() <= inspector.left(), "{viewport:?} vs {inspector:?}");
        assert!(viewport.bottom() <= play.top(), "{viewport:?} vs {play:?}");
        // The test harness puts an 8-point margin around everything.
        assert!(viewport.min.x <= 8.0 && viewport.min.y <= 8.0, "{viewport:?}");
    }

    #[test]
    fn the_play_button_pauses_and_resumes() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        assert!(harness.state().transport.playing);
        harness.get_by_label("Pause").click();
        harness.run();
        assert!(!harness.state().transport.playing);
        harness.get_by_label("Play").click();
        harness.run();
        assert!(harness.state().transport.playing);
    }

    #[test]
    fn the_frame_fits_the_scene_inside_the_viewport() {
        let editor = Editor::new(Some(timeline()), Status::Ready);
        let mut meshes = MeshCache::new();
        // A square viewport shows the 1280x720 scene with room above and below.
        let frame = editor.frame((800, 800), &mut meshes);
        assert_eq!(frame.size, DVec2::new(1280.0, 1280.0));
        assert_eq!(frame.items.len(), 1);
        // A wide one shows more at the sides.
        assert_eq!(editor.frame((2000, 500), &mut meshes).size, DVec2::new(2880.0, 720.0));
    }

    #[test]
    fn before_a_timeline_loads_the_stage_is_empty() {
        let editor = Editor::new(None, Status::Building);
        let frame = editor.frame((1280, 720), &mut MeshCache::new());
        assert!(frame.items.is_empty());
        assert_eq!(frame.background, palette::ink());
    }

    #[test]
    fn a_failed_build_shows_the_compiler_output() {
        let mut harness = harness(Editor::new(None, Status::Failed("error[E0425]: oops".into())));
        harness.get_by_label("Build failed.");
        harness.get_by_label("error[E0425]: oops");
        harness.state_mut().load(timeline());
        harness.run();
        harness.get_by_label("Build failed. The previous version keeps playing.");
    }
}
