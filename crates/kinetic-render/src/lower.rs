//! Turning an evaluated scene into something drawable.

use kinetic_core::{DMat2, DVec2, FrameState, LinearRgba, NodeState, Shape};
use kinetic_vector::{fill, node_path, stroke, trim, Mesh, StrokeStyle};

use crate::{Frame, Item, Layer, Paint};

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
            // An image or a gradient brings its own colour; the part is painted with it.
            Shape::Image { .. } => parts.push((node, base, kinetic_core::color::palette::WHITE)),
            Shape::Line { .. } => {}
            _ if p.gradient.is_some() => {
                parts.push((node, base, kinetic_core::color::palette::WHITE))
            }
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
    let mut owners = Vec::new();
    let items: Vec<Item> = parts(state)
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
                (_, None) if node.props.gradient.is_some() => {
                    let inverse = part.transform.inverse();
                    let gradient = node.props.gradient.filter(|_| inverse.is_finite())?;
                    Paint::Gradient { gradient: Box::new(gradient), inverse }
                }
                _ => Paint::Solid,
            };
            let mesh = mesh_for(&part)?;
            let color = color.with_opacity(node.alpha as f32);
            owners.push(node.id);
            Some(Item { mesh, color, offset: state.on_frame(node).translation, paint })
        })
        .collect();
    let layers = layers(state, &owners);
    Frame { background: state.background, size: state.size, items, layers }
}

/// A layer for every visible node with a blur or glow, over the items it and its children
/// drew (`owners` names each item's node). Nodes draw depth first, so those items are
/// contiguous. The camera's layer covers the whole frame. Radii are converted to frame
/// units by how much the node is scaled on screen.
fn layers(state: &FrameState, owners: &[kinetic_core::NodeId]) -> Vec<Layer> {
    let mut layers = Vec::new();
    for node in &state.nodes {
        let p = &node.props;
        if !(p.blur > 0.0 || p.glow > 0.0) || node.alpha <= 0.0 {
            continue;
        }
        let range = if state.camera == Some(node.id) {
            Some((0, owners.len()))
        } else {
            let first = owners.iter().position(|&o| state.is_within(o, node.id));
            let last = owners.iter().rposition(|&o| state.is_within(o, node.id));
            first.zip(last).map(|(a, b)| (a, b + 1))
        };
        let Some((start, end)) = range.filter(|(a, b)| a < b) else { continue };
        let scale = state.on_frame(node).matrix2.determinant().abs().sqrt();
        layers.push(Layer {
            start,
            end,
            blur: p.blur * scale,
            glow: p.glow,
            glow_radius: p.glow_radius * scale,
        });
    }
    layers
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

    #[test]
    fn effects_become_layers_over_a_node_and_its_children() {
        use kinetic_core::Group;
        let mut s = Scene::new();
        s.add(Circle::new(5.0)); // item 0
        let g = s.add(Group::new().scale(2.0).blur(3.0)); // draws nothing itself
        s.add_to(&g, Rect::new(4.0, 4.0)); // item 1
        s.add_to(&g, Circle::new(2.0).glow(1.5, 4.0)); // item 2
        s.add(Rect::new(1.0, 1.0)); // item 3
        let frame = Frame::from_state(&s.build().evaluate(0.0), 0.1);
        let mut layers = frame.layers.clone();
        layers.sort_by_key(|l| (l.start, std::cmp::Reverse(l.end)));
        // The group's blur covers both children, doubled with its scale; the glowing
        // child has its own layer inside, its radius doubled by the group too.
        assert_eq!(layers.len(), 2);
        assert_eq!((layers[0].start, layers[0].end, layers[0].blur), (1, 3, 6.0));
        assert_eq!((layers[1].start, layers[1].end), (2, 3));
        assert_eq!((layers[1].glow, layers[1].glow_radius), (1.5, 8.0));
    }

    #[test]
    fn the_camera_blurs_the_whole_frame_and_animates() {
        let mut s = Scene::new();
        s.add(Circle::new(5.0));
        s.add(Rect::new(4.0, 4.0));
        let camera = s.camera();
        s.play(camera.blur_to(10.0), (1.0, kinetic_core::Ease::Linear));
        let tl = s.build();
        assert!(Frame::from_state(&tl.evaluate(0.0), 0.1).layers.is_empty());
        let half = Frame::from_state(&tl.evaluate(0.5), 0.1);
        assert_eq!(half.layers.len(), 1);
        assert_eq!((half.layers[0].start, half.layers[0].end, half.layers[0].blur), (0, 2, 5.0));
    }
}
