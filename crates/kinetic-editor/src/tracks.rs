//! The timeline's track view: one row per animated property, each segment a bar from its
//! start to its end, under a ruler that can be zoomed and panned and that moves the
//! playhead when clicked or dragged.

use kinetic_core::{Curve, NodeId, PropertyId, Shape, Timeline};

use crate::transport::Transport;

/// Width of the column of row labels, in points.
const LABELS: f32 = 170.0;
/// Height of the ruler, in points.
const RULER: f32 = 22.0;
/// Height of one track row, in points.
const ROW: f32 = 20.0;
/// Closest and farthest zoom, in points per second.
const ZOOM: std::ops::RangeInclusive<f64> = 5.0..=5000.0;

/// Which stretch of time the track view shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TrackView {
    /// Seconds at the left edge of the lanes.
    pub start: f64,
    /// Points per second.
    pub zoom: f64,
    /// Whether the view has been fitted to a timeline yet; until then it fits itself.
    pub fitted: bool,
    /// Where the ruler was laid out in the last frame, in points.
    pub ruler: egui::Rect,
}

impl Default for TrackView {
    fn default() -> Self {
        Self { start: 0.0, zoom: 100.0, fitted: false, ruler: egui::Rect::NOTHING }
    }
}

impl TrackView {
    /// The x coordinate of time `t` in lanes starting at `left`.
    pub fn x(&self, t: f64, left: f32) -> f32 {
        left + ((t - self.start) * self.zoom) as f32
    }

    /// The time at x coordinate `x` in lanes starting at `left`.
    pub fn time(&self, x: f32, left: f32) -> f64 {
        self.start + f64::from(x - left) / self.zoom
    }

    /// Shows the whole of a `duration`-second timeline in lanes `width` points wide, with a
    /// little room at both ends.
    pub fn fit(&mut self, duration: f64, width: f32) {
        let span = duration.max(0.1) * 1.04;
        self.zoom = (f64::from(width.max(1.0)) / span).clamp(*ZOOM.start(), *ZOOM.end());
        self.start = -duration.max(0.1) * 0.02;
        self.fitted = true;
    }

    /// Zooms by `factor` about time `anchor`, which stays where it is on screen.
    pub fn zoom_about(&mut self, factor: f64, anchor: f64) {
        let zoom = (self.zoom * factor).clamp(*ZOOM.start(), *ZOOM.end());
        self.start = anchor - (anchor - self.start) * self.zoom / zoom;
        self.zoom = zoom;
    }

    /// Moves the view `points` to the right (the timeline slides left).
    pub fn pan(&mut self, points: f32) {
        self.start += f64::from(points) / self.zoom;
    }
}

/// Seconds between ruler ticks: the smallest of 1, 2 and 5 times a power of ten that puts
/// ticks at least `spacing` points apart.
pub(crate) fn tick_step(zoom: f64, spacing: f64) -> f64 {
    let least = spacing / zoom;
    let mut magnitude = 10f64.powf(least.log10().floor());
    loop {
        for m in [1.0, 2.0, 5.0] {
            if m * magnitude >= least {
                return m * magnitude;
            }
        }
        magnitude *= 10.0;
    }
}

/// A ruler label for time `t`, with as many decimals as ticks `step` apart need.
pub(crate) fn tick_label(t: f64, step: f64) -> String {
    let decimals = if step >= 1.0 {
        0
    } else if step >= 0.1 {
        1
    } else {
        2
    };
    format!("{t:.decimals$}s")
}

/// A short name for a node: its index and what kind of shape it starts as.
pub(crate) fn node_name(id: NodeId, shape: &Shape) -> String {
    let kind = match shape {
        Shape::Circle { .. } => "Circle",
        Shape::Rect { .. } => "Rect",
        Shape::RoundedRect { .. } => "Rounded rect",
        Shape::Polygon { .. } => "Polygon",
        Shape::Star { .. } => "Star",
        Shape::Line { .. } => "Line",
        Shape::Path(_) => "Path",
        Shape::Outline { .. } => "Outline",
        Shape::Group => "Group",
        Shape::Image { .. } => "Image",
    };
    format!("#{} {kind}", id.0)
}

/// A node's name in `timeline`: as [`node_name`], except that the camera is called one.
pub(crate) fn name_in(timeline: &Timeline, id: NodeId) -> String {
    match timeline.nodes.get(id.0 as usize) {
        _ if timeline.camera == Some(id) => format!("#{} Camera", id.0),
        Some(def) => node_name(id, &def.shape),
        None => format!("#{}", id.0),
    }
}

/// The name a property is shown under.
pub(crate) fn property_name(property: PropertyId) -> &'static str {
    match property {
        PropertyId::Position => "position",
        PropertyId::Scale => "scale",
        PropertyId::Rotation => "rotation",
        PropertyId::Opacity => "opacity",
        PropertyId::Fill => "fill",
        PropertyId::Shape => "shape",
        PropertyId::Stroke => "stroke",
        PropertyId::StrokeWidth => "stroke width",
        PropertyId::Trim => "trim",
        PropertyId::Blur => "blur",
        PropertyId::Glow => "glow",
        PropertyId::GlowRadius => "glow radius",
    }
}

fn property_colour(property: PropertyId) -> egui::Color32 {
    match property {
        PropertyId::Position => egui::Color32::from_rgb(86, 156, 214),
        PropertyId::Scale => egui::Color32::from_rgb(106, 176, 110),
        PropertyId::Rotation => egui::Color32::from_rgb(166, 128, 214),
        PropertyId::Opacity => egui::Color32::from_rgb(150, 150, 150),
        PropertyId::Fill => egui::Color32::from_rgb(232, 168, 72),
        PropertyId::Shape => egui::Color32::from_rgb(222, 98, 88),
        PropertyId::Stroke => egui::Color32::from_rgb(72, 178, 170),
        PropertyId::StrokeWidth => egui::Color32::from_rgb(98, 196, 222),
        PropertyId::Trim => egui::Color32::from_rgb(214, 120, 170),
        PropertyId::Blur => egui::Color32::from_rgb(140, 160, 200),
        PropertyId::Glow | PropertyId::GlowRadius => egui::Color32::from_rgb(250, 210, 110),
    }
}

/// The curve a segment follows, as a short name.
pub(crate) fn curve_name(curve: &Curve) -> String {
    match curve {
        Curve::Ease(ease) => format!("{ease:?}"),
        Curve::Bezier(_) => "cubic bezier".into(),
        Curve::Spring(_) => "spring".into(),
    }
}

/// Draws the ruler and the track rows into the rest of `ui`, and moves the playhead when
/// the ruler or a lane is clicked or dragged. `selected` is highlighted. Returns the node
/// whose row label was clicked, if any.
pub(crate) fn show(
    ui: &mut egui::Ui,
    view: &mut TrackView,
    transport: &mut Transport,
    timeline: Option<&Timeline>,
    selected: Option<NodeId>,
) -> Option<NodeId> {
    let mut picked = None;
    let area = ui.available_rect_before_wrap();
    let lanes = egui::Rangef::new(area.left() + LABELS, area.right());
    if !view.fitted && lanes.span() > 0.0 && timeline.is_some() {
        view.fit(transport.duration, lanes.span());
    }

    // Zoom with ctrl and the wheel (or a pinch), pan with shift and the wheel or a
    // sideways scroll, anywhere over the track view.
    if ui.rect_contains_pointer(area) {
        let (zoom, scroll, pointer) =
            ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos()));
        if zoom != 1.0 {
            let anchor = pointer.map_or(transport.time, |p| view.time(p.x, lanes.min));
            view.zoom_about(f64::from(zoom), anchor);
        }
        if scroll.x != 0.0 {
            view.pan(-scroll.x);
        }
    }

    // The ruler: ticks and labels, and the place to grab the playhead.
    let (ruler, response) =
        ui.allocate_exact_size(egui::vec2(area.width(), RULER), egui::Sense::click_and_drag());
    let ruler_lanes = egui::Rect::from_x_y_ranges(lanes, ruler.y_range());
    view.ruler = ruler_lanes;
    let painter = ui.painter_at(ruler_lanes);
    let visuals = ui.visuals();
    painter.rect_filled(ruler_lanes, 0.0, visuals.extreme_bg_color);
    let step = tick_step(view.zoom, 70.0);
    let first = (view.start / step).floor() as i64;
    let last = (view.time(lanes.max, lanes.min) / step).ceil() as i64;
    for k in first..=last {
        let t = k as f64 * step;
        let x = view.x(t, lanes.min);
        painter.line_segment(
            [egui::pos2(x, ruler.bottom() - 6.0), egui::pos2(x, ruler.bottom())],
            visuals.widgets.noninteractive.fg_stroke,
        );
        painter.text(
            egui::pos2(x + 3.0, ruler.top() + 2.0),
            egui::Align2::LEFT_TOP,
            tick_label(t, step),
            egui::FontId::proportional(11.0),
            visuals.weak_text_color(),
        );
    }
    if response.clicked() || response.dragged() {
        if let Some(p) = response.interact_pointer_pos() {
            transport.seek(view.time(p.x, lanes.min));
        }
    }

    // The rows, scrolling under the ruler.
    let tracks = timeline.map_or(&[][..], |t| &t.tracks[..]);
    egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, ROW, tracks.len(), |ui, rows| {
        for track in &tracks[rows] {
            let (row, response) = ui
                .allocate_exact_size(egui::vec2(area.width(), ROW), egui::Sense::click_and_drag());
            let lane = egui::Rect::from_x_y_ranges(lanes, row.y_range());
            if selected == Some(track.node) {
                ui.painter().rect_filled(
                    row,
                    0.0,
                    ui.visuals().selection.bg_fill.gamma_multiply(0.35),
                );
            }
            let name = timeline.map_or(String::new(), |t| name_in(t, track.node));
            let label = format!("{name} · {}", property_name(track.property));
            let clicked = ui
                .put(
                    egui::Rect::from_min_size(row.min, egui::vec2(LABELS - 6.0, ROW)),
                    egui::Label::new(egui::RichText::new(label).small())
                        .truncate()
                        .sense(egui::Sense::click()),
                )
                .on_hover_text("Select this node")
                .clicked();
            if clicked {
                picked = Some(track.node);
            }
            let painter = ui.painter_at(lane);
            let colour = property_colour(track.property);
            for seg in &track.segments {
                let (x0, x1) = (view.x(seg.start, lanes.min), view.x(seg.end(), lanes.min));
                let y = lane.center().y;
                if seg.duration == 0.0 {
                    // An instant change: a diamond on its moment.
                    let r = 4.0;
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            egui::pos2(x0, y - r),
                            egui::pos2(x0 + r, y),
                            egui::pos2(x0, y + r),
                            egui::pos2(x0 - r, y),
                        ],
                        colour,
                        egui::Stroke::NONE,
                    ));
                } else {
                    let bar = egui::Rect::from_x_y_ranges(x0..=x1.max(x0 + 2.0), y - 6.0..=y + 6.0);
                    painter.rect_filled(bar, 3.0, colour.gamma_multiply(0.85));
                }
            }
            if let Some(p) = response.hover_pos().filter(|p| lane.contains(*p)) {
                let t = view.time(p.x, lanes.min);
                if let Some(seg) = track.segments.iter().find(|s| t >= s.start && t <= s.end()) {
                    response.clone().on_hover_text(format!(
                        "{} {:.2}–{:.2} s, {}",
                        property_name(track.property),
                        seg.start,
                        seg.end(),
                        curve_name(&seg.curve)
                    ));
                }
            }
            if response.clicked() || response.dragged() {
                if let Some(p) = response.interact_pointer_pos().filter(|p| p.x >= lanes.min) {
                    transport.seek(view.time(p.x, lanes.min));
                }
            }
        }
    });

    // The playhead, over the ruler and every row.
    let x = view.x(transport.time, lanes.min);
    if lanes.contains(x) {
        let painter = ui.ctx().layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("kinetic-playhead"),
        ));
        let colour = egui::Color32::from_rgb(242, 160, 61);
        painter.line_segment(
            [egui::pos2(x, area.top()), egui::pos2(x, area.bottom())],
            egui::Stroke::new(1.5, colour),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(x - 5.0, area.top()),
                egui::pos2(x + 5.0, area.top()),
                egui::pos2(x, area.top() + 7.0),
            ],
            colour,
            egui::Stroke::NONE,
        ));
    }
    picked
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn fitting_shows_the_whole_timeline_with_margins() {
        let mut view = TrackView::default();
        view.fit(10.0, 1040.0);
        assert!(view.fitted);
        assert!((view.zoom - 100.0).abs() < 1e-9);
        assert!(view.x(0.0, 0.0) > 0.0 && view.x(10.0, 0.0) < 1040.0);
    }

    #[test]
    fn zoom_is_kept_within_limits() {
        let mut view = TrackView::default();
        view.zoom_about(1e9, 0.0);
        assert_eq!(view.zoom, 5000.0);
        view.zoom_about(1e-9, 0.0);
        assert_eq!(view.zoom, 5.0);
    }

    #[test]
    fn panning_slides_the_timeline() {
        let mut view = TrackView { start: 1.0, zoom: 50.0, ..Default::default() };
        view.pan(100.0);
        assert_eq!(view.start, 3.0);
        view.pan(-50.0);
        assert_eq!(view.start, 2.0);
    }

    #[test]
    fn ticks_step_in_ones_twos_and_fives() {
        assert_eq!(tick_step(100.0, 70.0), 1.0);
        assert_eq!(tick_step(30.0, 70.0), 5.0);
        assert_eq!(tick_step(1000.0, 70.0), 0.1);
        assert_eq!(tick_step(500.0, 70.0), 0.2);
        assert_eq!(tick_step(5.0, 70.0), 20.0);
    }

    #[test]
    fn tick_labels_carry_the_decimals_their_step_needs() {
        assert_eq!(tick_label(3.0, 1.0), "3s");
        assert_eq!(tick_label(1.5, 0.5), "1.5s");
        assert_eq!(tick_label(0.25, 0.05), "0.25s");
    }

    #[test]
    fn names_say_what_a_row_is() {
        assert_eq!(node_name(NodeId(3), &Shape::Circle { radius: 1.0 }), "#3 Circle");
        let mut s = kinetic_core::Scene::new();
        s.add(kinetic_core::Circle::new(1.0));
        let camera = s.camera();
        let tl = s.build();
        assert_eq!(name_in(&tl, camera.id()), "#1 Camera");
        assert_eq!(name_in(&tl, NodeId(0)), "#0 Circle");
        assert_eq!(property_name(PropertyId::StrokeWidth), "stroke width");
    }

    proptest! {
        #[test]
        fn zooming_keeps_the_anchor_in_place(
            start in -10.0..10.0f64,
            zoom in 5.0..5000.0f64,
            factor in 0.1..10.0f64,
            anchor in -10.0..30.0f64,
        ) {
            let mut view = TrackView { start, zoom, ..Default::default() };
            let before = view.x(anchor, 0.0);
            view.zoom_about(factor, anchor);
            prop_assert!((view.x(anchor, 0.0) - before).abs() < 1e-2);
        }

        #[test]
        fn time_and_x_are_inverse(start in -10.0..10.0f64, zoom in 5.0..5000.0f64, t in -10.0..30.0f64) {
            let view = TrackView { start, zoom, ..Default::default() };
            prop_assert!((view.time(view.x(t, 40.0), 40.0) - t).abs() < 1e-3);
        }

        #[test]
        fn ticks_are_never_closer_than_asked(zoom in 5.0..5000.0f64) {
            let step = tick_step(zoom, 70.0);
            prop_assert!(step * zoom >= 70.0 - 1e-9);
            prop_assert!(step * zoom < 70.0 * 2.5 + 1e-9);
        }
    }
}
