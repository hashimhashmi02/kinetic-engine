//! The kites and their strings.
//!
//! Kites move in a way keyframes describe badly: they bob, drift and tumble all the time.
//! So their paths are written as plain functions of time, and the strings run from a
//! moving hand to a moving kite. Both are sampled at a fixed rate once the rest of the
//! film is built, and the samples become ordinary linear tracks. The film stays a timeline
//! of data, and every frame is still a pure function of time.

use kin_rig::{kite, Colors, KiteColors};
use kinetic_core::{
    spring, Action, DVec2, Ease, Group, Handle, LinearRgba, Rect, Scene, Spring, Timeline,
};

use crate::{T_CUT, T_END, T_LAUNCH, T_RIVAL, T_THROW};

/// Samples per second for kites and strings. Every other frame at 60 fps lands on a
/// sample; in between, a straight line is well under a pixel from the true path.
pub const RATE: f64 = 30.0;
/// Samples per second through the throw, when Kin's arm swings the kite fast enough that
/// a straight line between 30 Hz samples would leave it behind the hand.
const THROW_RATE: f64 = 120.0;

/// When the kites are sampled: at `RATE`, and at `THROW_RATE` from the throw until the
/// kite is well clear of the hand. Each time is an integer count over a rate, never a sum.
fn sample_times() -> Vec<f64> {
    let (from, to) = (T_THROW, T_LAUNCH + 0.5);
    let steady = (0..=(T_END * RATE).ceil() as u32).map(|k| f64::from(k) / RATE);
    let fast =
        (0..=((to - from) * THROW_RATE).ceil() as u32).map(|j| from + f64::from(j) / THROW_RATE);
    let mut times: Vec<f64> = steady.filter(|&t| t < from || t > to).chain(fast).collect();
    times.sort_by(f64::total_cmp);
    times
}

/// Where Kin's kite settles in the sky.
const SKY: DVec2 = DVec2::new(330.0, 300.0);
/// The roof the rival kite is flown from, off the right of the frame.
const RIVAL_ROOF: DVec2 = DVec2::new(900.0, -150.0);
/// The kite's size as it leaves Kin's hand, where it is still close to the camera.
const LAUNCH_SCALE: f64 = 1.6;
/// The kite's tilt while Kin holds it.
const HELD_ROTATION: f64 = -0.1;
/// Pieces in a string between Kin's hand, or the rival's roof, and a kite in the fight.
const NEAR_PIECES: usize = 6;
/// Pieces in a distant kite's string, which is short on screen and hardly sags.
const FAR_PIECES: usize = 2;

/// A kite in the scene: a group placed in scene units, y up, holding the kite drawn y
/// down as in the design.
#[derive(Debug, Clone, Copy)]
pub struct Flyer {
    pub group: Handle<Group>,
}

impl Flyer {
    /// Cuts a kite of the design sheet's flying size into `parent`, hidden.
    pub fn add(s: &mut Scene, parent: &Handle<Group>, colors: &KiteColors, tail: bool) -> Flyer {
        let group = s.add_to(parent, Group::new().opacity(0.0));
        let flip = s.add_to(&group, Group::new().scale_xy((1.0, -1.0)));
        kite(s, &flip, 42.0, 48.0, tail, colors, Colors::new().shadow);
        Flyer { group }
    }

    /// A small kite far away, cut flat without shadows, hidden.
    pub fn distant(
        s: &mut Scene,
        parent: &Handle<Group>,
        sail: LinearRgba,
        fold: LinearRgba,
    ) -> Flyer {
        let group = s.add_to(parent, Group::new().opacity(0.0));
        let flip = s.add_to(&group, Group::new().scale_xy((1.0, -1.0)));
        let paint = |s: &mut Scene, d: &str, c: LinearRgba| {
            s.add_to(&flip, kinetic_core::PathShape::new(kin_rig::paper::path(d)).fill(c));
        };
        paint(s, "M0,-48 L42,-5.76 L0,48 L-42,-5.76 Z", sail);
        paint(s, "M0,-48 L42,-5.76 L0,48 Z", fold);
        Flyer { group }
    }

    fn place(&self, at: DVec2, rotation: f64, scale: f64) -> Action {
        Action::all([
            self.group.move_to(at),
            self.group.rotate_to(rotation),
            self.group.scale_to(scale),
        ])
    }
}

/// Where a kite's string is tied: a little below its centre, as in the design sheet.
fn bridle(at: DVec2, rotation: f64, scale: f64) -> DVec2 {
    at + DVec2::from_angle(rotation).rotate(DVec2::new(-4.0, -30.0) * scale)
}

/// A string: straight lengths that sag together like a curve. Each is a thin rectangle
/// one unit long, stretched and turned into place, so its thickness never changes as it
/// stretches.
#[derive(Debug, Clone)]
pub struct Thread {
    pieces: Vec<Handle<Group>>,
}

impl Thread {
    /// Adds a hidden string of `pieces` lengths into `parent`.
    pub fn add(
        s: &mut Scene,
        parent: &Handle<Group>,
        color: LinearRgba,
        width: f64,
        pieces: usize,
    ) -> Thread {
        let pieces = (0..pieces.max(1))
            .map(|_| {
                let piece = s.add_to(parent, Group::new().opacity(0.0));
                s.add_to(&piece, Rect::new(1.0, width).fill(color).at((0.5, 0.0)));
                piece
            })
            .collect();
        Thread { pieces }
    }

    /// Shows or hides the string.
    pub fn fade_to(&self, opacity: f64) -> Action {
        Action::all(self.pieces.iter().map(|p| p.fade_to(opacity)))
    }

    /// Strings the thread from `a` to `b`, sagging by `sag` in the middle. `angles` holds
    /// each piece's last angle, so an angle never jumps by a full turn between samples.
    fn between(&self, a: DVec2, b: DVec2, sag: f64, angles: &mut [f64]) -> Action {
        let point = |u: f64| a.lerp(b, u) - DVec2::new(0.0, sag * 4.0 * u * (1.0 - u));
        let n = self.pieces.len() as f64;
        let mut actions = Vec::new();
        for (i, piece) in self.pieces.iter().enumerate() {
            let (p, q) = (point(i as f64 / n), point((i + 1) as f64 / n));
            let d = q - p;
            angles[i] = unwrap(angles[i], d.y.atan2(d.x));
            actions.push(piece.move_to(p));
            actions.push(piece.rotate_to(angles[i]));
            actions.push(piece.scale_xy_to((d.length().max(1e-3), 1.0)));
        }
        Action::all(actions)
    }
}

/// `angle` moved by whole turns to lie within half a turn of `previous`.
fn unwrap(previous: f64, angle: f64) -> f64 {
    let turn = std::f64::consts::TAU;
    angle + ((previous - angle) / turn).round() * turn
}

/// Hermite smoothstep from 0 at `a` to 1 at `b`.
fn smooth(a: f64, b: f64, t: f64) -> f64 {
    let x = ((t - a) / (b - a)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A smooth path through `(time, point)` waypoints: a cubic Hermite spline whose speed at
/// each waypoint comes from its neighbours, still at the first and last, held outside.
fn spline(points: &[(f64, DVec2)], t: f64) -> DVec2 {
    let n = points.len();
    let (first, last) = (points[0], points[n - 1]);
    if t <= first.0 {
        return first.1;
    }
    if t >= last.0 {
        return last.1;
    }
    let i = points.windows(2).position(|w| t < w[1].0).unwrap_or(n - 2);
    let velocity = |k: usize| {
        if k == 0 || k == n - 1 {
            DVec2::ZERO
        } else {
            (points[k + 1].1 - points[k - 1].1) / (points[k + 1].0 - points[k - 1].0)
        }
    };
    let ((t0, p0), (t1, p1)) = (points[i], points[i + 1]);
    let h = t1 - t0;
    let u = (t - t0) / h;
    let (u2, u3) = (u * u, u * u * u);
    (2.0 * u3 - 3.0 * u2 + 1.0) * p0
        + (u3 - 2.0 * u2 + u) * h * velocity(i)
        + (-2.0 * u3 + 3.0 * u2) * p1
        + (u3 - u2) * h * velocity(i + 1)
}

/// A slow, never-repeating sway: two sines per axis.
fn bob(t: f64, phase: f64, size: f64) -> DVec2 {
    DVec2::new(
        14.0 * (1.1 * t + phase).sin() + 6.0 * (2.3 * t + 0.7 + phase).sin(),
        10.0 * (1.7 * t + 0.3 + phase).sin() + 5.0 * (3.1 * t + 1.1 + phase).sin(),
    ) * size
}

/// The spring the kite climbs on after leaving Kin's hand: slow, with one overshoot.
fn climb() -> Spring {
    spring().stiffness(22.0).damping(5.5)
}

/// Kin's kite while it is still in their `hand`, from `T_THROW` to `T_LAUNCH`.
fn held(hand: DVec2) -> (DVec2, f64, f64) {
    (hand, HELD_ROTATION, LAUNCH_SCALE)
}

/// Kin's kite at time `t`, launched from `hand` at `T_LAUNCH`: (centre, rotation, scale).
pub fn red_kite(t: f64, hand: DVec2) -> (DVec2, f64, f64) {
    let since = (t - T_LAUNCH).max(0.0);
    let k = climb().progress(since);
    // The patch of sky the kite holds: steady, then dodging during the fight, then
    // drifting higher as night comes.
    let base = spline(
        &[
            (T_LAUNCH, SKY),
            (T_RIVAL + 1.5, SKY),
            (T_RIVAL + 2.6, SKY + DVec2::new(-60.0, -40.0)),
            (T_CUT - 0.4, SKY + DVec2::new(10.0, 10.0)),
            (T_CUT + 0.3, SKY + DVec2::new(-20.0, 50.0)),
            (T_CUT + 3.0, SKY + DVec2::new(10.0, 30.0)),
            (T_END - 4.0, SKY + DVec2::new(40.0, 70.0)),
        ],
        t,
    );
    let settle = smooth(T_LAUNCH + 0.5, T_LAUNCH + 2.5, t);
    let at = hand.lerp(base, k) + bob(t, 0.0, 1.0) * settle;
    let wobble = 0.5 * (-1.4 * since).exp() * (7.0 * since).sin();
    let rotation =
        HELD_ROTATION + (0.12 * (1.9 * t + 0.4).sin() + 0.05 * (4.3 * t).sin()) * settle + wobble;
    let scale = LAUNCH_SCALE + (1.0 - LAUNCH_SCALE) * k;
    (at, rotation, scale)
}

/// The rival kite's path until its string is cut.
fn rival_path(t: f64) -> DVec2 {
    spline(
        &[
            (T_RIVAL, DVec2::new(1020.0, 470.0)),
            (T_RIVAL + 1.6, DVec2::new(580.0, 410.0)),
            (T_RIVAL + 2.8, DVec2::new(430.0, 250.0)),
            (T_RIVAL + 3.6, DVec2::new(240.0, 390.0)),
            (T_CUT, DVec2::new(-40.0, 330.0)),
        ],
        t,
    )
}

/// The rival kite at time `t`: flown in from the right, then cut loose to tumble away.
pub fn rival_kite(t: f64) -> (DVec2, f64, f64) {
    if t <= T_CUT {
        let velocity = (rival_path(t + 0.01) - rival_path(t - 0.01)) / 0.02;
        let at = rival_path(t) + bob(t, 2.0, 0.6);
        return (at, 0.15 * (2.1 * t).sin() - 0.0006 * velocity.x, 1.0);
    }
    let (cut_at, cut_rotation, _) = rival_kite(T_CUT);
    let since = t - T_CUT;
    // Free of its string it drifts on, up and to the left, then falls, spinning faster.
    let drift = DVec2::new(-140.0, 90.0) * since + DVec2::new(0.0, -55.0) * since * since;
    let rotation = cut_rotation + 2.2 * since + 0.35 * since * since;
    (cut_at + drift, rotation, 1.0 - 0.4 * smooth(0.0, 3.5, since))
}

/// Where two segments cross, if they do.
fn crossing(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> Option<DVec2> {
    let (r, s) = (b - a, d - c);
    let denominator = r.perp_dot(s);
    if denominator.abs() < 1e-9 {
        return None;
    }
    let u = (c - a).perp_dot(s) / denominator;
    let v = (c - a).perp_dot(r) / denominator;
    ((0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v)).then(|| a + r * u)
}

/// A kite far away, flown from a roof on the skyline.
#[derive(Debug, Clone)]
struct Distant {
    flyer: Flyer,
    thread: Thread,
    roof: DVec2,
    at: DVec2,
    scale: f64,
    phase: f64,
}

/// Every kite in the film and its string.
#[derive(Debug, Clone)]
pub struct Sky {
    pub red: Flyer,
    pub red_thread: Thread,
    pub rival: Flyer,
    pub rival_thread: Thread,
    distant: Vec<Distant>,
}

impl Sky {
    /// Adds the distant kites into `far` (behind the houses), and the rival kite and
    /// Kin's kite into `near` and `front`: the rival flies in front of the set and Kin's
    /// kite in front of Kin.
    pub fn add(
        s: &mut Scene,
        far: &Handle<Group>,
        near: &Handle<Group>,
        front: &Handle<Group>,
    ) -> Sky {
        let c = Colors::new();
        let thread = c.thread;
        // Each flies from a roof hidden behind the houses to a patch of sky that stays in
        // frame through every camera move.
        let distant = [
            (
                DVec2::new(-640.0, -100.0),
                DVec2::new(-540.0, 210.0),
                0.36,
                0.0,
                c.bone,
                c.bone_shade,
            ),
            (
                DVec2::new(-380.0, -95.0),
                DVec2::new(-330.0, 320.0),
                0.26,
                1.3,
                c.scarf_grey,
                c.kurta_shade,
            ),
            (DVec2::new(470.0, -110.0), DVec2::new(560.0, 200.0), 0.3, 2.1, c.kurta, c.kurta_shade),
            (
                DVec2::new(900.0, -100.0),
                DVec2::new(760.0, 270.0),
                0.34,
                3.4,
                c.bone_shade,
                c.indigo,
            ),
        ]
        .into_iter()
        .map(|(roof, at, scale, phase, sail, fold)| {
            let thread = Thread::add(s, far, thread, 1.0, FAR_PIECES);
            let flyer = Flyer::distant(s, far, sail, fold);
            Distant { flyer, thread, roof, at, scale, phase }
        })
        .collect();
        let rival_colors =
            KiteColors { sail: c.kurta, fold: c.kurta_shade, spar: c.bone, tail: c.bone_shade };
        let rival_thread = Thread::add(s, near, thread, 1.4, NEAR_PIECES);
        let rival = Flyer::add(s, near, &rival_colors, true);
        let red_thread = Thread::add(s, front, thread, 1.6, NEAR_PIECES);
        let red = Flyer::add(s, front, &KiteColors::red(&c), true);
        Sky { red, red_thread, rival, rival_thread, distant }
    }

    /// The distant kites and their strings coming into view.
    pub fn show_distant(&self) -> Action {
        Action::all(
            self.distant.iter().flat_map(|d| [d.flyer.group.fade_to(1.0), d.thread.fade_to(0.55)]),
        )
    }

    /// Samples every kite and string from the film so far, given as `probe`, and adds the
    /// samples as tracks from the start of the timeline to `T_END`. `hand` is the node of
    /// Kin's hand that holds the kite as it is thrown, and then the string.
    pub fn bake(&self, s: &mut Scene, probe: &Timeline, hand: usize) {
        let hand_at = |t: f64| probe.evaluate(t).nodes[hand].world.translation;
        let launch = hand_at(T_LAUNCH);
        // The rival's string is cut where it crosses Kin's.
        let (red_at, red_rot, red_scale) = red_kite(T_CUT, launch);
        let (rival_at, rival_rot, rival_scale) = rival_kite(T_CUT);
        let rival_tie = bridle(rival_at, rival_rot, rival_scale);
        let cut =
            crossing(hand_at(T_CUT), bridle(red_at, red_rot, red_scale), RIVAL_ROOF, rival_tie)
                .unwrap_or_else(|| RIVAL_ROOF.lerp(rival_tie, 0.6));

        let mut angles = vec![vec![0.0; NEAR_PIECES.max(FAR_PIECES)]; 2 + self.distant.len()];
        let mut previous = 0.0;
        for (k, t) in sample_times().into_iter().enumerate() {
            let mut actions = Vec::new();

            let hand = hand_at(t);
            let (at, rotation, scale) = if t < T_LAUNCH { held(hand) } else { red_kite(t, launch) };
            actions.push(self.red.place(at, rotation, scale));
            let tie = bridle(at, rotation, scale);
            let sag = 0.05 * hand.distance(tie);
            actions.push(self.red_thread.between(hand, tie, sag, &mut angles[0]));

            let (at, rotation, scale) = rival_kite(t);
            actions.push(self.rival.place(at, rotation, scale));
            let end = if t <= T_CUT {
                bridle(at, rotation, scale)
            } else {
                // The cut string falls back toward its roof.
                let since = t - T_CUT;
                cut + DVec2::new(30.0 * since, -260.0 * since * since)
            };
            let sag = 0.06 * RIVAL_ROOF.distance(end);
            actions.push(self.rival_thread.between(RIVAL_ROOF, end, sag, &mut angles[1]));

            for (i, d) in self.distant.iter().enumerate() {
                let at = d.at + bob(t, d.phase, d.scale * 1.4);
                let rotation = 0.1 * (1.5 * t + d.phase).sin();
                actions.push(d.flyer.place(at, rotation, d.scale));
                let tie = bridle(at, rotation, d.scale);
                actions.push(d.thread.between(
                    d.roof,
                    tie,
                    0.04 * d.roof.distance(tie),
                    &mut angles[2 + i],
                ));
            }

            let action = Action::all(actions);
            if k == 0 {
                s.set(action);
            } else {
                // Each sample is placed at its exact time from the start, never accumulated.
                let start = previous;
                s.branch(|s| {
                    s.wait(start);
                    s.play(action, (t - start, Ease::Linear));
                });
            }
            previous = t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spline_passes_through_its_waypoints_smoothly() {
        let points =
            [(0.0, DVec2::ZERO), (1.0, DVec2::new(10.0, 0.0)), (3.0, DVec2::new(10.0, 10.0))];
        for (t, p) in points {
            assert!(spline(&points, t).distance(p) < 1e-12);
        }
        // No kink at the middle waypoint: the speed just before equals the speed just after.
        let v = |t: f64| (spline(&points, t + 1e-6) - spline(&points, t - 1e-6)) / 2e-6;
        assert!(v(1.0 - 1e-4).distance(v(1.0 + 1e-4)) < 1e-2);
        assert_eq!(spline(&points, 9.0), DVec2::new(10.0, 10.0));
    }

    #[test]
    fn the_kite_leaves_from_the_hand_and_climbs_to_the_sky() {
        let hand = DVec2::new(-100.0, 40.0);
        let (start, _, scale) = red_kite(T_LAUNCH, hand);
        assert_eq!(start, hand);
        assert_eq!(scale, LAUNCH_SCALE);
        let (high, _, scale) = red_kite(T_LAUNCH + climb().settle_time(), hand);
        assert!(high.distance(SKY) < 40.0, "{high}");
        assert!((scale - 1.0).abs() < 0.05);
    }

    #[test]
    fn samples_run_from_the_start_to_the_end_and_catch_the_throw() {
        let times = sample_times();
        assert_eq!(times[0], 0.0);
        assert!(*times.last().unwrap_or(&0.0) >= T_END);
        assert!(times.windows(2).all(|w| w[0] < w[1]));
        assert!(times.contains(&T_THROW));
        let in_throw = times.iter().filter(|&&t| (T_THROW..=T_LAUNCH).contains(&t)).count();
        assert!(in_throw as f64 >= (T_LAUNCH - T_THROW) * THROW_RATE);
    }

    #[test]
    fn the_kite_flies_on_from_where_it_was_held() {
        let hand = DVec2::new(-100.0, 40.0);
        assert_eq!(red_kite(T_LAUNCH, hand), held(hand));
    }

    #[test]
    fn the_rival_kite_moves_continuously_through_the_cut() {
        let before = rival_kite(T_CUT - 1e-6).0;
        let after = rival_kite(T_CUT + 1e-6).0;
        assert!(before.distance(after) < 1e-3);
        // And is gone from view a few seconds later.
        assert!(rival_kite(T_CUT + 4.0).2 < 0.7);
    }

    #[test]
    fn crossing_finds_where_two_strings_meet() {
        let x = crossing(
            DVec2::ZERO,
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 10.0),
            DVec2::new(10.0, 0.0),
        );
        assert_eq!(x, Some(DVec2::new(5.0, 5.0)));
        assert_eq!(crossing(DVec2::ZERO, DVec2::X, DVec2::Y, DVec2::new(1.0, 1.0)), None);
    }

    #[test]
    fn angles_never_jump_a_whole_turn() {
        assert!((unwrap(3.1, -3.1) - (std::f64::consts::TAU - 3.1)).abs() < 1e-12);
        assert_eq!(unwrap(0.2, 0.3), 0.3);
    }
}
