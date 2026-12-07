//! Poses and expressions as plain data.
//!
//! Angles are degrees. A limb's angle is measured from straight down and grows toward
//! Kin's front (screen right when Kin faces right); the head and the upper body turn like
//! SVG's `rotate`, clockwise on screen. Lengths are Kin's units, about 330 from feet to
//! the top of the hair.

use kinetic_core::DVec2;

/// The head: a tilt in degrees, and how far it has turned toward Kin's front, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Head {
    /// Tilt in degrees, clockwise on screen.
    pub rot: f64,
    /// How far the head has turned toward Kin's front, 0 to 1.
    pub turn: f64,
}

/// An arm: shoulder angle, and elbow angle relative to the upper arm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Arm {
    /// Shoulder angle in degrees, from straight down.
    pub sh: f64,
    /// Elbow angle in degrees, relative to the upper arm.
    pub el: f64,
}

/// A leg: hip angle, knee angle relative to the thigh, and how far the foot follows the
/// shin, 0 (flat on the ground) to 1 (pointing along it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    /// Hip angle in degrees, from straight down.
    pub hip: f64,
    /// Knee angle in degrees, relative to the thigh.
    pub knee: f64,
    /// How far the foot follows the shin, 0 (flat) to 1 (pointing along it).
    pub foot: f64,
}

impl Leg {
    /// A straight leg at `hip` degrees with the foot flat.
    pub const fn at(hip: f64) -> Leg {
        Leg { hip, knee: 0.0, foot: 0.0 }
    }
}

/// One of Kin's eyes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Eye {
    /// A dot with a highlight.
    Dot,
    /// A bigger dot.
    Wide,
    /// A smiling arc.
    Happy,
    /// Shut tight.
    Closed,
}

/// Kin's mouth.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mouth {
    /// A closed smile.
    Smile,
    /// A wide open grin.
    Open,
    /// A round O of surprise.
    O,
    /// A lopsided smile.
    Smirk,
    /// A straight line.
    Flat,
    /// A turned-down pout.
    Pout,
    /// A small closed mouth.
    Small,
}

impl Mouth {
    /// Every mouth, in the order the rig cuts them.
    pub const ALL: [Mouth; 7] =
        [Mouth::Smile, Mouth::Open, Mouth::O, Mouth::Smirk, Mouth::Flat, Mouth::Pout, Mouth::Small];
}

/// What the face does: each eye, each brow as (raise, tilt in degrees), the mouth,
/// blush and sweat from 0 to 1, and where the eyes look if not where the head points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    /// The left eye.
    pub eye_l: Eye,
    /// The right eye.
    pub eye_r: Eye,
    /// The left brow: how far it rises (up is negative), and its tilt in degrees.
    pub brow_l: [f64; 2],
    /// The right brow: how far it rises (up is negative), and its tilt in degrees.
    pub brow_r: [f64; 2],
    /// The mouth.
    pub mouth: Mouth,
    /// Blush on the cheeks, 0 to 1.
    pub blush: f64,
    /// A bead of sweat, 0 to 1.
    pub sweat: f64,
    /// Where the eyes look, as an offset; `None` looks where the head points.
    pub look: Option<DVec2>,
}

/// Kin's named expressions, from the design sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expr {
    /// A closed smile with a blush.
    Grin,
    /// An open grin, brows up.
    Open,
    /// Eyes shut in happy arcs, mouth open.
    Joy,
    /// One brow up, one eye narrowed, a lopsided smile.
    Smirk,
    /// Wide eyes and an O.
    Wow,
    /// Brows down and in, mouth flat: determined.
    Set,
    /// Eyes shut, a bead of sweat, a small mouth.
    Oops,
    /// Brows sloped, eyes down, a pout.
    Sulk,
    /// One eye wide and one brow raised.
    Curious,
}

impl Expr {
    /// Every expression.
    pub const ALL: [Expr; 9] = [
        Expr::Grin,
        Expr::Open,
        Expr::Joy,
        Expr::Smirk,
        Expr::Wow,
        Expr::Set,
        Expr::Oops,
        Expr::Sulk,
        Expr::Curious,
    ];

    /// What the face does for this expression.
    pub fn face(self) -> Face {
        let face = |eye_l, eye_r, brow_l, brow_r, mouth, blush| Face {
            eye_l,
            eye_r,
            brow_l,
            brow_r,
            mouth,
            blush,
            sweat: 0.0,
            look: None,
        };
        use Eye::*;
        match self {
            Expr::Grin => face(Dot, Dot, [0.0, -5.0], [0.0, 5.0], Mouth::Smile, 1.0),
            Expr::Open => face(Dot, Dot, [-3.0, -9.0], [-3.0, 9.0], Mouth::Open, 1.0),
            Expr::Joy => face(Happy, Happy, [-4.0, -8.0], [-4.0, 8.0], Mouth::Open, 1.0),
            Expr::Smirk => face(Dot, Happy, [-6.0, -13.0], [1.0, 4.0], Mouth::Smirk, 0.0),
            Expr::Wow => face(Wide, Wide, [-8.0, -4.0], [-8.0, 4.0], Mouth::O, 0.0),
            Expr::Set => face(Dot, Dot, [4.0, 17.0], [4.0, -17.0], Mouth::Flat, 0.0),
            Expr::Oops => Face {
                sweat: 1.0,
                ..face(Closed, Closed, [-2.0, -15.0], [-2.0, 15.0], Mouth::Small, 1.0)
            },
            Expr::Sulk => Face {
                look: Some(DVec2::new(0.0, 3.0)),
                ..face(Dot, Dot, [1.0, -18.0], [1.0, 18.0], Mouth::Pout, 0.0)
            },
            Expr::Curious => face(Wide, Dot, [-7.0, -6.0], [-1.0, 9.0], Mouth::Small, 0.0),
        }
    }
}

/// Everything that places Kin's body and face at one moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// Height off the ground, for hops.
    pub lift: f64,
    /// How far the hips sink, for crouches.
    pub drop: f64,
    /// Upper body lean in degrees, forward positive.
    pub lean: f64,
    /// Upper body height factor; width changes to keep the area, below 1 squashes.
    pub squash: f64,
    /// Wind in the scarf, -1 to 1, toward Kin's front positive.
    pub scarf: f64,
    /// Eyelids, 0 open to 1 shut.
    pub blink: f64,
    /// The head.
    pub head: Head,
    /// The left arm.
    pub arm_l: Arm,
    /// The right arm.
    pub arm_r: Arm,
    /// The left leg.
    pub leg_l: Leg,
    /// The right leg.
    pub leg_r: Leg,
    /// Whether the kite is on Kin's back.
    pub kite_on_back: bool,
    /// The kite's tilt on the back, in degrees.
    pub kite_rot: f64,
    /// Legs drawn over the kurta, for crouches with the knees out.
    pub legs_front: bool,
    /// The face.
    pub expr: Expr,
}

impl Pose {
    /// Standing at rest, kite on the back.
    pub const BASE: Pose = Pose {
        lift: 0.0,
        drop: 0.0,
        lean: 0.0,
        squash: 1.0,
        scarf: 0.0,
        blink: 0.0,
        head: Head { rot: 0.0, turn: 0.0 },
        arm_l: Arm { sh: -12.0, el: -5.0 },
        arm_r: Arm { sh: 12.0, el: 5.0 },
        leg_l: Leg::at(-6.0),
        leg_r: Leg::at(6.0),
        kite_on_back: true,
        kite_rot: 10.0,
        legs_front: false,
        expr: Expr::Grin,
    };

    /// Hand on hip, chin up.
    pub const HERO: Pose = Pose {
        head: Head { rot: -3.0, turn: 0.15 },
        arm_l: Arm { sh: -34.0, el: 98.0 },
        arm_r: Arm { sh: 16.0, el: 4.0 },
        leg_l: Leg::at(-8.0),
        leg_r: Leg::at(8.0),
        scarf: 0.3,
        ..Pose::BASE
    };

    /// Pointing ahead with the right arm.
    pub const POINT: Pose = Pose {
        lean: 5.0,
        head: Head { rot: 4.0, turn: 0.5 },
        arm_l: Arm { sh: -34.0, el: 98.0 },
        arm_r: Arm { sh: 98.0, el: 6.0 },
        leg_l: Leg::at(-10.0),
        leg_r: Leg::at(13.0),
        expr: Expr::Open,
        scarf: -0.3,
        ..Pose::BASE
    };

    /// Mid-stride, both feet off the ground.
    pub const RUN: Pose = Pose {
        lean: 16.0,
        lift: 16.0,
        head: Head { rot: -4.0, turn: 0.8 },
        arm_l: Arm { sh: 52.0, el: 72.0 },
        arm_r: Arm { sh: -56.0, el: 76.0 },
        leg_l: Leg { hip: -38.0, knee: -70.0, foot: 1.0 },
        leg_r: Leg { hip: 58.0, knee: -78.0, foot: 1.0 },
        expr: Expr::Open,
        scarf: -1.0,
        ..Pose::BASE
    };

    /// Holding a kite string up high, delighted.
    pub const FLY: Pose = Pose {
        lift: 4.0,
        lean: -4.0,
        head: Head { rot: -9.0, turn: 0.35 },
        arm_l: Arm { sh: -104.0, el: -62.0 },
        arm_r: Arm { sh: 162.0, el: 6.0 },
        leg_l: Leg::at(-13.0),
        leg_r: Leg::at(9.0),
        expr: Expr::Joy,
        kite_on_back: false,
        scarf: 0.4,
        ..Pose::BASE
    };

    /// Crouched with knees out, peering at something on the ground.
    pub const SQUAT: Pose = Pose {
        drop: 50.0,
        head: Head { rot: 7.0, turn: 0.3 },
        arm_l: Arm { sh: -30.0, el: 40.0 },
        arm_r: Arm { sh: 30.0, el: -40.0 },
        leg_l: Leg { hip: -72.0, knee: 142.0, foot: 0.0 },
        leg_r: Leg { hip: 72.0, knee: -142.0, foot: 0.0 },
        legs_front: true,
        expr: Expr::Curious,
        ..Pose::BASE
    };

    /// The poses from the design sheet, with their names.
    pub const SHEET: [(&'static str, Pose); 5] = [
        ("hero", Pose::HERO),
        ("point", Pose::POINT),
        ("run", Pose::RUN),
        ("fly", Pose::FLY),
        ("squat", Pose::SQUAT),
    ];

    /// The same pose with another expression.
    pub const fn with_expr(self, expr: Expr) -> Pose {
        Pose { expr, ..self }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_expression_has_a_distinct_face() {
        for (i, a) in Expr::ALL.iter().enumerate() {
            for b in &Expr::ALL[i + 1..] {
                assert_ne!(a.face(), b.face(), "{a:?} and {b:?} look the same");
            }
        }
    }

    #[test]
    fn sheet_poses_differ_from_rest() {
        for (name, pose) in Pose::SHEET {
            assert_ne!(pose, Pose::BASE, "{name}");
        }
    }

    #[test]
    fn only_the_fly_pose_takes_the_kite_off_the_back() {
        let off: Vec<_> =
            Pose::SHEET.iter().filter(|(_, p)| !p.kite_on_back).map(|(n, _)| *n).collect();
        assert_eq!(off, ["fly"]);
    }
}
