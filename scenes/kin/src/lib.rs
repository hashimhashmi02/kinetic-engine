//! Kin's design sheet, in motion: the puppet steps through each pose and face from
//! `design/kin/sheet.html`, blinking now and then, on a dusk-coloured card.

use kin_rig::{Expr, Kin, Pose, Tone};
use kinetic_core::{spring, Ease, Rect, Scene, Timeline};

/// Writes the scene into `s`.
pub fn scene(s: &mut Scene) {
    let tone = Tone::dusk();
    s.set_background(tone.far);
    s.add(Rect::new(1280.0, 200.0).fill(tone.ground).at((0.0, -360.0)));

    let kin = Kin::add(s, (0.0, -260.0), 1.3);
    let settle = spring().stiffness(170.0).damping(16.0);

    s.wait(0.6);
    for (_, pose) in Pose::SHEET {
        s.play(kin.pose(&pose), settle);
        blink(s, &kin, &pose);
        s.wait(0.5);
    }
    // Every face, on the rest pose.
    for expr in Expr::ALL {
        s.play(kin.pose(&Pose::BASE.with_expr(expr)), (0.25, Ease::OutCubic));
        s.wait(0.45);
    }
    s.play(kin.pose(&Pose::BASE), settle);
    s.wait(0.4);
}

/// A quick blink part way through a hold.
fn blink(s: &mut Scene, kin: &Kin, pose: &Pose) {
    s.branch(|s| {
        s.wait(0.25);
        s.play(kin.blink(pose, 1.0), (0.06, Ease::InCubic));
        s.play(kin.blink(pose, pose.blink), (0.1, Ease::OutCubic));
    });
}

kinetic_core::kinetic_scene!(scene);

/// The compiled scene.
pub fn build() -> Timeline {
    let mut s = Scene::new();
    scene(&mut s);
    s.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_same_timeline_every_time() {
        assert_eq!(build(), build());
    }

    #[test]
    fn shows_every_pose_and_face_in_under_half_a_minute() {
        let tl = build();
        assert!(tl.duration > 8.0 && tl.duration < 30.0, "{}", tl.duration);
    }
}
