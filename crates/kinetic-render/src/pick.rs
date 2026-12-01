//! Finding what is under a point, and where a node is drawn: for selecting in an editor.

use kinetic_core::{DVec2, FrameState, NodeId};
use kinetic_vector::Mesh;

use crate::lower::{parts, tessellate};

/// The topmost node drawn at `point`, in frame units (scene units seen through the camera),
/// if any.
///
/// A point exactly inside a node's fill or outline wins; failing that, the topmost node
/// within `slop` scene units of the point, so thin lines can be clicked. `tolerance` is
/// the flattening tolerance, as for [`Frame::from_state`](crate::Frame::from_state).
/// Hidden nodes (opacity 0, collapsed to nothing) are never picked.
pub fn pick(state: &FrameState, point: DVec2, slop: f64, tolerance: f64) -> Option<NodeId> {
    let meshes: Vec<_> = parts(state)
        .into_iter()
        .filter_map(|(node, part, _)| {
            Some((node.id, tessellate(&part, tolerance)?, state.on_frame(node).translation))
        })
        .collect();
    let within = |limit: f64| {
        meshes
            .iter()
            .rev()
            .find(|(_, mesh, at)| distance(mesh, point - *at) <= limit)
            .map(|(id, ..)| *id)
    };
    within(0.0).or_else(|| within(slop.max(0.0)))
}

/// The smallest axis-aligned rectangle around everything `node` draws, its children
/// included, as (min, max) in frame units. `None` if it draws nothing.
pub fn bounds(state: &FrameState, node: NodeId, tolerance: f64) -> Option<(DVec2, DVec2)> {
    let mut found: Option<(DVec2, DVec2)> = None;
    for (owner, part, _) in parts(state) {
        if !state.is_within(owner.id, node) {
            continue;
        }
        let Some(mesh) = tessellate(&part, tolerance) else { continue };
        for v in &mesh.vertices {
            let v =
                DVec2::new(f64::from(v[0]), f64::from(v[1])) + state.on_frame(owner).translation;
            found = Some(match found {
                Some((min, max)) => (min.min(v), max.max(v)),
                None => (v, v),
            });
        }
    }
    found
}

/// Distance from `p` to the nearest triangle of `mesh`; zero inside one.
fn distance(mesh: &Mesh, p: DVec2) -> f64 {
    let vertex = |i: u32| {
        let v = mesh.vertices[i as usize];
        DVec2::new(f64::from(v[0]), f64::from(v[1]))
    };
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| triangle_distance(p, vertex(t[0]), vertex(t[1]), vertex(t[2])))
        .fold(f64::INFINITY, f64::min)
}

fn triangle_distance(p: DVec2, a: DVec2, b: DVec2, c: DVec2) -> f64 {
    let side = |u: DVec2, v: DVec2| (v - u).perp_dot(p - u);
    let (d1, d2, d3) = (side(a, b), side(b, c), side(c, a));
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    if !(has_negative && has_positive) {
        return 0.0;
    }
    segment_distance(p, a, b).min(segment_distance(p, b, c)).min(segment_distance(p, c, a))
}

fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 {
        ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a + ab * t).distance(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::color::palette;
    use kinetic_core::{Circle, Line, Rect, Scene};

    fn scene() -> FrameState {
        let mut s = Scene::new();
        // A big square, a circle over its right half, a line off to the left, a hidden dot.
        s.add(Rect::new(200.0, 200.0).fill(palette::blue()));
        s.add(Circle::new(50.0).fill(palette::red()).at((80.0, 0.0)));
        s.add(Line::new((-300.0, -100.0), (-300.0, 100.0)).stroke(palette::WHITE, 2.0));
        s.add(Circle::new(20.0).at((0.0, 300.0)).opacity(0.0));
        s.build().evaluate(0.0)
    }

    #[test]
    fn the_topmost_node_under_the_point_is_picked() {
        let state = scene();
        assert_eq!(pick(&state, DVec2::new(80.0, 0.0), 0.0, 0.1), Some(NodeId(1)));
        assert_eq!(pick(&state, DVec2::new(-50.0, 0.0), 0.0, 0.1), Some(NodeId(0)));
        assert_eq!(pick(&state, DVec2::new(500.0, 0.0), 0.0, 0.1), None);
    }

    #[test]
    fn hidden_nodes_cannot_be_picked() {
        assert_eq!(pick(&scene(), DVec2::new(0.0, 300.0), 0.0, 0.1), None);
    }

    #[test]
    fn slop_reaches_thin_lines_but_never_beats_a_hit() {
        let state = scene();
        let near = DVec2::new(-296.0, 0.0);
        assert_eq!(pick(&state, near, 0.0, 0.1), None);
        assert_eq!(pick(&state, near, 4.0, 0.1), Some(NodeId(2)));
        // Inside the square, near the circle's edge: the square was hit, the circle only near.
        assert_eq!(pick(&state, DVec2::new(27.0, 0.0), 6.0, 0.1), Some(NodeId(0)));
    }

    #[test]
    fn bounds_wrap_what_a_node_draws() {
        let state = scene();
        let (min, max) = bounds(&state, NodeId(1), 0.01).expect("drawn");
        assert!((min - DVec2::new(30.0, -50.0)).length() < 0.05, "{min}");
        assert!((max - DVec2::new(130.0, 50.0)).length() < 0.05, "{max}");
        // The line's bounds include its stroke width.
        let (min, max) = bounds(&state, NodeId(2), 0.01).expect("drawn");
        assert!((max.x - min.x - 2.0).abs() < 1e-6 && max.y >= 100.0);
        assert_eq!(bounds(&state, NodeId(3), 0.01), None);
    }

    #[test]
    fn distance_to_a_triangle() {
        let (a, b, c) = (DVec2::ZERO, DVec2::new(10.0, 0.0), DVec2::new(0.0, 10.0));
        assert_eq!(triangle_distance(DVec2::new(1.0, 1.0), a, b, c), 0.0);
        assert_eq!(triangle_distance(DVec2::new(-3.0, 5.0), a, b, c), 3.0);
        assert!((triangle_distance(DVec2::new(10.0, 10.0), a, b, c) - 50f64.sqrt()).abs() < 1e-9);
    }

    #[test]
    fn picking_and_bounds_follow_groups() {
        use kinetic_core::Group;
        let mut s = Scene::new();
        let g = s.add(Group::new().at((100.0, 0.0)).rotation(std::f64::consts::FRAC_PI_2));
        let bar = s.add_to(&g, Rect::new(40.0, 10.0).at((20.0, 0.0)));
        s.add_to(&g, Circle::new(5.0).at((-20.0, 0.0)));
        let state = s.build().evaluate(0.0);
        // Turned a quarter, the bar stands upright above the group's origin.
        assert_eq!(pick(&state, DVec2::new(100.0, 35.0), 0.0, 0.1), Some(bar.id()));
        assert_eq!(pick(&state, DVec2::new(120.0, 0.0), 0.0, 0.1), None);
        let (min, max) = bounds(&state, g.id(), 0.01).expect("the group draws its children");
        assert!((min - DVec2::new(95.0, -25.0)).length() < 0.05, "{min}");
        assert!((max - DVec2::new(105.0, 40.0)).length() < 0.05, "{max}");
    }
}
