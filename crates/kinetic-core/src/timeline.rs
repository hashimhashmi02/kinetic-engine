//! A compiled scene: nodes, tracks, and evaluation at any time.

use glam::{DAffine2, DVec2};
use serde::{Deserialize, Serialize};

use crate::color::LinearRgba;
use crate::node::{NodeDef, NodeId, PropertyId, Props, Shape};
use crate::track::Track;
use crate::value::Value;

/// Everything a scene does, as data. Built once by running scene code; after that, any
/// frame is a pure function of time via [`Timeline::evaluate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    /// Size of the visible scene rectangle in scene units, centred on the origin.
    pub size: DVec2,
    /// Colour behind everything.
    pub background: LinearRgba,
    /// Length in seconds.
    pub duration: f64,
    /// Nodes in creation order; a node's index is its [`NodeId`].
    pub nodes: Vec<NodeDef>,
    /// Tracks sorted by node, then property.
    pub tracks: Vec<Track>,
    /// The node that is the camera, if the scene has one (see `Scene::camera`).
    #[serde(default)]
    pub camera: Option<NodeId>,
    /// Motion blur for renders of this timeline, if any.
    #[serde(default)]
    pub motion_blur: Option<MotionBlur>,
    /// A sound file that plays with the scene from time 0, as a path relative to the scene
    /// crate's folder, if any (see `Scene::set_soundtrack`). Evaluation never reads it.
    #[serde(default)]
    pub soundtrack: Option<String>,
}

/// Motion blur: each frame is the average of the scene at several moments spread across
/// part of the frame's interval, as a film camera's shutter blurs movement.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MotionBlur {
    /// How much of a frame's interval the shutter is open: 0.5 is the classic 180 degree
    /// shutter, 1 smears across the whole interval.
    pub shutter: f64,
    /// Moments averaged per frame; more is smoother and slower.
    pub samples: u32,
}

impl MotionBlur {
    /// At most this many samples per frame.
    pub const MAX_SAMPLES: u32 = 64;

    /// The moments averaged for the frame at `t` seconds rendered at `fps`: `samples`
    /// evenly spaced times centred on `t`, spanning `shutter / fps` seconds. Computed from
    /// `t`, so any frame's samples can be found on its own.
    pub fn times(&self, t: f64, fps: f64) -> Vec<f64> {
        let n = self.samples.clamp(1, Self::MAX_SAMPLES);
        let open = if fps > 0.0 { self.shutter.clamp(0.0, 1.0) / fps } else { 0.0 };
        (0..n).map(|k| t + open * ((f64::from(k) + 0.5) / f64::from(n) - 0.5)).collect()
    }
}

/// One node at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeState {
    /// Which node this is.
    pub id: NodeId,
    /// What it draws at this moment; morphs change it over time.
    pub shape: Shape,
    /// The node's own properties, relative to its parent.
    pub props: Props,
    /// The node it belongs to, if any.
    pub parent: Option<NodeId>,
    /// Node space to scene space: the parent's transform, then the node's position,
    /// rotation and scale.
    pub world: DAffine2,
    /// The node's opacity times every ancestor's.
    pub alpha: f64,
}

impl NodeState {
    /// The node's own transform: scale, then rotate, then move to its position.
    pub fn local(&self) -> DAffine2 {
        let p = &self.props;
        DAffine2::from_scale_angle_translation(p.scale, p.rotation, p.position)
    }
}

impl NodeState {
    /// Sets one property, the shape included. A value of the wrong kind is ignored.
    pub fn set(&mut self, property: PropertyId, value: Value) {
        match (property, value) {
            (PropertyId::Shape, Value::Shape(shape)) => self.shape = shape,
            (property, value) => self.props.set(property, value),
        }
    }
}

/// The whole scene at one moment: what the renderer draws.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameState {
    /// The moment, in seconds.
    pub time: f64,
    /// The frame's width and height in scene units.
    pub size: DVec2,
    /// The colour behind everything.
    pub background: LinearRgba,
    /// In creation order; see [`FrameState::draw_order`] for drawing order.
    pub nodes: Vec<NodeState>,
    /// Scene space to the frame: the inverse of the camera's placement, so that the
    /// camera's position lands in the middle of the frame, turned and zoomed as it is.
    /// The identity without a camera.
    pub view: DAffine2,
    /// The camera node, if any: its effects apply to the whole frame.
    pub camera: Option<NodeId>,
}

/// Where a camera sits in its parent: at its position, turned by its rotation, and
/// covering `1 / zoom` of the frame, where its scale is the zoom. Its inverse is the view;
/// nodes inside the camera are placed relative to the frame and stay fixed on screen.
fn camera_placement(props: &crate::node::Props) -> DAffine2 {
    let zoom = props.scale.x.abs().max(1e-6);
    DAffine2::from_scale_angle_translation(DVec2::splat(1.0 / zoom), props.rotation, props.position)
}

impl FrameState {
    /// Indices into `nodes` in drawing order: each node, then its children in the order
    /// they were added, depth first. Without groups this is creation order.
    pub fn draw_order(&self) -> Vec<usize> {
        let n = self.nodes.len();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
        let mut roots = Vec::new();
        for (i, node) in self.nodes.iter().enumerate() {
            match node.parent.map(|p| p.0 as usize).filter(|&p| p < i) {
                Some(p) => children[p].push(i),
                None => roots.push(i),
            }
        }
        let mut order = Vec::with_capacity(n);
        let mut stack: Vec<usize> = roots.into_iter().rev().collect();
        while let Some(i) = stack.pop() {
            order.push(i);
            stack.extend(children[i].iter().rev());
        }
        order
    }

    /// Where `node` lands in the frame: its world transform seen through the camera.
    pub fn on_frame(&self, node: &NodeState) -> DAffine2 {
        self.view * node.world
    }

    /// Whether `node` is `ancestor` or lies inside it.
    pub fn is_within(&self, node: NodeId, ancestor: NodeId) -> bool {
        let mut at = Some(node);
        while let Some(id) = at {
            if id == ancestor {
                return true;
            }
            at = self.nodes.get(id.0 as usize).and_then(|n| n.parent).filter(|p| p.0 < id.0);
        }
        false
    }
}

impl Timeline {
    /// The scene at time `t` seconds. Pure: the same `t` always gives the same frame, in
    /// any order of calls. Times outside `[0, duration]` hold the first or last frame, and
    /// NaN is treated as 0.
    pub fn evaluate(&self, t: f64) -> FrameState {
        let t = if t.is_nan() { 0.0 } else { t };
        let mut nodes: Vec<NodeState> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, def)| NodeState {
                id: NodeId(i as u32),
                shape: def.shape.clone(),
                props: def.initial,
                parent: def.parent,
                world: DAffine2::IDENTITY,
                alpha: 1.0,
            })
            .collect();
        for track in &self.tracks {
            if let Some(node) = nodes.get_mut(track.node.0 as usize) {
                node.set(track.property, track.value_at(t));
            }
        }
        // Parents come before their children, so one pass in id order resolves every
        // ancestor first. A parent id that is not earlier is treated as no parent.
        let camera = self.camera.map(|c| c.0 as usize).filter(|&c| c < nodes.len());
        for i in 0..nodes.len() {
            let parent = nodes[i].parent.map(|p| p.0 as usize).filter(|&p| p < i);
            let (world, alpha) = match parent {
                Some(p) => (nodes[p].world, nodes[p].alpha),
                None => (DAffine2::IDENTITY, 1.0),
            };
            let node = &mut nodes[i];
            let local =
                if camera == Some(i) { camera_placement(&node.props) } else { node.local() };
            node.world = world * local;
            node.alpha = alpha * node.props.opacity;
        }
        let view = camera.map_or(DAffine2::IDENTITY, |c| nodes[c].world.inverse());
        let view = if view.is_finite() { view } else { DAffine2::IDENTITY };
        let camera = camera.map(|c| NodeId(c as u32));
        FrameState { time: t, size: self.size, background: self.background, nodes, view, camera }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::palette;
    use crate::ease::Ease;
    use crate::node::{Circle, Node, PropertyId};
    use crate::track::Curve;
    use crate::value::Value;

    fn timeline() -> Timeline {
        let mut track =
            Track::new(NodeId(0), PropertyId::Position, Value::Vec2(DVec2::new(-100.0, 0.0)));
        track.push(0.0, 2.0, Value::Vec2(DVec2::new(100.0, 0.0)), Curve::Ease(Ease::Linear));
        Timeline {
            size: DVec2::new(640.0, 360.0),
            background: palette::ink(),
            duration: 2.0,
            nodes: vec![
                Circle::new(10.0).at((-100.0, 0.0)).def(),
                Circle::new(5.0).fill(palette::red()).def(),
            ],
            tracks: vec![track],
            camera: None,
            motion_blur: None,
            soundtrack: None,
        }
    }

    #[test]
    fn evaluates_tracks_onto_their_nodes() {
        let frame = timeline().evaluate(1.0);
        assert_eq!(frame.nodes.len(), 2);
        assert_eq!(frame.nodes[0].props.position, DVec2::ZERO);
        // The second node has no tracks and keeps its initial values.
        assert_eq!(frame.nodes[1].props.fill, palette::red());
        assert_eq!(frame.nodes[1].id, NodeId(1));
    }

    #[test]
    fn same_time_gives_same_frame_in_any_order() {
        let tl = timeline();
        let (a1, b1) = (tl.evaluate(0.3), tl.evaluate(1.7));
        let (b2, a2) = (tl.evaluate(1.7), tl.evaluate(0.3));
        assert_eq!(a1, a2);
        assert_eq!(b1, b2);
    }

    #[test]
    fn holds_ends_outside_the_range_and_survives_nan() {
        let tl = timeline();
        assert_eq!(tl.evaluate(-3.0).nodes[0].props.position, DVec2::new(-100.0, 0.0));
        assert_eq!(tl.evaluate(9.0).nodes[0].props.position, DVec2::new(100.0, 0.0));
        assert_eq!(tl.evaluate(f64::NAN).nodes, tl.evaluate(0.0).nodes);
    }

    #[test]
    fn track_for_a_missing_node_is_ignored() {
        let mut tl = timeline();
        tl.tracks.push(Track::new(NodeId(7), PropertyId::Opacity, Value::Scalar(0.0)));
        assert_eq!(tl.evaluate(1.0).nodes.len(), 2);
    }

    mod groups {
        use super::*;
        use crate::node::{Group, Rect};
        use crate::scene::Scene;

        fn close(a: DVec2, b: DVec2) -> bool {
            (a - b).length() < 1e-9
        }

        #[test]
        fn children_move_turn_scale_and_fade_with_their_group() {
            let mut s = Scene::new();
            let g = s.add(
                Group::new()
                    .at((100.0, 0.0))
                    .rotation(std::f64::consts::FRAC_PI_2)
                    .scale(2.0)
                    .opacity(0.5),
            );
            let dot = s.add_to(&g, Circle::new(1.0).at((10.0, 0.0)).opacity(0.5));
            let frame = s.build().evaluate(0.0);
            let child = &frame.nodes[dot.id().0 as usize];
            // 10 units right, doubled and turned a quarter left, then moved with the group.
            assert!(
                close(child.world.translation, DVec2::new(100.0, 20.0)),
                "{}",
                child.world.translation
            );
            assert!(close(child.world.transform_vector2(DVec2::X), DVec2::new(0.0, 2.0)));
            assert_eq!(child.alpha, 0.25);
            assert_eq!(child.props.position, DVec2::new(10.0, 0.0), "props stay local");
        }

        #[test]
        fn animating_the_group_carries_the_children() {
            let mut s = Scene::new();
            let g = s.add(Group::new());
            let a = s.add_to(&g, Rect::new(2.0, 2.0).at((5.0, 0.0)));
            s.play(g.move_to((0.0, 50.0)), (1.0, Ease::Linear));
            let tl = s.build();
            let half = tl.evaluate(0.5);
            assert!(close(half.nodes[a.id().0 as usize].world.translation, DVec2::new(5.0, 25.0)));
        }

        #[test]
        fn nested_groups_compose() {
            let mut s = Scene::new();
            let outer = s.add(Group::new().at((1.0, 0.0)).scale(3.0));
            let inner = s.add_to(&outer, Group::new().at((1.0, 0.0)));
            let leaf = s.add_to(&inner, Circle::new(1.0).at((1.0, 0.0)));
            let frame = s.build().evaluate(0.0);
            assert!(close(
                frame.nodes[leaf.id().0 as usize].world.translation,
                DVec2::new(7.0, 0.0)
            ));
            assert!(frame.is_within(leaf.id(), outer.id()));
            assert!(!frame.is_within(outer.id(), leaf.id()));
        }

        #[test]
        fn a_group_is_drawn_with_its_children_together() {
            let mut s = Scene::new();
            let g = s.add(Group::new()); // 0
            s.add(Circle::new(1.0)); // 1, added after the group but outside it
            s.add_to(&g, Circle::new(1.0)); // 2
            let inner = s.add_to(&g, Group::new()); // 3
            s.add_to(&inner, Circle::new(1.0)); // 4
            s.add_to(&g, Circle::new(1.0)); // 5
            assert_eq!(s.build().evaluate(0.0).draw_order(), [0, 2, 3, 4, 5, 1]);
        }

        #[test]
        fn without_groups_drawing_follows_creation() {
            let frame = timeline().evaluate(0.0);
            assert_eq!(frame.draw_order(), [0, 1]);
            assert_eq!(frame.nodes[0].world, frame.nodes[0].local());
        }

        #[test]
        fn a_bad_parent_link_is_treated_as_none() {
            let mut tl = timeline();
            tl.nodes[0].parent = Some(NodeId(1));
            let frame = tl.evaluate(0.0);
            assert_eq!(frame.nodes[0].world, frame.nodes[0].local());
            assert_eq!(frame.draw_order(), [0, 1]);
        }

        #[test]
        fn timelines_saved_before_groups_still_load() {
            let json =
                serde_json::to_string(&timeline()).expect("encode").replace(",\"parent\":null", "");
            assert!(!json.contains("parent"));
            let back: Timeline = serde_json::from_str(&json).expect("decode");
            assert_eq!(back, timeline());
        }
    }

    mod camera {
        use super::*;
        use crate::node::Rect;
        use crate::scene::Scene;

        fn close(a: DVec2, b: DVec2) -> bool {
            (a - b).length() < 1e-9
        }

        #[test]
        fn without_a_camera_the_view_is_the_identity() {
            assert_eq!(timeline().evaluate(0.5).view, DAffine2::IDENTITY);
        }

        #[test]
        fn the_camera_pans_zooms_and_turns_the_view() {
            let mut s = Scene::new();
            let dot = s.add(Circle::new(1.0).at((100.0, 0.0)));
            let camera = s.camera();
            s.play(
                crate::scene::Action::all([
                    camera.pan_to((100.0, 0.0)),
                    camera.zoom_to(2.0),
                    camera.rotate_to(std::f64::consts::FRAC_PI_2),
                ]),
                (1.0, Ease::Linear),
            );
            let tl = s.build();
            assert_eq!(tl.camera, Some(camera.id()));
            assert_eq!(tl.evaluate(0.0).view, DAffine2::IDENTITY);
            let end = tl.evaluate(1.0);
            let on_frame = |p: DVec2| end.view.transform_point2(p);
            // The camera's point is mid-frame; 10 units to its right appear 20 units away,
            // and turned a quarter the other way, since the camera turned left.
            assert!(close(on_frame(DVec2::new(100.0, 0.0)), DVec2::ZERO));
            assert!(
                close(on_frame(DVec2::new(110.0, 0.0)), DVec2::new(0.0, -20.0)),
                "{}",
                on_frame(DVec2::new(110.0, 0.0))
            );
            assert!(close(end.on_frame(&end.nodes[dot.id().0 as usize]).translation, DVec2::ZERO));
        }

        #[test]
        fn nodes_inside_the_camera_stay_put_on_screen() {
            let mut s = Scene::new();
            let camera = s.camera();
            let title = s.add_to(&camera, Rect::new(10.0, 10.0).at((0.0, -300.0)));
            s.play(
                crate::scene::Action::all([camera.pan_to((500.0, 200.0)), camera.zoom_to(3.0)]),
                1.0,
            );
            let tl = s.build();
            for t in [0.0, 0.5, 1.0] {
                let frame = tl.evaluate(t);
                let placed = frame.on_frame(&frame.nodes[title.id().0 as usize]);
                assert!(close(placed.translation, DVec2::new(0.0, -300.0)), "at {t}");
                assert!((placed.matrix2.determinant() - 1.0).abs() < 1e-9, "unscaled at {t}");
            }
        }

        #[test]
        fn asking_twice_gives_the_same_camera() {
            let mut s = Scene::new();
            let a = s.camera();
            let b = s.camera();
            assert_eq!(a, b);
            assert_eq!(s.build().nodes.len(), 1);
        }

        #[test]
        fn a_zero_zoom_cannot_break_the_view() {
            let mut s = Scene::new();
            let camera = s.camera();
            s.play(camera.zoom_to(0.0), 1.0);
            let view = s.build().evaluate(1.0).view;
            assert!(view.is_finite());
        }
    }

    #[test]
    fn a_soundtrack_is_carried_but_never_changes_a_frame() {
        let mut s = crate::scene::Scene::new();
        s.set_soundtrack("audio/theme.m4a");
        let with = s.build();
        assert_eq!(with.soundtrack.as_deref(), Some("audio/theme.m4a"));
        let without = Timeline { soundtrack: None, ..with.clone() };
        assert_eq!(with.evaluate(0.5), without.evaluate(0.5));
        assert_eq!(crate::scene::Scene::new().build().soundtrack, None);
    }

    mod motion_blur {
        use super::*;
        use crate::scene::Scene;
        use proptest::prelude::*;

        #[test]
        fn a_half_shutter_at_24_fps_spans_a_48th_of_a_second() {
            let blur = MotionBlur { shutter: 0.5, samples: 4 };
            let times = blur.times(1.0, 24.0);
            let expected = [-3.0, -1.0, 1.0, 3.0].map(|k: f64| 1.0 + k / 8.0 / 48.0);
            for (t, e) in times.iter().zip(expected) {
                assert!((t - e).abs() < 1e-12, "{times:?}");
            }
        }

        #[test]
        fn the_scene_setting_reaches_the_timeline() {
            let mut s = Scene::new();
            s.set_motion_blur(0.5, 8);
            assert_eq!(s.build().motion_blur, Some(MotionBlur { shutter: 0.5, samples: 8 }));
            let mut off = Scene::new();
            off.set_motion_blur(0.5, 1);
            assert_eq!(off.build().motion_blur, None, "one sample is no blur");
            let mut wild = Scene::new();
            wild.set_motion_blur(3.0, 1000);
            assert_eq!(wild.build().motion_blur, Some(MotionBlur { shutter: 1.0, samples: 64 }));
        }

        proptest! {
            #[test]
            fn samples_are_centred_ordered_and_inside_the_shutter(
                t in 0.0..100.0f64,
                fps in 1.0..240.0f64,
                shutter in 0.0..1.0f64,
                samples in 1u32..64,
            ) {
                let times = MotionBlur { shutter, samples }.times(t, fps);
                prop_assert_eq!(times.len(), samples as usize);
                let mean = times.iter().sum::<f64>() / times.len() as f64;
                prop_assert!((mean - t).abs() < 1e-9);
                prop_assert!(times.windows(2).all(|w| w[0] <= w[1]));
                let half = shutter / fps / 2.0;
                prop_assert!(times.iter().all(|&x| (x - t).abs() <= half + 1e-12));
            }
        }
    }
}
