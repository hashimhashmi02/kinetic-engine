//! Kin's first kite: a forty second short about a rooftop in the old city at dusk.
//!
//! The set's paper layers rise into place and the sun comes up behind the mosque. Kin runs
//! onto the roof, throws the red kite into the wind, wins a kite fight with a rival from
//! the next roof as night falls and the city lights up, and waves before the end titles.
//!
//! The performance is ordinary timeline code, written beat by beat at absolute times. The
//! kites and their strings follow Kin's hand, so they are sampled from the built
//! performance and added as tracks afterwards; see `kites`.

mod kites;
mod poses;
mod set;

use kin_rig::{Expr, Kin, Pose, Tone};
use kinetic_core::{
    spring, Action, Camera, Ease, Group, Handle, LinearRgba, Rect, Scene, Spring, Text, Timeline,
};

use kites::Sky;
use poses::*;
use set::Set;

/// When Kin takes the kite off their back and jumps to throw it.
const T_THROW: f64 = 12.75;
/// When the kite leaves Kin's hand, near the top of the jump.
const T_LAUNCH: f64 = 13.05;
/// When the rival kite flies in from the right.
const T_RIVAL: f64 = 19.0;
/// When Kin's string cuts the rival's.
const T_CUT: f64 = 23.4;
/// When night begins to fall.
const T_NIGHT: f64 = 27.5;
/// When the end titles begin.
const T_TITLES: f64 = 35.0;
/// The end of the film.
const T_END: f64 = 41.5;

/// Where Kin stands once they have run onto the roof, in scene units.
const MARK: (f64, f64) = (-160.0, -250.0);
/// Kin's size in the frame.
const KIN_SIZE: f64 = 0.95;

/// A small seeded random number generator, so the set is cut the same way every build.
#[derive(Debug, Clone)]
struct Lcg(u64);

impl Lcg {
    /// The next number, in [0, 1).
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A number in [a, b).
    fn range(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.next()
    }

    /// Shuffles `items` in place (Fisher-Yates).
    fn shuffle(&mut self, items: &mut [usize]) {
        for i in (1..items.len()).rev() {
            let j = ((self.next() * (i + 1) as f64) as usize).min(i);
            items.swap(i, j);
        }
    }
}

/// Runs `f` from `t` seconds into the film, leaving the cursor where it was. The film's
/// beats are written this way, each at its own time, so one can be retimed without
/// shifting the rest.
fn at(s: &mut Scene, t: f64, f: impl FnOnce(&mut Scene)) {
    s.branch(|s| {
        let now = s.time();
        s.wait(t - now);
        f(s);
    });
}

/// Everything the beats animate.
struct Cast {
    world: Handle<Group>,
    set: Set,
    sky: Sky,
    kin: Kin,
    camera: Handle<Camera>,
    scrim: Handle<Rect>,
}

/// Writes the film into `s`.
pub fn scene(s: &mut Scene) {
    film(s);
}

/// Writes the film into `s` and returns what it animates.
fn film(s: &mut Scene) -> Cast {
    let ink = LinearRgba::from_hex(0x0b0910);
    s.set_background(ink);
    // A 180 degree shutter: the run, the jump and the throw smear as film would.
    s.set_motion_blur(0.5, 8);
    // Real recordings cut to these beats: see audio/SOUND_BRIEF.md.
    s.set_soundtrack("audio/soundtrack.m4a");

    // The world: the set, the rival's kite in front of it, Kin, and Kin's kite in front.
    // The camera comes after it, so the titles and the scrim inside it draw on top.
    let world = s.add(Group::new().opacity(0.0));
    let camera = s.camera();
    let set = Set::add(s, &world);
    let near = s.add_to(&world, Group::new());
    let kin = Kin::add_to(s, &world, (900.0, MARK.1), KIN_SIZE);
    let front = s.add_to(&world, Group::new());
    let sky = Sky::add(s, &set.distant, &near, &front);
    let scrim = s.add_to(&camera, Rect::new(1400.0, 800.0).fill(ink).opacity(0.0));

    let cast = Cast { world, set, sky, kin, camera, scrim };
    s.branch(|s| {
        opening(s, &cast);
        entrance(s, &cast);
        launch(s, &cast);
        fight(s, &cast);
        nightfall(s, &cast);
        ending(s, &cast);
    });

    // The kites follow Kin's hand, so they are added last, sampled from the rest.
    let probe = s.clone().build();
    cast.sky.bake(s, &probe, cast.kin.right_hand().id().0 as usize);
    cast
}

/// A soft spring for settling into a pose.
fn settle() -> Spring {
    spring().stiffness(170.0).damping(15.0)
}

/// A quick blink at `t`, for a pose whose eyelids are otherwise at `pose.blink`.
fn blink(s: &mut Scene, kin: &Kin, t: f64, pose: &Pose) {
    at(s, t, |s| {
        s.play(kin.blink(pose, 1.0), (0.06, Ease::InCubic));
        s.play(kin.blink(pose, pose.blink), (0.1, Ease::OutCubic));
    });
}

/// The bone-white the titles are set in.
fn title_color() -> LinearRgba {
    kin_rig::Colors::new().thread
}

/// 0 to 5.6 s: the set rises out of the dark, and the title.
fn opening(s: &mut Scene, c: &Cast) {
    let set = &c.set;
    s.play(c.world.fade_to(1.0), (1.2, Ease::OutSine));
    at(s, 0.3, |s| s.play(set.sky_in(), (2.2, Ease::InOutSine)));
    at(s, 1.0, |s| s.play(set.sun_up(), (2.6, Ease::OutCubic)));
    at(s, 1.2, |s| {
        s.stagger((0..3).map(|i| set.rise(i)), spring().stiffness(70.0).damping(14.0), 0.3);
    });
    at(s, 3.0, |s| s.stagger(set.wires_drawn(), (1.4, Ease::InOutCubic), 0.3));
    at(s, 3.4, |s| s.play(c.sky.show_distant(), (1.0, Ease::OutSine)));

    let presents = s.add_text_to(
        &c.camera,
        Text::new("Kinetic presents")
            .size(26.0)
            .letter_spacing(3.0)
            .fill(title_color())
            .opacity(0.0)
            .at((0.0, 236.0)),
    );
    let title = s.add_text_to(
        &c.camera,
        Text::new("Kin's First Kite").bold().size(96.0).fill(title_color()).at((0.0, 160.0)),
    );
    let letters = s.glyphs(title);
    s.set(Action::all(letters.iter().map(|g| g.scale_to(0.0))));
    at(s, 1.8, |s| s.play(presents.fade_to(0.85), (0.8, Ease::OutSine)));
    at(s, 2.3, |s| s.stagger(letters.iter().map(|g| g.scale_to(1.0)), Spring::WOBBLY, 0.05));
    at(s, 4.9, |s| {
        s.parallel([presents.fade_to(0.0), title.fade_to(0.0)], (0.7, Ease::InOutSine));
    });
}

/// 5.2 to 13 s: Kin runs on, skids to a stop, sees the kites over the city and gets ready.
fn entrance(s: &mut Scene, c: &Cast) {
    let kin = &c.kin;
    s.set(kin.facing(-1.0));
    s.set(kin.pose(&RUN_A));

    // Two seconds of running at an even pace, four poses to a stride.
    at(s, 5.2, |s| {
        s.branch(|s| s.play(kin.move_to((-90.0, MARK.1)), (2.0, Ease::Linear)));
        let cycle = [PASS_A, RUN_B, PASS_B, RUN_A];
        for pose in cycle.iter().cycle().take(20) {
            s.play(kin.body(pose), (0.1, Ease::InOutSine));
        }
        // The skid, and the stop.
        s.branch(|s| s.play(kin.move_to(MARK), (0.4, Ease::OutCubic)));
        s.play(kin.pose(&BRAKE), (0.22, Ease::OutCubic));
        s.play(kin.pose(&ARRIVED), settle());
    });
    blink(s, kin, 8.0, &ARRIVED);

    // A turn to the right, toward the open sky.
    at(s, 8.4, |s| s.play(kin.facing(1.0), (0.4, Ease::InOutCubic)));
    at(s, 9.2, |s| s.play(kin.pose(&LOOK_UP), (0.5, Ease::InOutCubic)));
    // The wind picks up.
    at(s, 9.6, |s| {
        s.play(kin.scarf(0.9), (0.5, Ease::OutSine));
        s.play(kin.scarf(0.2), (0.7, Ease::InOutSine));
        s.play(kin.scarf(0.8), (0.6, Ease::InOutSine));
    });
    at(s, 10.4, |s| s.play(kin.pose(&POINT_UP), settle()));
    blink(s, kin, 11.0, &POINT_UP);
    at(s, 11.6, |s| s.play(kin.pose(&Pose::HERO), settle()));

    // Crouch, jump, and let go of the kite at the top.
    at(s, T_THROW - 0.45, |s| {
        s.play(kin.pose(&READY), (0.45, Ease::InOutCubic));
        s.play(kin.pose(&JUMP), (0.32, Ease::OutCubic));
        s.play(kin.pose(&LAND), (0.26, Ease::InQuad));
        s.play(kin.pose(&Pose::FLY), spring().stiffness(200.0).damping(14.0));
    });
}

/// 13 to 19 s: the kite climbs and Kin flies it as the camera rises to the sky.
fn launch(s: &mut Scene, c: &Cast) {
    let (kin, sky) = (&c.kin, &c.sky);
    // The kite goes from Kin's back to their hand as the throw begins; the string shows
    // once it is let go.
    at(s, T_THROW, |s| s.parallel([sky.red.group.fade_to(1.0), kin.kite_on_back(false)], 0.0));
    at(s, T_LAUNCH, |s| s.play(sky.red_thread.fade_to(1.0), 0.0));
    at(s, 13.6, |s| {
        s.parallel(
            [c.camera.pan_to((60.0, 120.0)), c.camera.zoom_to(0.86)],
            (2.6, Ease::InOutCubic),
        );
    });
    at(s, 14.4, |s| {
        for pose in [FLY_A, FLY_B, FLY_A, FLY_B] {
            s.play(kin.body(&pose), (1.1, Ease::InOutSine));
        }
    });
    at(s, 16.2, |s| s.play(kin.face(&FLY_A.with_expr(Expr::Grin)), (0.3, Ease::OutCubic)));
    blink(s, kin, 15.6, &FLY_A);
    blink(s, kin, 17.9, &FLY_A);
}

/// 19 to 27 s: a rival kite flies in, the strings cross, and Kin cuts it loose.
fn fight(s: &mut Scene, c: &Cast) {
    let (kin, sky) = (&c.kin, &c.sky);
    at(s, T_RIVAL, |s| {
        s.parallel(
            [sky.rival.group.fade_to(1.0), sky.rival_thread.fade_to(1.0)],
            (0.6, Ease::OutSine),
        );
    });
    at(s, T_RIVAL + 0.5, |s| s.play(kin.pose(&WARY), settle()));
    // Three tugs to climb above the rival, then the fling that cuts it.
    for t in [20.6, 21.6, 22.4] {
        at(s, t, |s| {
            s.play(kin.body(&PULL), (0.18, Ease::OutCubic));
            s.play(kin.body(&WARY), (0.4, Ease::InOutSine));
        });
    }
    at(s, T_CUT - 0.45, |s| {
        s.play(kin.body(&PULL), (0.25, Ease::OutCubic));
        s.play(kin.pose(&FLING), (0.2, Ease::OutBack));
    });

    // Cut: Kin's kite flashes, the rival drifts off and fades, its string falls away.
    s.set(sky.red.group.glow_radius_to(26.0));
    at(s, T_CUT, |s| {
        s.play(sky.red.group.glow_to(0.9), (0.2, Ease::OutCubic));
        s.play(sky.red.group.glow_to(0.2), (1.6, Ease::InOutSine));
    });
    at(s, T_CUT + 0.6, |s| {
        s.parallel(
            [sky.rival.group.blur_to(3.0), sky.rival.group.fade_to(0.0)],
            (2.4, Ease::InQuad),
        );
    });
    at(s, T_CUT + 0.6, |s| s.play(sky.rival_thread.fade_to(0.0), (1.4, Ease::InOutSine)));

    // Two hops for joy.
    at(s, T_CUT + 0.25, |s| {
        for _ in 0..2 {
            s.play(kin.pose(&HOP), (0.22, Ease::OutQuad));
            s.play(kin.pose(&DIP), (0.2, Ease::InQuad));
        }
        s.play(kin.pose(&FLY_A.with_expr(Expr::Grin)), settle());
    });
    blink(s, kin, 26.4, &FLY_A);
}

/// 27.5 to 35 s: night falls, the stars and the city's lights come on, and Kin waves.
fn nightfall(s: &mut Scene, c: &Cast) {
    let (kin, set) = (&c.kin, &c.set);
    at(s, T_NIGHT, |s| s.play(set.nightfall(&Tone::night()), (3.6, Ease::InOutSine)));
    at(s, T_NIGHT + 0.9, |s| s.stagger(set.stars(), (0.5, Ease::OutSine), 0.05));
    let (glow, panes) = set.windows();
    at(s, T_NIGHT + 1.5, |s| s.play(glow, (1.5, Ease::OutSine)));
    at(s, T_NIGHT + 1.5, |s| s.stagger(panes, (0.25, Ease::OutCubic), 0.06));
    let (glow, lamps) = set.bulbs();
    at(s, T_NIGHT + 2.9, |s| s.play(glow, (1.0, Ease::OutSine)));
    at(s, T_NIGHT + 2.9, |s| s.stagger(lamps, (0.2, Ease::OutCubic), 0.07));

    at(s, T_NIGHT + 0.4, |s| s.play(kin.pose(&STARGAZE), settle()));
    at(s, T_NIGHT + 1.6, |s| s.play(kin.pose(&FLY_B), settle()));
    at(s, 31.0, |s| {
        s.parallel([c.camera.pan_to((0.0, 60.0)), c.camera.zoom_to(0.82)], (3.5, Ease::InOutCubic));
    });
    at(s, 32.0, |s| {
        s.play(kin.pose(&WAVE_A), settle());
        for pose in [WAVE_B, WAVE_A, WAVE_B, WAVE_A] {
            s.play(kin.body(&pose), (0.22, Ease::InOutSine));
        }
        s.play(kin.pose(&FLY_A.with_expr(Expr::Grin)), settle());
    });
    blink(s, kin, 34.2, &FLY_A);
}

/// 35 s to the end: the world goes soft behind the end titles, and everything fades out.
fn ending(s: &mut Scene, c: &Cast) {
    at(s, T_TITLES, |s| {
        s.parallel([c.world.blur_to(5.0), c.scrim.fade_to(0.6)], (1.6, Ease::InOutSine));
    });
    let name = s.add_text_to(
        &c.camera,
        Text::new("Kinetic").bold().size(110.0).fill(title_color()).at((0.0, 180.0)),
    );
    let line = s.add_text_to(
        &c.camera,
        Text::new("every frame is a function of time")
            .size(30.0)
            .letter_spacing(1.0)
            .fill(title_color())
            .opacity(0.0)
            .at((0.0, 104.0)),
    );
    let credit = s.add_text_to(
        &c.camera,
        Text::new("Kin's First Kite, made in Kinetic")
            .size(20.0)
            .letter_spacing(2.0)
            .fill(title_color())
            .opacity(0.0)
            .at((0.0, 56.0)),
    );
    let letters = s.glyphs(name);
    s.set(Action::all(letters.iter().map(|g| g.scale_to(0.0))));
    at(s, T_TITLES + 0.6, |s| {
        s.stagger(letters.iter().map(|g| g.scale_to(1.0)), Spring::WOBBLY, 0.06)
    });
    at(s, T_TITLES + 1.6, |s| s.play(line.fade_to(0.9), (0.7, Ease::OutSine)));
    at(s, T_TITLES + 2.2, |s| s.play(credit.fade_to(0.6), (0.7, Ease::OutSine)));
    at(s, T_END - 1.7, |s| {
        s.parallel(
            [c.scrim.fade_to(1.0), name.fade_to(0.0), line.fade_to(0.0), credit.fade_to(0.0)],
            (1.4, Ease::InOutSine),
        );
    });
    at(s, T_END, |_| ());
}

kinetic_core::kinetic_scene!(scene);

/// The compiled film.
pub fn build() -> Timeline {
    let mut s = Scene::new();
    scene(&mut s);
    s.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_same_film_every_time() {
        assert_eq!(build(), build());
    }

    #[test]
    fn runs_between_thirty_and_forty_five_seconds() {
        let tl = build();
        assert!((T_END - 1e-9..T_END + 0.5).contains(&tl.duration), "{}", tl.duration);
        assert!((30.0..=45.0).contains(&tl.duration));
    }

    #[test]
    fn the_beats_are_in_order() {
        let beats = [T_THROW, T_LAUNCH, T_RIVAL, T_CUT, T_NIGHT, T_TITLES, T_END];
        assert!(beats.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn the_soundtrack_ships_with_the_scene() {
        let path = build().soundtrack.expect("a soundtrack");
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
        assert!(file.is_file(), "{} is missing", file.display());
    }

    #[test]
    fn the_sound_was_cut_to_these_beats() {
        // The soundtrack is placed on audio/cues.json; retiming a beat means recutting it.
        let cues = include_str!("../audio/cues.json");
        let beats = [
            ("throw", T_THROW),
            ("launch", T_LAUNCH),
            ("rival", T_RIVAL),
            ("cut", T_CUT),
            ("night", T_NIGHT),
            ("titles", T_TITLES),
            ("end", T_END),
        ];
        for (name, t) in beats {
            let frame = format!("\"{name}\": {}", (t * 60.0).round());
            assert!(cues.contains(&frame), "audio/cues.json has no {frame}");
        }
    }

    /// The film built with the parts it animates.
    fn cast() -> (Timeline, Cast) {
        let mut s = Scene::new();
        let cast = film(&mut s);
        (s.build(), cast)
    }

    #[test]
    fn opens_on_the_dark_and_fades_back_to_it() {
        let (tl, cast) = cast();
        assert_eq!(tl.background, LinearRgba::from_hex(0x0b0910));
        assert_eq!(tl.evaluate(0.0).nodes[cast.world.id().0 as usize].alpha, 0.0);
        assert_eq!(tl.evaluate(tl.duration).nodes[cast.scrim.id().0 as usize].alpha, 1.0);
    }

    #[test]
    fn the_titles_draw_over_the_world() {
        // Roots draw in the order they were made, each with everything inside it.
        let (tl, cast) = cast();
        let (world, camera) = (cast.world.id(), cast.camera.id());
        assert!(world.0 < camera.0);
        assert_eq!(tl.nodes[world.0 as usize].parent, None);
        assert_eq!(tl.nodes[camera.0 as usize].parent, None);
    }

    #[test]
    fn the_kite_leaves_from_kins_hand() {
        let (tl, cast) = cast();
        let world = |t: f64, id: usize| tl.evaluate(t).nodes[id].world.translation;
        let (hand, kite) =
            (cast.kin.right_hand().id().0 as usize, cast.sky.red.group.id().0 as usize);
        // Hidden until the throw, then held in the hand until it is let go.
        assert_eq!(tl.evaluate(T_THROW - 0.01).nodes[kite].alpha, 0.0);
        for t in [T_THROW, (T_THROW + T_LAUNCH) / 2.0, T_LAUNCH] {
            assert!(world(t, kite).distance(world(t, hand)) < 1.0, "at {t}");
        }
        // And a few seconds later it is high above Kin.
        assert!(world(T_LAUNCH + 4.0, kite).y > world(T_LAUNCH + 4.0, hand).y + 150.0);
    }

    #[test]
    fn the_random_numbers_are_seeded_and_in_range() {
        let (mut a, mut b) = (Lcg(3), Lcg(3));
        for _ in 0..1000 {
            let x = a.next();
            assert_eq!(x, b.next());
            assert!((0.0..1.0).contains(&x));
        }
        let mut items: Vec<usize> = (0..20).collect();
        Lcg(9).shuffle(&mut items);
        let mut sorted = items.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
        assert_ne!(items, sorted);
    }
}
