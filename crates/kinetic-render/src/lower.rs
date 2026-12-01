//! Turning an evaluated scene into something drawable.

use kinetic_core::{DMat2, DVec2, FrameState, LinearRgba, NodeState, Shape};
use kinetic_vector::{fill, node_path, stroke, trim, Mesh, StrokeStyle};

use crate::{Frame, Item, Paint};

/// One mesh a node needs: its fill, or its outline when `outline` is set.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Part<'a> {
    pub shape: &'a Shape,
    /// Scale, rotation and shear, from the node and its groups.
    pub transform: DMat2,
    /// The stroke style, its width already scaled, and the (start, end) trim.
    pub outline: Option<(StrokeStyle, DVec2)>,
}

/// Tessellates one part. `None` when the path collapsed to nothing.
pub(crate) fn tessellate(part: &Part, tolerance: f64) -> Option<Mesh> {
    let path = node_path(part.shape, part.transform);
    let mesh = match part.outline {
        None => fill(&path, tolerance),
        Some((style, t)) => stroke(&trim(&path, t.x, t.y), &style, tolerance),
    };
    mesh.ok().filter(|m| !m.is_empty())
}

/// Every part of every visible node in draw order, with the node it belongs to and its
/// colour (before the node's opacity is applied). Rendering and picking both go through
/// this, so what can be clicked is exactly what is drawn.
pub(crate) fn parts(state: &FrameState) -> Vec<(&NodeState, Part<'_>, LinearRgba)> {
    let mut parts = Vec::new();
    for node in state.draw_order().into_iter().map(|i| &state.nodes[i]) {
        // A group draws nothing itself; its children follow it in the draw order.
        if node.alpha <= 0.0 || matches!(node.shape, Shape::Group) {
            continue;
        }
        let p = &node.props;
        // Seen through the camera, so curves are flattened for how large they appear.
        let transform = state.on_frame(node).matrix2;
        let base = Part { shape: &node.shape, transform, outline: None };
        match node.shape {
            // An image has no fill colour: its part is painted with the picture.
            Shape::Image { .. } => parts.push((node, base, kinetic_core::color::palette::WHITE)),
            Shape::Line { .. } => {}
            _ if p.fill.a > 0.0 => parts.push((node, base, p.fill)),
            _ => {}
        }
        let width = p.stroke_width * transform.determinant().abs().sqrt();
        if width > 0.0 && p.stroke.a > 0.0 {
            let style = StrokeStyle { width, cap: p.cap, join: p.join };
            parts.push((node, Part { outline: Some((style, p.trim)), ..base }, p.stroke));
        }
    }
    parts
}

/// Builds a frame from `state`, asking `mesh_for` for each part's mesh in draw order.
pub(crate) fn lower(state: &FrameState, mut mesh_for: impl FnMut(&Part) -> Option<Mesh>) -> Frame {
    let items = parts(state)
        .into_iter()
        .filter_map(|(node, part, color)| {
            let paint = match (&node.shape, part.outline) {
                (Shape::Image { data, size }, None) => {
                    // A node squashed flat shows nothing; its picture cannot be mapped.
                    let inverse = part.transform.inverse();
                    if !inverse.is_finite() {
                        return None;
                    }
                    Paint::Image { data: data.clone(), size: *size, inverse }
                }
                _ => Paint::Solid,
            };
            let mesh = mesh_for(&part)?;
            let color = color.with_opacity(node.alpha as f32);
            Some(Item { mesh, color, offset: state.on_frame(node).translation, paint })
        })
        .collect();
    Frame { background: state.background, size: state.size, items, layers: Vec::new() }
}

impl Frame {
    /// Tessellates every node of `state` into a drawable frame.
    ///
    /// Each node gives its fill and then its outline, so the outline is drawn on top. A line
    /// has no fill. The outline is cut to the node's `trim` range and its width grows with
    /// the node's scale (by the square root of the area scale, so a squashed node keeps an
    /// even-looking outline).
    ///
    /// `tolerance` is the curve flattening tolerance in scene units; pass the size of a
    /// fraction of a pixel at the output resolution. Fully transparent nodes and parts are
    /// skipped, and so is a path that cannot be tessellated (it has collapsed to nothing).
    /// [`MeshCache::frame`](crate::MeshCache::frame) gives the same frame while reusing
    /// meshes from the frame before.
    pub fn from_state(state: &FrameState, tolerance: f64) -> Self {
        lower(state, |part| tessellate(part, tolerance))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::color::palette;
    use kinetic_core::{Circle, Line, LineCap, Rect, Scene};

    #[test]
    fn one_item_per_visible_node_in_order() {
        let mut s = Scene::new();
        let a = s.add(Circle::new(10.0).fill(palette::red()).at((5.0, 6.0)));
        s.add(Rect::new(4.0, 4.0).opacity(0.0));
        s.add(Rect::new(4.0, 4.0).fill(palette::blue()));
        s.play(a.fade_to(0.5), 1.0);
        let frame = Frame::from_state(&s.build().evaluate(1.0), 0.1);
        assert_eq!(frame.items.len(), 2);
        assert_eq!(frame.items[0].offset, kinetic_core::DVec2::new(5.0, 6.0));
        assert_eq!(frame.items[0].color, palette::red().with_opacity(0.5));
        assert_eq!(frame.items[1].color, palette::blue());
    }

    #[test]
    fn scale_changes_the_mesh_not_the_offset() {
        let mut s = Scene::new();
        let a = s.add(Rect::new(10.0, 10.0));
        s.play(a.scale_to(2.0), 1.0);
        let tl = s.build();
        let before = Frame::from_state(&tl.evaluate(0.0), 0.1);
        let after = Frame::from_state(&tl.evaluate(1.0), 0.1);
        assert!((after.items[0].mesh.area() - 4.0 * before.items[0].mesh.area()).abs() < 1e-6);
    }

    #[test]
    fn outline_is_drawn_over_the_fill() {
        let mut s = Scene::new();
        s.add(Circle::new(10.0).fill(palette::red()).stroke(palette::blue(), 2.0));
        let frame = Frame::from_state(&s.build().evaluate(0.0), 0.1);
        assert_eq!(frame.items.len(), 2);
        assert_eq!((frame.items[0].color, frame.items[1].color), (palette::red(), palette::blue()));
    }

    fn line(width: f64) -> Line {
        Line::new((0.0, 0.0), (100.0, 0.0)).stroke(palette::WHITE, width).line_cap(LineCap::Butt)
    }

    #[test]
    fn a_line_has_only_an_outline() {
        let mut s = Scene::new();
        s.add(line(10.0));
        let frame = Frame::from_state(&s.build().evaluate(0.0), 0.1);
        assert_eq!(frame.items.len(), 1);
        assert!((frame.items[0].mesh.area() - 1000.0).abs() < 1e-3);
    }

    #[test]
    fn trim_draws_part_of_the_outline() {
        let mut s = Scene::new();
        let a = s.add(line(10.0).trim(0.0, 0.0));
        s.play(a.trim_to(0.0, 1.0), (1.0, kinetic_core::Ease::Linear));
        let tl = s.build();
        assert!(Frame::from_state(&tl.evaluate(0.0), 0.1).items.is_empty());
        let half = Frame::from_state(&tl.evaluate(0.5), 0.1);
        assert!((half.items[0].mesh.area() - 500.0).abs() < 1e-3);
    }

    #[test]
    fn outline_width_follows_scale() {
        let mut s = Scene::new();
        let a = s.add(line(10.0));
        s.play(a.scale_to(2.0), 1.0);
        let frame = Frame::from_state(&s.build().evaluate(1.0), 0.1);
        // Twice as long and twice as wide.
        assert!((frame.items[0].mesh.area() - 4000.0).abs() < 1e-2);
    }

    #[test]
    fn transparent_fill_is_skipped() {
        let mut s = Scene::new();
        s.add(Rect::new(4.0, 4.0).fill(kinetic_core::LinearRgba::TRANSPARENT));
        assert!(Frame::from_state(&s.build().evaluate(0.0), 0.1).items.is_empty());
    }

    #[test]
    fn grouped_nodes_draw_where_their_group_puts_them() {
        use kinetic_core::Group;
        let mut s = Scene::new();
        let g = s.add(Group::new().at((100.0, 50.0)).scale(2.0).opacity(0.5));
        s.add_to(&g, Rect::new(10.0, 10.0).fill(palette::red()).at((5.0, 0.0)));
        s.add(Circle::new(1.0).fill(palette::blue()));
        let frame = Frame::from_state(&s.build().evaluate(0.0), 0.1);
        // The group draws nothing; its child comes first, in place, doubled and half faded.
        assert_eq!(frame.items.len(), 2);
        assert_eq!(frame.items[0].offset, kinetic_core::DVec2::new(110.0, 50.0));
        assert!((frame.items[0].mesh.area() - 400.0).abs() < 1e-6);
        assert_eq!(frame.items[0].color, palette::red().with_opacity(0.5));
        assert_eq!(frame.items[1].color, palette::blue());
    }

    #[test]
    fn a_faded_group_hides_its_children() {
        use kinetic_core::Group;
        let mut s = Scene::new();
        let g = s.add(Group::new().opacity(0.0));
        s.add_to(&g, Circle::new(10.0));
        assert!(Frame::from_state(&s.build().evaluate(0.0), 0.1).items.is_empty());
    }

    #[test]
    fn the_camera_zooms_into_the_scene_before_tessellation() {
        let mut s = Scene::new();
        s.add(Circle::new(10.0).fill(palette::red()).at((50.0, 0.0)));
        let camera = s.camera();
        s.play(kinetic_core::Action::all([camera.pan_to((50.0, 0.0)), camera.zoom_to(4.0)]), 1.0);
        let tl = s.build();
        let frame = Frame::from_state(&tl.evaluate(1.0), 0.1);
        // Centred, and four times wider: sixteen times the area, flattened at frame scale.
        assert_eq!(frame.items[0].offset, kinetic_core::DVec2::ZERO);
        let area = frame.items[0].mesh.area();
        // Flattened to 0.1 frame units the polygon loses about 13 of the 5027; flattened in
        // scene units and then zoomed it would lose about 67.
        let exact = 1600.0 * std::f64::consts::PI;
        assert!(area < exact && area > exact - 30.0, "{area}");
    }
}
