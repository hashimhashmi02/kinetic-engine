//! The puppet. Kin is a tree of groups, one per joint, each holding the paper sheets that
//! hang from it; a pose turns into one action that moves every joint at once.
//!
//! Inside the root group everything is in the design sheet's units and orientation: the
//! origin is on the ground between the feet and y grows downward. The root is scaled by
//! (size, -size), which turns that into the scene's y-up space.

use kinetic_core::{Action, Circle, DAffine2, DVec2, Group, Handle, RoundedRect, Scene};

use crate::palette::Colors;
use crate::paper::{dot, ellipse, fill, line, sheet, strip};
use crate::pose::{Eye, Mouth, Pose};
use crate::props::{kite, KiteColors};

/// Hip height at rest, from the ground.
const HIP: f64 = -74.0;
/// Shoulder height above the hips.
const SHOULDER: f64 = -76.0;
/// Base of the neck above the hips.
const NECK: f64 = -88.0;
/// The kurta's hem below the hips.
const HEM: f64 = 30.0;
const THIGH: f64 = 37.0;
const SHIN: f64 = 37.0;
const UPPER_ARM: f64 = 36.0;
const FOREARM: f64 = 34.0;
/// Radius of a dot eye; a wide eye is 6.2.
const EYE: f64 = 4.8;

const FACE: &str = "M-45,-52 C-45,-88 -26,-99 0,-99 C26,-99 45,-88 45,-52 C45,-22 27,-4 0,-4 C-27,-4 -45,-22 -45,-52 Z";
const HAIR_BACK: &str = "M-53,-46 C-58,-98 -28,-113 2,-111 C36,-111 58,-94 53,-46 C52,-36 47,-32 45,-40 L-45,-40 C-47,-32 -52,-36 -53,-46 Z";
const CHEEK: &str = "M24,-96 C40,-88 45,-70 45,-52 C45,-24 29,-6 4,-4 C24,-22 30,-56 24,-96 Z";
const FRINGE: &str = "M-47,-54 C-50,-93 -25,-105 0,-104 L11,-126 L17,-103 C37,-99 51,-85 47,-52 C42,-68 32,-77 19,-80 C21,-70 15,-63 8,-61 C9,-72 0,-80 -11,-80 C-25,-78 -40,-69 -47,-54 Z";
const KURTA: &str = "M-26,-82 Q0,-91 26,-82 L37,30 Q0,39 -37,30 Z";

/// Every joint that moves the same way: the shadow chain and the colour chain, and the
/// copy of a leg or arm drawn on the other side of the kurta.
#[derive(Debug, Clone, Default)]
struct Joint(Vec<Handle<Group>>);

impl Joint {
    fn add(&mut self, handle: Handle<Group>) {
        self.0.push(handle);
    }

    fn each(&self, f: impl Fn(&Handle<Group>) -> Action) -> Action {
        Action::all(self.0.iter().map(f))
    }
}

/// One eye's parts: a dot that looks and blinks, and the two arcs that replace it.
#[derive(Debug, Clone, Copy)]
struct EyeParts {
    x: f64,
    dot: Handle<Group>,
    happy: Handle<Group>,
    closed: Handle<Group>,
}

/// The face drawn on the head sheet, which slides across it as the head turns.
#[derive(Debug, Clone)]
struct FaceParts {
    features: Handle<Group>,
    blush: Handle<Group>,
    eyes: [EyeParts; 2],
    brows: [(f64, Handle<Group>); 2],
    nose: Handle<Group>,
    mouth: Handle<Group>,
    mouths: Vec<(Mouth, Handle<Group>)>,
    sweat: Handle<Group>,
}

/// Kin in a scene. Build with [`Kin::add`], then play the actions its methods return:
///
/// ```
/// use kin_rig::{Kin, Pose};
/// use kinetic_core::{Ease, Scene};
///
/// let mut s = Scene::new();
/// let kin = Kin::add(&mut s, (0.0, -200.0), 0.8);
/// s.play(kin.pose(&Pose::HERO), (0.5, Ease::OutBack));
/// ```
#[derive(Debug, Clone)]
pub struct Kin {
    size: f64,
    root: Handle<Group>,
    ground: Handle<Group>,
    body: Handle<Group>,
    pelvis: Handle<Group>,
    upper: Handle<Group>,
    legs_back: Handle<Group>,
    legs_front: Handle<Group>,
    hip: [Joint; 2],
    knee: [Joint; 2],
    foot: [Joint; 2],
    shoulder: [Joint; 2],
    elbow: [Joint; 2],
    arm_l_front: Handle<Group>,
    hand_r: Handle<Circle>,
    back_kite: Handle<Group>,
    placket: Handle<Group>,
    scarf: Handle<Group>,
    tails: [Handle<Group>; 2],
    head: Handle<Group>,
    ears: Handle<Group>,
    fringe: Handle<Group>,
    face: FaceParts,
}

impl Kin {
    /// Adds Kin standing at `at` in scene units, `size` times the design sheet's scale
    /// (about 330 units tall at 1), facing right, in [`Pose::BASE`].
    pub fn add(s: &mut Scene, at: impl Into<DVec2>, size: f64) -> Kin {
        let root = s.add(Group::new().at(at).scale_xy((size, -size)));
        Kin::build(s, root, size)
    }

    /// Like [`Kin::add`], inside `parent`.
    pub fn add_to<P>(s: &mut Scene, parent: &Handle<P>, at: impl Into<DVec2>, size: f64) -> Kin {
        let root = s.add_to(parent, Group::new().at(at).scale_xy((size, -size)));
        Kin::build(s, root, size)
    }

    fn build(s: &mut Scene, root: Handle<Group>, size: f64) -> Kin {
        let c = Colors::new();
        let ground = s.add_to(&root, Group::new().at((0.0, 5.0)));
        s.add_to(
            &ground,
            Circle::new(48.0).fill(kinetic_core::color::palette::BLACK).opacity(0.32),
        );
        let body = s.add_to(&root, Group::new());
        let pelvis = s.add_to(&body, Group::new());

        let (mut hip, mut knee, mut foot) = <([Joint; 2], [Joint; 2], [Joint; 2])>::default();
        let mut legs = |s: &mut Scene, parent: &Handle<Group>| {
            for (i, side) in [(0, -1.0), (1, 1.0)] {
                let (under, over) =
                    sheet(s, parent, c.shadow, |s, g, ink| leg(s, g, side, &c, ink));
                for chain in [under, over] {
                    hip[i].add(chain[0]);
                    knee[i].add(chain[1]);
                    foot[i].add(chain[2]);
                }
            }
        };
        let legs_back = s.add_to(&pelvis, Group::new());
        legs(s, &legs_back);

        let upper = s.add_to(&pelvis, Group::new());
        let back_kite = s.add_to(&upper, Group::new());
        kite(s, &back_kite, 74.0, 86.0, false, &KiteColors::red(&c), c.shadow);

        let (mut shoulder, mut elbow) = <([Joint; 2], [Joint; 2])>::default();
        let mut hands = Vec::new();
        let mut arm_chain = |s: &mut Scene, parent: &Handle<Group>, i: usize| {
            let side = if i == 0 { -1.0 } else { 1.0 };
            let (under, over) = sheet(s, parent, c.shadow, |s, g, ink| arm(s, g, side, &c, ink));
            for chain in [under, over] {
                shoulder[i].add(chain.0[0]);
                elbow[i].add(chain.0[1]);
            }
            hands.push(over.1);
        };
        // The far arm is cut twice: behind the kurta, and in front of it where it shows
        // until Kin turns toward their front.
        let arm_l_back = s.add_to(&upper, Group::new());
        arm_chain(s, &arm_l_back, 0);

        sheet(s, &upper, c.shadow, |s, g, ink| {
            s.add_to(
                g,
                RoundedRect::new(14.0, 24.0, 3.0).fill(ink.paint(c.skin_shade)).at((0.0, NECK)),
            );
        });
        let (_, placket) = sheet(s, &upper, c.shadow, |s, g, ink| {
            fill(s, g, KURTA, ink.paint(c.kurta));
            let placket = s.add_to(g, Group::new());
            if !ink.is_shadow() {
                strip(
                    s,
                    &placket,
                    &[[0.0, SHOULDER - 8.0], [0.0, SHOULDER + 34.0]],
                    5.0,
                    c.kurta_shade,
                );
                dot(s, &placket, [0.0, SHOULDER + 10.0], 1.7, c.bone);
                dot(s, &placket, [0.0, SHOULDER + 24.0], 1.7, c.bone);
                strip(s, g, &[[31.0, HEM + 2.0], [29.0, HEM - 20.0]], 2.0, c.kurta_shade);
            }
            placket
        });

        let legs_front = s.add_to(&upper, Group::new().opacity(0.0));
        legs(s, &legs_front);

        let scarf = s.add_to(&upper, Group::new().at((-12.0, NECK + 6.0)));
        let back_tail = s.add_to(&scarf, Group::new().at((7.0, 0.0)));
        sheet(s, &back_tail, c.shadow, |s, g, ink| {
            strip(s, g, &tail_points(46.0), 12.0, ink.paint(c.scarf_grey));
        });
        let front_tail = s.add_to(&scarf, Group::new().at((-4.0, 0.0)));
        sheet(s, &front_tail, c.shadow, |s, g, ink| {
            strip(s, g, &tail_points(62.0), 12.0, ink.paint(c.scarf));
            if !ink.is_shadow() {
                // Two grey bands near the end of the front tail.
                for [x, y] in [[-4.0, 43.4], [-2.93, 53.3]] {
                    strip(s, g, &[[x - 6.0, y], [x + 6.0, y]], 4.5, c.scarf_grey);
                }
            }
        });
        let n = NECK;
        let band = format!(
            "M-25,{} Q0,{} 25,{} Q29,{} 0,{} Q-29,{} -25,{} Z",
            n - 9.0,
            n + 7.0,
            n - 9.0,
            n + 5.0,
            n + 16.0,
            n + 5.0,
            n - 9.0
        );
        let knot = format!("M-17,{} Q0,{} 17,{}", n + 2.0, n + 13.0, n + 2.0);
        sheet(s, &upper, c.shadow, |s, g, ink| {
            fill(s, g, &band, ink.paint(c.scarf));
            if !ink.is_shadow() {
                line(s, g, &knot, 2.0, c.scarf_grey);
            }
        });

        let head = s.add_to(&upper, Group::new().at((0.0, NECK)));
        let (ears, face, fringe) = head_sheets(s, &head, &c);

        let arm_l_front = s.add_to(&upper, Group::new());
        arm_chain(s, &arm_l_front, 0);
        arm_chain(s, &upper, 1);
        let hand_r = hands[2];

        let kin = Kin {
            size,
            root,
            ground,
            body,
            pelvis,
            upper,
            legs_back,
            legs_front,
            hip,
            knee,
            foot,
            shoulder,
            elbow,
            arm_l_front,
            hand_r,
            back_kite,
            placket,
            scarf,
            tails: [back_tail, front_tail],
            head,
            ears,
            fringe,
            face,
        };
        s.set(kin.pose(&Pose::BASE));
        kin
    }

    /// The root group, for placing props that move with Kin. It is in Kin's own units,
    /// y down.
    pub fn root(&self) -> Handle<Group> {
        self.root
    }

    /// The right hand, for a prop held in it: add the prop to this node and it follows the
    /// arm. Its units are Kin's, y down, with the arm pointing along +y.
    pub fn right_hand(&self) -> Handle<Circle> {
        self.hand_r
    }

    /// The scale Kin was added at.
    pub fn size(&self) -> f64 {
        self.size
    }

    /// Moves Kin so their feet are at `at`, in the scene's units.
    pub fn move_to(&self, at: impl Into<DVec2>) -> Action {
        self.root.move_to(at)
    }

    /// Turns Kin to face right (`1.0`) or left (`-1.0`). In between, they are mid-turn, a
    /// flat sheet seen edge on.
    pub fn facing(&self, direction: f64) -> Action {
        self.root.scale_xy_to((self.size * direction, -self.size))
    }

    /// Puts every joint, the face and the kite into `pose`.
    pub fn pose(&self, pose: &Pose) -> Action {
        Action::all([self.body(pose), self.face(pose)])
    }

    /// Puts every joint and the kite into `pose`, leaving the face as it is.
    pub fn body(&self, p: &Pose) -> Action {
        let turn = p.head.turn;
        let shadow = (1.0 - p.lift / 60.0).max(0.45);
        let mut actions = vec![
            self.ground.scale_xy_to((shadow, shadow * 0.125)),
            self.body.move_to((0.0, -p.lift)),
            self.pelvis.move_to((0.0, HIP + p.drop)),
            self.upper.rotate_to(p.lean.to_radians()),
            self.upper.scale_xy_to((1.0 / p.squash.sqrt(), p.squash)),
            self.legs_back.fade_to(on(!p.legs_front)),
            self.legs_front.fade_to(on(p.legs_front)),
            self.arm_l_front.fade_to(on(turn <= 0.3)),
            self.back_kite.move_to((-turn * 18.0, -64.0)),
            self.back_kite.rotate_to(p.kite_rot.to_radians()),
            self.kite_on_back(p.kite_on_back),
            self.placket.move_to((turn * 9.0, 0.0)),
            self.scarf.move_to((-12.0 - turn * 6.0, NECK + 6.0)),
            self.scarf(p.scarf),
            self.head.rotate_to(p.head.rot.to_radians()),
            self.ears.move_to((-turn * 4.0, 0.0)),
            self.fringe.move_to((turn * 3.0, 0.0)),
            self.face.features.move_to((turn * 12.0, 0.0)),
            self.face.nose.move_to((turn * 3.6 - 1.0, -38.0)),
            self.face.mouth.move_to((turn * 2.4, -22.0)),
        ];
        for (i, leg) in [p.leg_l, p.leg_r].iter().enumerate() {
            let shin = leg.hip + leg.knee;
            // Feet point toward Kin's front once the body has turned.
            let toes = if i == 1 || turn > 0.35 { 1.0 } else { -1.0 };
            actions.push(self.hip[i].each(|h| h.rotate_to(limb(leg.hip))));
            actions.push(self.knee[i].each(|h| h.rotate_to(limb(leg.knee))));
            actions
                .push(self.foot[i].each(|h| h.rotate_to((shin * (1.0 - leg.foot)).to_radians())));
            actions.push(self.foot[i].each(|h| h.scale_xy_to((toes, 1.0))));
        }
        for (i, arm) in [p.arm_l, p.arm_r].iter().enumerate() {
            actions.push(self.shoulder[i].each(|h| h.rotate_to(limb(arm.sh))));
            actions.push(self.elbow[i].each(|h| h.rotate_to(limb(arm.el))));
        }
        Action::all(actions)
    }

    /// Shows or hides the kite on Kin's back, leaving the rest of the pose alone: played
    /// with no duration, the kite leaves the back the moment it leaves the hand.
    pub fn kite_on_back(&self, shown: bool) -> Action {
        self.back_kite.fade_to(on(shown))
    }

    /// Blows the scarf to `sway`, -1 to 1 with Kin's front positive, leaving the rest of the
    /// pose alone. Played in a branch, it is wind during another performance; the next pose
    /// sets the scarf again.
    pub fn scarf(&self, sway: f64) -> Action {
        // Each tail swings about the knot as far as its end moves in the design: 32 units
        // per unit of sway for the front tail, a little less for the shorter back one.
        Action::all([
            self.tails[0].rotate_to(-(32.0 * 0.8 * sway / 46.0).atan()),
            self.tails[1].rotate_to(-(32.0 * sway / 62.0).atan()),
        ])
    }

    /// Sets the face for `pose`'s expression, with the eyes following its head turn and
    /// blink.
    pub fn face(&self, p: &Pose) -> Action {
        let face = p.expr.face();
        let look = face.look.unwrap_or(DVec2::new(p.head.turn * 1.6, 0.0));
        let parts = &self.face;
        let mut actions = vec![parts.blush.fade_to(face.blush), parts.sweat.fade_to(face.sweat)];
        for (eye, kind) in parts.eyes.iter().zip([face.eye_l, face.eye_r]) {
            actions.push(eye.dot.move_to((eye.x + look.x, -45.0 + look.y)));
            actions.push(eye.dot.scale_xy_to(eye_scale(kind, p.blink)));
            actions.push(eye.dot.fade_to(on(matches!(kind, Eye::Dot | Eye::Wide))));
            actions.push(eye.happy.fade_to(on(kind == Eye::Happy)));
            actions.push(eye.closed.fade_to(on(kind == Eye::Closed)));
        }
        for ((x, brow), [raise, tilt]) in parts.brows.iter().zip([face.brow_l, face.brow_r]) {
            actions.push(brow.move_to((*x, -60.0 + raise)));
            actions.push(brow.rotate_to(tilt.to_radians()));
        }
        for (kind, mouth) in &parts.mouths {
            actions.push(mouth.fade_to(on(*kind == face.mouth)));
        }
        Action::all(actions)
    }

    /// Closes the eyes by `amount`, 0 open to 1 shut, without touching anything else. A
    /// blink is this to 1 and back to 0, quickly.
    pub fn blink(&self, pose: &Pose, amount: f64) -> Action {
        let face = pose.expr.face();
        Action::all(
            self.face
                .eyes
                .iter()
                .zip([face.eye_l, face.eye_r])
                .map(|(eye, kind)| eye.dot.scale_xy_to(eye_scale(kind, amount))),
        )
    }

    /// Where Kin's right hand is, in scene units, when they stand at `at` facing
    /// `direction` in `pose`. Use it to tie a kite string to the hand.
    pub fn hand(&self, pose: &Pose, at: impl Into<DVec2>, direction: f64) -> DVec2 {
        let place = |rotation: f64, position: DVec2| {
            DAffine2::from_scale_angle_translation(DVec2::ONE, rotation, position)
        };
        let root = DAffine2::from_scale_angle_translation(
            DVec2::new(self.size * direction, -self.size),
            0.0,
            at.into(),
        );
        let upper = DAffine2::from_scale_angle_translation(
            DVec2::new(1.0 / pose.squash.sqrt(), pose.squash),
            pose.lean.to_radians(),
            DVec2::ZERO,
        );
        let chain = root
            * place(0.0, DVec2::new(0.0, -pose.lift))
            * place(0.0, DVec2::new(0.0, HIP + pose.drop))
            * upper
            * place(limb(pose.arm_r.sh), DVec2::new(26.0, SHOULDER))
            * place(limb(pose.arm_r.el), DVec2::new(0.0, UPPER_ARM));
        chain.transform_point2(DVec2::new(0.0, FOREARM))
    }
}

/// A limb angle from the design (from straight down, toward the front) as a rotation of a
/// limb drawn pointing down.
fn limb(degrees: f64) -> f64 {
    (-degrees).to_radians()
}

/// 1 for shown, 0 for hidden.
fn on(shown: bool) -> f64 {
    if shown {
        1.0
    } else {
        0.0
    }
}

/// The dot eye's scale: wide eyes are bigger, and blinking flattens the dot.
fn eye_scale(kind: Eye, blink: f64) -> DVec2 {
    let r = if kind == Eye::Wide { 6.2 / EYE } else { 1.0 };
    DVec2::new(r, r * (1.0 - 0.9 * blink.clamp(0.0, 1.0)))
}

/// A scarf tail hanging from the knot: straight down, kinked a little at the middle.
fn tail_points(length: f64) -> [[f64; 2]; 3] {
    [[0.0, 0.0], [-5.0, length * 0.55], [-2.0, length]]
}

/// One leg: the thigh hangs from the hip, the shin from the knee, the foot from the ankle.
/// Returns the hip, knee and foot groups.
fn leg(
    s: &mut Scene,
    parent: &Handle<Group>,
    side: f64,
    c: &Colors,
    ink: crate::paper::Ink,
) -> [Handle<Group>; 3] {
    let hip = s.add_to(parent, Group::new().at((side * 12.0, 0.0)));
    strip(s, &hip, &[[0.0, 0.0], [0.0, THIGH]], 9.0, ink.paint(c.skin));
    let knee = s.add_to(&hip, Group::new().at((0.0, THIGH)));
    strip(s, &knee, &[[0.0, 0.0], [0.0, SHIN]], 9.0, ink.paint(c.skin));
    let foot = s.add_to(&knee, Group::new().at((0.0, SHIN)));
    // A chappal under the foot, drawn for a foot pointing right; the group mirrors it.
    s.add_to(&foot, RoundedRect::new(28.0, 5.0, 2.5).fill(ink.paint(c.bone_shade)).at((7.0, 5.5)));
    fill(s, &foot, &ellipse(6.0, 0.0, 12.0, 5.5), ink.paint(c.skin_shade));
    strip(s, &foot, &[[13.0, 2.0], [2.0, -5.0]], 2.6, ink.paint(c.indigo));
    // The shorts end four fifths of the way down the thigh.
    strip(s, &hip, &[[0.0, 0.0], [0.0, THIGH * 0.8]], 17.0, ink.paint(c.indigo));
    [hip, knee, foot]
}

/// One arm: the sleeve hangs from the shoulder, the forearm and hand from the elbow.
/// Returns the shoulder and elbow groups, and the hand.
fn arm(
    s: &mut Scene,
    parent: &Handle<Group>,
    side: f64,
    c: &Colors,
    ink: crate::paper::Ink,
) -> ([Handle<Group>; 2], Handle<Circle>) {
    let shoulder = s.add_to(parent, Group::new().at((side * 26.0, SHOULDER)));
    strip(s, &shoulder, &[[0.0, 0.0], [0.0, UPPER_ARM]], 14.0, ink.paint(c.kurta_shade));
    let elbow = s.add_to(&shoulder, Group::new().at((0.0, UPPER_ARM)));
    strip(s, &elbow, &[[0.0, 0.0], [0.0, FOREARM]], 8.5, ink.paint(c.skin));
    // The sleeve's cuff covers the elbow, a third of the way down the forearm.
    strip(s, &elbow, &[[0.0, 0.0], [0.0, FOREARM * 0.3]], 14.0, ink.paint(c.kurta_shade));
    let hand = dot(s, &elbow, [0.0, FOREARM], 7.5, ink.paint(c.skin));
    ([shoulder, elbow], hand)
}

/// The head's sheets, back to front: hair, ears, the face with its features, and the
/// fringe. Returns the ears and fringe groups, which slide as the head turns, and the face.
fn head_sheets(
    s: &mut Scene,
    head: &Handle<Group>,
    c: &Colors,
) -> (Handle<Group>, FaceParts, Handle<Group>) {
    sheet(s, head, c.shadow, |s, g, ink| fill(s, g, HAIR_BACK, ink.paint(c.hair)));
    let ears = s.add_to(head, Group::new());
    sheet(s, &ears, c.shadow, |s, g, ink| {
        fill(s, g, &ellipse(-45.0, -46.0, 8.0, 10.0), ink.paint(c.skin_shade));
        fill(s, g, &ellipse(45.0, -46.0, 8.0, 10.0), ink.paint(c.skin_shade));
    });
    sheet(s, head, c.shadow, |s, g, ink| {
        fill(s, g, FACE, ink.paint(c.skin));
        if !ink.is_shadow() {
            // The shadow-side cheek: darker paper tucked under the hairline.
            fill(s, g, CHEEK, c.skin_shade);
        }
    });
    // Drawn on the face sheet, which casts the only shadow.
    let face = features(s, head, c);
    let fringe = s.add_to(head, Group::new());
    sheet(s, &fringe, c.shadow, |s, g, ink| {
        fill(s, g, FRINGE, ink.paint(c.hair));
        if !ink.is_shadow() {
            line(s, g, "M-30,-90 Q-12,-102 4,-98", 3.0, c.hair_light);
        }
    });
    (ears, face, fringe)
}

/// The face's features, each kind of eye and mouth in its own group so expressions can
/// swap them.
fn features(s: &mut Scene, parent: &Handle<Group>, c: &Colors) -> FaceParts {
    let features = s.add_to(parent, Group::new());
    let blush = s.add_to(&features, Group::new());
    s.add_to(&blush, Circle::new(7.0).fill(c.accent).at((-27.0, -28.0)).opacity(0.28));
    s.add_to(&blush, Circle::new(7.0).fill(c.accent).at((27.0, -28.0)).opacity(0.22));
    let eye = |s: &mut Scene, x: f64| {
        let dot_eye = s.add_to(&features, Group::new().at((x, -45.0)));
        s.add_to(&dot_eye, Circle::new(EYE).fill(c.hair));
        dot(s, &dot_eye, [EYE * 0.32, -EYE * 0.36], EYE * 0.26, c.bone);
        let happy = s.add_to(&features, Group::new().at((x, -45.0)).opacity(0.0));
        line(s, &happy, "M-6,2 Q0,-7 6,2", 3.2, c.hair);
        let closed = s.add_to(&features, Group::new().at((x, -45.0)).opacity(0.0));
        line(s, &closed, "M-6,-1 Q0,5 6,-1", 3.2, c.hair);
        EyeParts { x, dot: dot_eye, happy, closed }
    };
    let eyes = [eye(s, -17.0), eye(s, 17.0)];
    let brow = |s: &mut Scene, x: f64, bend: f64| {
        let brow = s.add_to(&features, Group::new().at((x, -60.0)));
        line(s, &brow, &format!("M-7,{bend} Q0,-2 7,{}", -bend), 3.0, c.hair);
        (x, brow)
    };
    let brows = [brow(s, -17.0, 1.0), brow(s, 17.0, -1.0)];
    let nose = s.add_to(&features, Group::new().at((-1.0, -38.0)));
    line(s, &nose, "M0,0 q4,3 0,6", 2.4, c.skin_shade);
    let mouth = s.add_to(&features, Group::new().at((0.0, -22.0)));
    let mouths = Mouth::ALL
        .iter()
        .map(|&kind| {
            let g = s.add_to(&mouth, Group::new().opacity(0.0));
            mouth_shape(s, &g, kind, c);
            (kind, g)
        })
        .collect();
    let sweat = s.add_to(parent, Group::new().opacity(0.0));
    fill(s, &sweat, "M38,-90 q7,10 0,14 q-7,-4 0,-14 Z", c.sweat);
    FaceParts { features, blush, eyes, brows, nose, mouth, mouths, sweat }
}

/// One kind of mouth, centred on the mouth's origin.
fn mouth_shape(s: &mut Scene, g: &Handle<Group>, kind: Mouth, c: &Colors) {
    match kind {
        Mouth::Smile => {
            line(s, g, "M-9,-1 Q0,8 9,-1", 3.0, c.mouth);
        }
        Mouth::Open => {
            fill(s, g, "M-11,-3 Q0,-6 11,-3 Q9,12 0,12 Q-9,12 -11,-3 Z", c.mouth);
            s.add_to(g, RoundedRect::new(14.0, 4.5, 1.5).fill(c.bone).at((0.0, -2.25)));
            fill(s, g, &ellipse(0.0, 9.5, 5.0, 2.6), c.accent);
        }
        Mouth::O => {
            fill(s, g, &ellipse(0.0, 3.0, 4.6, 6.0), c.mouth);
        }
        Mouth::Smirk => {
            line(s, g, "M-7,1 Q2,6 10,-4", 3.0, c.mouth);
        }
        Mouth::Flat => {
            strip(s, g, &[[-8.0, 1.0], [8.0, 1.0]], 3.2, c.mouth);
        }
        Mouth::Pout => {
            line(s, g, "M-7,5 Q0,-3 7,5", 3.0, c.mouth);
        }
        Mouth::Small => {
            line(s, g, "M-5,0 Q0,4 5,0", 3.0, c.mouth);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pose::Expr;
    use kinetic_core::{Shape, Timeline};

    fn timeline(f: impl FnOnce(&mut Scene, &Kin)) -> (Timeline, Kin) {
        let mut s = Scene::new();
        let kin = Kin::add(&mut s, (100.0, -200.0), 0.8);
        f(&mut s, &kin);
        (s.build(), kin)
    }

    #[test]
    fn builds_the_same_puppet_every_time() {
        assert_eq!(timeline(|_, _| ()).0, timeline(|_, _| ()).0);
    }

    #[test]
    fn every_piece_draws_something() {
        let (tl, _) = timeline(|_, _| ());
        for (i, node) in tl.nodes.iter().enumerate() {
            if let Shape::Path(path) = &node.shape {
                assert!(!path.els.is_empty(), "node {i} has an empty path");
            }
        }
    }

    #[test]
    fn starts_in_the_rest_pose() {
        let (rest, _) = timeline(|_, _| ());
        let (posed, _) = timeline(|s, kin| s.play(kin.pose(&Pose::BASE), 0.0));
        let worlds =
            |tl: &Timeline| tl.evaluate(0.0).nodes.iter().map(|n| n.world).collect::<Vec<_>>();
        assert_eq!(worlds(&rest), worlds(&posed));
    }

    #[test]
    fn the_hand_is_where_the_rig_draws_it() {
        for (name, pose) in Pose::SHEET {
            for direction in [1.0, -1.0] {
                let (tl, kin) = timeline(|s, kin| {
                    s.play(Action::all([kin.pose(&pose), kin.facing(direction)]), 1.0)
                });
                let frame = tl.evaluate(1.0);
                let drawn = frame.nodes[kin.hand_r.id().0 as usize].world.translation;
                let computed = kin.hand(&pose, (100.0, -200.0), direction);
                assert!(drawn.distance(computed) < 1e-9, "{name}: {drawn} vs {computed}");
            }
        }
    }

    #[test]
    fn standing_puts_the_feet_on_the_ground_and_the_head_on_top() {
        let (tl, _) = timeline(|_, _| ());
        let frame = tl.evaluate(0.0);
        let ys: Vec<f64> = frame.nodes.iter().map(|n| n.world.translation.y).collect();
        let lowest = ys.iter().cloned().fold(f64::MAX, f64::min);
        let highest = ys.iter().cloned().fold(f64::MIN, f64::max);
        // Feet at -200, the head group about 162 units up at size 0.8.
        assert!((lowest - -200.0).abs() < 10.0, "lowest {lowest}");
        assert!(highest > -200.0 + 0.8 * 150.0, "highest {highest}");
    }

    #[test]
    fn each_expression_shows_one_mouth() {
        for expr in Expr::ALL {
            let pose = Pose::BASE.with_expr(expr);
            let (tl, kin) = timeline(|s, kin| s.play(kin.face(&pose), 0.0));
            let frame = tl.evaluate(0.0);
            let shown: Vec<Mouth> = kin
                .face
                .mouths
                .iter()
                .filter(|(_, g)| frame.nodes[g.id().0 as usize].props.opacity > 0.0)
                .map(|(kind, _)| *kind)
                .collect();
            assert_eq!(shown, [expr.face().mouth], "{expr:?}");
        }
    }

    #[test]
    fn turning_hides_the_near_copy_of_the_far_arm() {
        let (tl, kin) = timeline(|s, kin| s.play(kin.pose(&Pose::RUN), 0.0));
        assert_eq!(tl.evaluate(0.0).nodes[kin.arm_l_front.id().0 as usize].props.opacity, 0.0);
    }

    #[test]
    fn a_blink_flattens_the_eyes_and_opens_again() {
        let (tl, kin) = timeline(|s, kin| {
            s.play(kin.blink(&Pose::BASE, 1.0), 0.05);
            s.play(kin.blink(&Pose::BASE, 0.0), 0.05);
        });
        let dot = kin.face.eyes[0].dot.id().0 as usize;
        assert!((tl.evaluate(0.05).nodes[dot].props.scale.y - 0.1).abs() < 1e-12);
        assert_eq!(tl.evaluate(0.1).nodes[dot].props.scale.y, 1.0);
    }

    #[test]
    fn the_back_kite_hides_on_its_own() {
        let (tl, kin) = timeline(|s, kin| s.play(kin.kite_on_back(false), 0.0));
        let (before, after) = (timeline(|_, _| ()).0.evaluate(0.0), tl.evaluate(0.0));
        let changed: Vec<usize> = (0..after.nodes.len())
            .filter(|&i| before.nodes[i].props != after.nodes[i].props)
            .collect();
        assert_eq!(changed, [kin.back_kite.id().0 as usize]);
    }

    #[test]
    fn wind_moves_only_the_scarf() {
        let (calm, _) = timeline(|_, _| ());
        let (windy, kin) = timeline(|s, kin| s.play(kin.scarf(1.0), 0.0));
        let (a, b) = (calm.evaluate(0.0), windy.evaluate(0.0));
        let moved: Vec<usize> =
            (0..a.nodes.len()).filter(|&i| a.nodes[i].props != b.nodes[i].props).collect();
        assert_eq!(moved, [kin.tails[0].id().0 as usize, kin.tails[1].id().0 as usize]);
        // Toward the front is +x in Kin's frame, which a negative rotation gives here.
        assert!(b.nodes[moved[1]].props.rotation < 0.0);
    }

    #[test]
    fn hops_shrink_the_shadow_on_the_ground() {
        let (tl, kin) = timeline(|s, kin| s.play(kin.pose(&Pose::RUN), 0.0));
        let scale = tl.evaluate(0.0).nodes[kin.ground.id().0 as usize].props.scale;
        assert!(scale.x < 1.0 && scale.x > 0.45);
    }
}
