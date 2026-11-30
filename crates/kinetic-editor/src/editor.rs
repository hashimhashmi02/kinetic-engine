//! The editor's state and its user interface, free of any window or GPU so it can be driven
//! in tests: a viewport in the middle, the timeline below it and the inspector beside it.

use std::time::{Duration, Instant};

use kinetic_core::color::palette;
use kinetic_core::{DVec2, NodeId, Timeline};
use kinetic_render::{bounds, pick, Frame, MeshCache};

use crate::camera::Camera;
use crate::icons::{self, Icon};
use crate::inspector;
use crate::tracks::{self, TrackView};
use crate::transport::{Transport, SPEEDS, STEP_FPS};

/// How long the "reloaded" note stays on screen.
const TOAST: Duration = Duration::from_secs(2);
/// How close a click must come to a shape to pick it, in points.
const PICK_SLOP: f64 = 4.0;
/// The colour of the selection outline.
const SELECTION: egui::Color32 = egui::Color32::from_rgb(242, 160, 61);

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
    /// What part of the timeline the track view shows.
    pub tracks: TrackView,
    /// The node picked in the viewport or the track view.
    pub selected: Option<NodeId>,
    /// What part of the scene the viewport shows.
    pub camera: Camera,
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
            tracks: TrackView::default(),
            selected: None,
            camera: Camera::default(),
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
        let rect = egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(pixels.0.max(1) as f32, pixels.1.max(1) as f32),
        );
        let projection = self.camera.project(rect, self.scene_size());
        let mut frame = match &self.timeline {
            Some(timeline) => {
                let state = timeline.evaluate(self.transport.time);
                // Flatten curves to a quarter of a pixel at the current zoom.
                meshes.frame(&state, 0.25 / projection.per_unit)
            }
            None => {
                Frame { background: palette::ink(), size: self.scene_size(), items: Vec::new() }
            }
        };
        // The renderer shows a rectangle centred on the origin: move the scene so the
        // camera's centre lands there.
        frame.size = projection.visible();
        for item in &mut frame.items {
            item.offset -= self.camera.center;
        }
        frame
    }

    /// The scene's own size in scene units; a 1280x720 stage before anything loads.
    pub fn scene_size(&self) -> DVec2 {
        self.timeline.as_ref().map_or(DVec2::new(1280.0, 720.0), |t| t.size)
    }

    /// Lays out the whole window. `scene` is the texture the scene was rendered into, if any;
    /// the viewport shows it stretched over its whole rectangle, so it must be rendered at
    /// the viewport's size, which [`Editor::viewport`] holds afterwards.
    pub fn ui(&mut self, ui: &mut egui::Ui, scene: Option<egui::TextureId>) {
        self.shortcuts(ui.ctx());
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

    /// Keyboard shortcuts, taken before any widget sees the keys (so Space never also
    /// presses a focused button), and not while text is being typed.
    ///
    /// Space plays and pauses, the arrows step one frame (ten with Shift), Home and End
    /// jump to the ends, L toggles looping, [ and ] change the speed, and Escape clears the
    /// selection.
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        use egui::{Key, Modifiers};
        let (t, selected) = (&mut self.transport, &mut self.selected);
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Space) {
                t.toggle();
            }
            if i.consume_key(Modifiers::SHIFT, Key::ArrowRight) {
                t.step(10);
            }
            if i.consume_key(Modifiers::SHIFT, Key::ArrowLeft) {
                t.step(-10);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowRight) {
                t.step(1);
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowLeft) {
                t.step(-1);
            }
            if i.consume_key(Modifiers::NONE, Key::Home) {
                t.seek(0.0);
            }
            if i.consume_key(Modifiers::NONE, Key::End) {
                t.seek(t.duration);
            }
            if i.consume_key(Modifiers::NONE, Key::L) {
                t.looping = !t.looping;
            }
            if i.consume_key(Modifiers::NONE, Key::OpenBracket) {
                t.change_speed(false);
            }
            if i.consume_key(Modifiers::NONE, Key::CloseBracket) {
                t.change_speed(true);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                *selected = None;
            }
        });
    }

    fn inspector(&mut self, ui: &mut egui::Ui) {
        inspector::show(ui, self.timeline.as_ref(), self.selected, self.transport.time);
    }

    fn timeline_panel(&mut self, ui: &mut egui::Ui) {
        let t = &mut self.transport;
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Start).on_hover_text("Go to the start (Home)").clicked() {
                t.seek(0.0);
            }
            let back = icons::button(ui, Icon::StepBack);
            if back.on_hover_text("Back one frame (Left, Shift for ten)").clicked() {
                t.step(-1);
            }
            let play = icons::button(ui, if t.playing { Icon::Pause } else { Icon::Play });
            if play.on_hover_text("Play or pause (Space)").clicked() {
                t.toggle();
            }
            let forward = icons::button(ui, Icon::StepForward);
            if forward.on_hover_text("Forward one frame (Right, Shift for ten)").clicked() {
                t.step(1);
            }
            if icons::button(ui, Icon::End).on_hover_text("Go to the end (End)").clicked() {
                t.seek(t.duration);
            }
            ui.toggle_value(&mut t.looping, "Loop").on_hover_text("Start over at the end (L)");
            egui::ComboBox::from_id_salt("speed")
                .selected_text(format!("{}x", t.speed))
                .width(64.0)
                .show_ui(ui, |ui| {
                    for speed in SPEEDS {
                        ui.selectable_value(&mut t.speed, speed, format!("{speed}x"));
                    }
                })
                .response
                .on_hover_text("Playback speed ([ and ])");
            ui.monospace(format!(
                "{:6.2} / {:.2} s  frame {}",
                t.time,
                t.duration,
                (t.time * STEP_FPS).round()
            ));
            if ui.button("Fit").on_hover_text("Show the whole timeline").clicked() {
                self.tracks.fitted = false;
            }
        });
        ui.separator();
        let selected = self.selected;
        let picked = tracks::show(
            ui,
            &mut self.tracks,
            &mut self.transport,
            self.timeline.as_ref(),
            selected,
        );
        if picked.is_some() {
            self.selected = picked;
        }
    }

    fn viewport_panel(&mut self, ui: &mut egui::Ui, scene: Option<egui::TextureId>) {
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        self.viewport = rect;
        if let Some(texture) = scene {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(texture, rect, uv, egui::Color32::WHITE);
        }
        let projection = self.camera.project(rect, self.scene_size());
        let Some(timeline) = &self.timeline else { return };
        let state = timeline.evaluate(self.transport.time);

        // A click selects the topmost shape under the pointer; a click on nothing clears.
        if response.clicked() {
            if let Some(p) = response.interact_pointer_pos() {
                let point = projection.to_scene(p);
                let slop = PICK_SLOP / projection.per_unit;
                self.selected = pick(&state, point, slop, 0.5 / projection.per_unit);
            }
        }

        // The selection's outline: its bounds, with a handle at each corner and its name.
        if let Some(id) = self.selected {
            let painter = ui.painter_at(rect);
            match bounds(&state, id, 0.5 / projection.per_unit) {
                Some((min, max)) => {
                    let a = projection.to_screen(min);
                    let b = projection.to_screen(max);
                    let outline = egui::Rect::from_two_pos(a, b).expand(3.0);
                    painter.rect_stroke(
                        outline,
                        0.0,
                        egui::Stroke::new(1.5, SELECTION),
                        egui::StrokeKind::Outside,
                    );
                    for corner in [
                        outline.left_top(),
                        outline.right_top(),
                        outline.left_bottom(),
                        outline.right_bottom(),
                    ] {
                        let handle = egui::Rect::from_center_size(corner, egui::vec2(6.0, 6.0));
                        painter.rect_filled(handle, 1.0, SELECTION);
                    }
                    let name = tracks::node_name(id, &timeline.nodes[id.0 as usize].shape);
                    painter.text(
                        outline.left_top() + egui::vec2(0.0, -4.0),
                        egui::Align2::LEFT_BOTTOM,
                        name,
                        egui::FontId::proportional(12.0),
                        SELECTION,
                    );
                }
                // Selected but drawing nothing right now (faded out, or scaled to zero).
                None => {
                    painter.text(
                        rect.left_bottom() + egui::vec2(12.0, -12.0),
                        egui::Align2::LEFT_BOTTOM,
                        "The selected node draws nothing at the playhead",
                        egui::FontId::proportional(12.0),
                        SELECTION,
                    );
                }
            }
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

    /// Presses and releases the primary button at `pos`.
    pub fn click_at(harness: &mut Harness<'static, Editor>, pos: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness.event(egui::Event::PointerMoved(pos));
        harness.event(button(true));
        harness.run();
        harness.event(button(false));
        harness.run();
    }

    #[test]
    fn the_track_view_fits_the_timeline_and_lists_its_tracks() {
        let harness = harness(Editor::new(Some(timeline()), Status::Ready));
        let view = harness.state().tracks;
        assert!(view.fitted);
        // Two seconds fill the lanes, with a little room at both ends.
        let (left, right) = (view.x(0.0, view.ruler.left()), view.x(2.0, view.ruler.left()));
        assert!(left > view.ruler.left() && right < view.ruler.right(), "{view:?}");
        assert!(right - left > view.ruler.width() * 0.9);
        harness.get_by_label("#0 Circle · position");
    }

    #[test]
    fn clicking_the_ruler_moves_the_playhead_and_pauses() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        let view = harness.state().tracks;
        let x = view.x(1.25, view.ruler.left());
        click_at(&mut harness, egui::pos2(x, view.ruler.center().y));
        let transport = &harness.state().transport;
        assert!((transport.time - 1.25).abs() < 1.0 / view.zoom, "{}", transport.time);
        assert!(!transport.playing);
    }

    #[test]
    fn a_pinch_over_the_tracks_zooms_about_the_pointer() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        let before = harness.state().tracks;
        let x = before.x(1.0, before.ruler.left());
        harness.event(egui::Event::PointerMoved(egui::pos2(x, before.ruler.center().y)));
        harness.event(egui::Event::Zoom(2.0));
        harness.run();
        let after = harness.state().tracks;
        assert!((after.zoom / before.zoom - 2.0).abs() < 1e-6, "{before:?} {after:?}");
        assert!((after.x(1.0, after.ruler.left()) - x).abs() < 0.5, "1 s stays under the pointer");
    }

    #[test]
    fn keyboard_shortcuts_drive_playback() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        harness.key_press(egui::Key::Space);
        harness.run();
        assert!(!harness.state().transport.playing, "Space pauses");
        harness.key_press(egui::Key::ArrowRight);
        harness.run();
        assert_eq!(harness.state().transport.time, 1.0 / 60.0, "Right steps one frame");
        harness.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::ArrowRight);
        harness.run();
        assert_eq!(harness.state().transport.time, 11.0 / 60.0, "Shift+Right steps ten");
        harness.key_press(egui::Key::End);
        harness.run();
        assert_eq!(harness.state().transport.time, 2.0);
        harness.key_press(egui::Key::Home);
        harness.run();
        assert_eq!(harness.state().transport.time, 0.0);
        harness.key_press(egui::Key::L);
        harness.run();
        assert!(!harness.state().transport.looping);
        harness.key_press(egui::Key::CloseBracket);
        harness.run();
        assert_eq!(harness.state().transport.speed, 1.5);
        harness.key_press(egui::Key::Space);
        harness.run();
        assert!(harness.state().transport.playing, "Space plays again");
    }

    #[test]
    fn space_after_clicking_a_button_toggles_once() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        harness.get_by_label("Pause").click();
        harness.run();
        assert!(!harness.state().transport.playing);
        // The button now has focus; Space must not press it as well as toggle.
        harness.key_press(egui::Key::Space);
        harness.run();
        assert!(harness.state().transport.playing);
    }

    #[test]
    fn transport_buttons_step_and_jump() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        harness.get_by_label("Go to end").click();
        harness.run();
        assert_eq!(harness.state().transport.time, 2.0);
        harness.get_by_label("Back one frame").click();
        harness.run();
        assert_eq!(harness.state().transport.time, 119.0 / 60.0);
        harness.get_by_label("Go to start").click();
        harness.run();
        harness.get_by_label("Forward one frame").click();
        harness.run();
        assert_eq!(harness.state().transport.time, 1.0 / 60.0);
        harness.get_by_label("Loop").click();
        harness.run();
        assert!(!harness.state().transport.looping);
    }

    #[test]
    fn a_row_label_selects_its_node_and_the_inspector_follows_the_playhead() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        harness.key_press(egui::Key::Space);
        harness.run();
        harness.get_by_label(
            "Click a shape in the viewport, or a row in the timeline, to inspect it.",
        );
        harness.get_by_label("#0 Circle · position").click();
        harness.run();
        assert_eq!(harness.state().selected, Some(NodeId(0)));
        harness.get_by_label("#0 Circle");
        harness.get_by_label("-300.00, 0.00");
        harness.get_by_label("circle, radius 80.0");
        // Half way through the slide the position reads the middle, and it is changing.
        harness.state_mut().transport.seek(1.0);
        harness.run();
        harness.get_by_label("0.00, 0.00");
        harness.key_press(egui::Key::Escape);
        harness.run();
        assert_eq!(harness.state().selected, None);
    }

    #[test]
    fn clicking_a_shape_selects_it_and_clicking_nothing_clears() {
        let mut harness = harness(Editor::new(Some(timeline()), Status::Ready));
        harness.key_press(egui::Key::Space);
        harness.run();
        let editor = harness.state();
        let projection = editor.camera.project(editor.viewport, editor.scene_size());
        // The circle starts at (-300, 0).
        let on_circle = projection.to_screen(DVec2::new(-300.0, 0.0));
        click_at(&mut harness, on_circle);
        assert_eq!(harness.state().selected, Some(NodeId(0)));
        harness.get_by_label("#0 Circle");
        let empty = projection.to_screen(DVec2::new(300.0, 250.0));
        click_at(&mut harness, empty);
        assert_eq!(harness.state().selected, None);
    }

    #[test]
    fn the_frame_follows_the_camera() {
        let mut editor = Editor::new(Some(timeline()), Status::Ready);
        editor.camera = Camera { center: DVec2::new(-300.0, 0.0), zoom: 2.0 };
        let frame = editor.frame((1280, 720), &mut MeshCache::new());
        assert_eq!(frame.size, DVec2::new(640.0, 360.0));
        // The circle at (-300, 0) is now in the middle of the view.
        assert_eq!(frame.items[0].offset, DVec2::ZERO);
    }
}
