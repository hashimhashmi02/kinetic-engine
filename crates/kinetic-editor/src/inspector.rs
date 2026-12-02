//! The inspector: the selected node's properties at the playhead, and the segments that
//! animate it.

use kinetic_core::{LinearRgba, NodeId, NodeState, PropertyId, Shape, Timeline};

use crate::tracks::{curve_name, name_in, property_name};

/// One property as the inspector shows it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub property: PropertyId,
    pub value: String,
    /// The colour to show beside the value, for colour properties.
    pub swatch: Option<LinearRgba>,
}

/// Every property of `node`, formatted.
pub(crate) fn rows(node: &NodeState) -> Vec<Row> {
    let p = &node.props;
    let row = |property, value: String| Row { property, value, swatch: None };
    let colour = |property, c: LinearRgba| Row { property, value: hex(c), swatch: Some(c) };
    vec![
        row(PropertyId::Shape, describe(&node.shape)),
        row(PropertyId::Position, format!("{:.2}, {:.2}", p.position.x, p.position.y)),
        row(PropertyId::Scale, format!("{:.3}, {:.3}", p.scale.x, p.scale.y)),
        row(
            PropertyId::Rotation,
            format!("{:.1}° ({:.3} rad)", p.rotation.to_degrees(), p.rotation),
        ),
        row(PropertyId::Opacity, format!("{:.3}", p.opacity)),
        match &p.gradient {
            Some(g) => Row {
                property: PropertyId::Fill,
                value: format!(
                    "{} gradient, {} stops",
                    match g.kind {
                        kinetic_core::GradientKind::Linear { .. } => "linear",
                        kinetic_core::GradientKind::Radial { .. } => "radial",
                    },
                    g.stops().len()
                ),
                swatch: g.stops().first().map(|s| s.color),
            },
            None => colour(PropertyId::Fill, p.fill),
        },
        colour(PropertyId::Stroke, p.stroke),
        row(PropertyId::StrokeWidth, format!("{:.2}", p.stroke_width)),
        row(PropertyId::Trim, format!("{:.3} to {:.3}", p.trim.x, p.trim.y)),
        row(PropertyId::Blur, format!("{:.2}", p.blur)),
        row(PropertyId::Glow, format!("{:.2}, spread {:.1}", p.glow, p.glow_radius)),
    ]
}

/// The shape and its size, in scene units.
pub(crate) fn describe(shape: &Shape) -> String {
    match shape {
        Shape::Circle { radius } => format!("circle, radius {radius:.1}"),
        Shape::Rect { size } => format!("rect, {:.1} x {:.1}", size.x, size.y),
        Shape::RoundedRect { size, radius } => {
            format!("rounded rect, {:.1} x {:.1}, corners {radius:.1}", size.x, size.y)
        }
        Shape::Polygon { sides, radius } => format!("polygon, {sides} sides, radius {radius:.1}"),
        Shape::Star { points, outer, inner } => {
            format!("star, {points} points, radius {outer:.1} to {inner:.1}")
        }
        Shape::Line { from, to } => {
            format!("line, ({:.1}, {:.1}) to ({:.1}, {:.1})", from.x, from.y, to.x, to.y)
        }
        Shape::Path(path) => format!("path, {} elements", path.els.len()),
        Shape::Group => "group".into(),
        Shape::Image { data, size } => format!(
            "image, {} x {} px, shown {:.1} x {:.1}",
            data.width(),
            data.height(),
            size.x,
            size.y
        ),
        Shape::Outline { contours } => {
            let points: usize = contours.iter().map(Vec::len).sum();
            format!("outline, {} contours, {points} points", contours.len())
        }
    }
}

/// sRGB hex with straight alpha, as a designer would type it: `#f2a03d` or `#f2a03d80`.
pub(crate) fn hex(c: LinearRgba) -> String {
    let [r, g, b, a] = c.to_srgba8();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

/// Draws the inspector for `selected` at `time`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    timeline: Option<&Timeline>,
    selected: Option<NodeId>,
    time: f64,
) {
    ui.heading("Inspector");
    ui.separator();
    let found = timeline.zip(selected).and_then(|(timeline, id)| {
        let state = timeline.evaluate(time);
        let node = state.nodes.into_iter().find(|n| n.id == id)?;
        Some((timeline, node))
    });
    let Some((timeline, node)) = found else {
        ui.weak("Click a shape in the viewport, or a row in the timeline, to inspect it.");
        return;
    };

    ui.label(egui::RichText::new(name_in(timeline, node.id)).strong());
    ui.weak(format!("at {time:.2} s"));
    ui.add_space(6.0);

    let tracks: Vec<_> = timeline.tracks.iter().filter(|t| t.node == node.id).collect();
    let moving = |property| {
        tracks.iter().any(|t| {
            t.property == property && t.segments.iter().any(|s| time >= s.start && time < s.end())
        })
    };
    let animated = |property| tracks.iter().any(|t| t.property == property);
    let accent = egui::Color32::from_rgb(242, 160, 61);
    egui::Grid::new("inspector-properties").num_columns(2).spacing([12.0, 4.0]).striped(true).show(
        ui,
        |ui| {
            for row in rows(&node) {
                let name = property_name(row.property);
                let (moving, animated) = (moving(row.property), animated(row.property));
                ui.horizontal(|ui| {
                    // A filled dot: changing at the playhead. A ring: animated at other
                    // times. Nothing: never animated.
                    let (dot, _) =
                        ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    let colour = ui.visuals().text_color();
                    if moving {
                        ui.painter().circle_filled(dot.center(), 3.5, accent);
                    } else if animated {
                        ui.painter().circle_stroke(dot.center(), 3.0, (1.0, colour));
                    }
                    let text = egui::RichText::new(name);
                    let text = if moving {
                        text.color(accent)
                    } else if animated {
                        text
                    } else {
                        text.weak()
                    };
                    ui.label(text).on_hover_text(if moving {
                        "Changing at the playhead"
                    } else if animated {
                        "Animated, but not at the playhead"
                    } else {
                        "Not animated"
                    });
                });
                ui.horizontal(|ui| {
                    if let Some(c) = row.swatch {
                        let [r, g, b, a] = c.to_srgba8();
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        ui.painter().rect(
                            rect,
                            2.0,
                            egui::Color32::from_rgba_unmultiplied(r, g, b, a),
                            ui.visuals().widgets.noninteractive.bg_stroke,
                            egui::StrokeKind::Inside,
                        );
                    }
                    ui.monospace(row.value);
                });
                ui.end_row();
            }
            ui.horizontal(|ui| {
                ui.add_space(8.0 + ui.spacing().item_spacing.x);
                ui.weak("cap, join");
            });
            ui.monospace(format!("{:?}, {:?}", node.props.cap, node.props.join).to_lowercase());
            ui.end_row();
        },
    );

    ui.add_space(10.0);
    ui.label(egui::RichText::new("Segments").strong());
    if tracks.is_empty() {
        ui.weak("Nothing animates this node.");
    }
    egui::ScrollArea::vertical().id_salt("inspector-segments").show(ui, |ui| {
        for track in &tracks {
            for seg in &track.segments {
                let active = time >= seg.start && time < seg.end();
                let text = format!(
                    "{:<12} {:>6.2}–{:<6.2} {}",
                    property_name(track.property),
                    seg.start,
                    seg.end(),
                    curve_name(&seg.curve)
                );
                let text = egui::RichText::new(text).monospace();
                ui.label(if active { text.color(accent) } else { text });
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::color::palette;
    use kinetic_core::{Circle, DVec2, Scene};

    #[test]
    fn rows_cover_every_property_in_a_fixed_order() {
        let mut s = Scene::new();
        s.add(Circle::new(40.0).fill(palette::red()).at((12.5, -3.0)).opacity(0.5));
        let state = s.build().evaluate(0.0);
        let rows = rows(&state.nodes[0]);
        let names: Vec<_> = rows.iter().map(|r| property_name(r.property)).collect();
        assert_eq!(
            names,
            [
                "shape",
                "position",
                "scale",
                "rotation",
                "opacity",
                "fill",
                "stroke",
                "stroke width",
                "trim",
                "blur",
                "glow"
            ]
        );
        assert_eq!(rows[0].value, "circle, radius 40.0");
        assert_eq!(rows[1].value, "12.50, -3.00");
        assert_eq!(rows[4].value, "0.500");
        assert_eq!(rows[5].swatch, Some(palette::red()));
    }

    #[test]
    fn colours_read_as_srgb_hex() {
        assert_eq!(hex(LinearRgba::from_hex(0xf2a03d)), "#f2a03d");
        assert_eq!(hex(LinearRgba::TRANSPARENT), "#00000000");
    }

    #[test]
    fn rotation_reads_in_degrees_and_radians() {
        let mut s = Scene::new();
        let dot = s.add(Circle::new(10.0));
        s.play(dot.rotate_to(std::f64::consts::FRAC_PI_2), 1.0);
        let state = s.build().evaluate(1.0);
        assert_eq!(rows(&state.nodes[0])[3].value, "90.0° (1.571 rad)");
    }

    #[test]
    fn shapes_are_described_with_their_size() {
        assert_eq!(describe(&Shape::Rect { size: DVec2::new(4.0, 2.0) }), "rect, 4.0 x 2.0");
        let outline = Shape::Outline { contours: vec![vec![DVec2::ZERO; 3], vec![DVec2::ONE; 4]] };
        assert_eq!(describe(&outline), "outline, 2 contours, 7 points");
    }
}
