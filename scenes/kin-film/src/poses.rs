//! The poses Kin acts the film in, beyond the design sheet's.
//!
//! Each is built on a sheet pose, so Kin stays on model. Angles follow `kin_rig::Pose`:
//! degrees, limbs from straight down toward Kin's front.

use kin_rig::{Arm, Expr, Head, Leg, Pose};

/// A run, contact on the left foot: the sheet's run pose.
pub const RUN_A: Pose = Pose::RUN;

/// The run's other contact, on the right foot: the left and right sides swapped.
pub const RUN_B: Pose = Pose {
    arm_l: Pose::RUN.arm_r,
    arm_r: Pose::RUN.arm_l,
    leg_l: Pose::RUN.leg_r,
    leg_r: Pose::RUN.leg_l,
    ..Pose::RUN
};

/// Between contacts, low, the left leg swinging through.
pub const PASS_A: Pose = Pose {
    lift: 2.0,
    lean: 14.0,
    arm_l: Arm { sh: 8.0, el: 64.0 },
    arm_r: Arm { sh: -10.0, el: 64.0 },
    leg_l: Leg { hip: 14.0, knee: -66.0, foot: 0.6 },
    leg_r: Leg { hip: -4.0, knee: -10.0, foot: 0.0 },
    ..Pose::RUN
};

/// Between contacts, the right leg swinging through.
pub const PASS_B: Pose = Pose {
    arm_l: PASS_A.arm_r,
    arm_r: PASS_A.arm_l,
    leg_l: PASS_A.leg_r,
    leg_r: PASS_A.leg_l,
    ..PASS_A
};

/// Skidding to a stop: leaning back, front leg braced, arms thrown forward.
pub const BRAKE: Pose = Pose {
    lean: -12.0,
    drop: 14.0,
    head: Head { rot: 6.0, turn: 0.8 },
    arm_l: Arm { sh: 70.0, el: 20.0 },
    arm_r: Arm { sh: 110.0, el: 10.0 },
    leg_l: Leg { hip: -22.0, knee: -30.0, foot: 0.3 },
    leg_r: Leg { hip: 34.0, knee: 0.0, foot: 0.0 },
    scarf: 1.0,
    expr: Expr::Wow,
    ..Pose::BASE
};

/// Standing, catching their breath.
pub const ARRIVED: Pose = Pose { expr: Expr::Open, ..Pose::BASE };

/// Looking up at the sky.
pub const LOOK_UP: Pose =
    Pose { head: Head { rot: -14.0, turn: 0.35 }, lean: -3.0, expr: Expr::Curious, ..Pose::BASE };

/// Pointing up at the kites over the city.
pub const POINT_UP: Pose = Pose {
    arm_r: Arm { sh: 138.0, el: 4.0 },
    head: Head { rot: -10.0, turn: 0.6 },
    expr: Expr::Open,
    ..Pose::POINT
};

/// Ready to jump: crouched low, arms swung back.
pub const READY: Pose = Pose {
    drop: 34.0,
    lean: 18.0,
    squash: 0.92,
    head: Head { rot: 4.0, turn: 0.6 },
    arm_l: Arm { sh: -52.0, el: 20.0 },
    arm_r: Arm { sh: -40.0, el: 30.0 },
    leg_l: Leg { hip: 52.0, knee: -112.0, foot: 0.0 },
    leg_r: Leg { hip: 60.0, knee: -116.0, foot: 0.0 },
    expr: Expr::Set,
    ..Pose::BASE
};

/// The top of the jump, throwing the kite up into the wind.
pub const JUMP: Pose = Pose {
    lift: 80.0,
    lean: -6.0,
    squash: 1.08,
    head: Head { rot: -10.0, turn: 0.4 },
    arm_l: Arm { sh: -130.0, el: -20.0 },
    arm_r: Arm { sh: 172.0, el: 0.0 },
    leg_l: Leg { hip: -20.0, knee: -50.0, foot: 0.8 },
    leg_r: Leg { hip: 30.0, knee: -70.0, foot: 0.8 },
    scarf: -0.8,
    expr: Expr::Joy,
    ..Pose::BASE
};

/// Landing: knees soft, the string held up.
pub const LAND: Pose = Pose {
    drop: 20.0,
    squash: 0.92,
    lift: 0.0,
    leg_l: Leg { hip: 10.0, knee: -40.0, foot: 0.0 },
    leg_r: Leg { hip: 30.0, knee: -50.0, foot: 0.0 },
    ..Pose::FLY
};

/// Flying the kite, string hand a little lower.
pub const FLY_A: Pose = Pose { arm_r: Arm { sh: 154.0, el: 10.0 }, lean: -2.0, ..Pose::FLY };

/// Flying the kite, string hand a little higher.
pub const FLY_B: Pose = Pose { arm_r: Arm { sh: 166.0, el: 2.0 }, lean: -6.0, ..Pose::FLY };

/// Watching the rival kite: feet planted, both hands on the string.
pub const WARY: Pose = Pose {
    lean: -8.0,
    lift: 0.0,
    head: Head { rot: -6.0, turn: 0.6 },
    arm_l: Arm { sh: 60.0, el: 70.0 },
    arm_r: Arm { sh: 148.0, el: 20.0 },
    leg_l: Leg::at(-16.0),
    leg_r: Leg::at(14.0),
    expr: Expr::Set,
    ..Pose::FLY
};

/// A pull on the string.
pub const PULL: Pose = Pose {
    lean: -14.0,
    drop: 8.0,
    arm_r: Arm { sh: 126.0, el: 42.0 },
    arm_l: Arm { sh: 40.0, el: 80.0 },
    ..WARY
};

/// The last pull, flung high: this is what cuts the rival's string.
pub const FLING: Pose = Pose {
    lean: -4.0,
    drop: 0.0,
    arm_r: Arm { sh: 176.0, el: 0.0 },
    arm_l: Arm { sh: -40.0, el: 20.0 },
    expr: Expr::Wow,
    ..WARY
};

/// A hop for joy, the free fist up.
pub const HOP: Pose = Pose {
    lift: 46.0,
    lean: -4.0,
    arm_l: Arm { sh: -160.0, el: -30.0 },
    arm_r: Arm { sh: 166.0, el: 4.0 },
    leg_l: Leg { hip: -16.0, knee: -60.0, foot: 0.8 },
    leg_r: Leg { hip: 20.0, knee: -70.0, foot: 0.8 },
    scarf: -0.6,
    expr: Expr::Joy,
    ..Pose::FLY
};

/// Back on the roof between hops.
pub const DIP: Pose = Pose { lift: 0.0, drop: 12.0, squash: 0.94, scarf: 0.6, ..HOP };

/// Still flying the kite, looking up as the stars come out.
pub const STARGAZE: Pose =
    Pose { head: Head { rot: -16.0, turn: 0.3 }, lean: -5.0, expr: Expr::Wow, ..FLY_A };

/// Waving to us with the free hand, turned to the front.
pub const WAVE_A: Pose = Pose {
    head: Head { rot: 4.0, turn: 0.0 },
    arm_l: Arm { sh: -150.0, el: -40.0 },
    expr: Expr::Grin,
    ..FLY_A
};

/// The wave's other side.
pub const WAVE_B: Pose = Pose { arm_l: Arm { sh: -146.0, el: 12.0 }, ..WAVE_A };

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_run_cycle_mirrors_itself() {
        assert_eq!(RUN_B.leg_l, RUN_A.leg_r);
        assert_eq!(PASS_B.arm_r, PASS_A.arm_l);
    }

    #[test]
    fn the_kite_leaves_the_back_once_it_flies() {
        for pose in [BRAKE, ARRIVED, LOOK_UP, POINT_UP, READY, JUMP] {
            assert!(pose.kite_on_back);
        }
        for pose in [LAND, FLY_A, FLY_B, WARY, PULL, FLING, HOP, DIP, STARGAZE, WAVE_A, WAVE_B] {
            assert!(!pose.kite_on_back);
        }
    }
}
