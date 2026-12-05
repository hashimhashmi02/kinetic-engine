//! Lanterns on a wire at night. Each lantern is a group that swings about the point it
//! hangs from; the lanterns light one by one with a glow, the wind sets them swinging under
//! motion blur, and the camera moves in on one of them while the city behind goes out of
//! focus. A title rides in the camera, so it stays put while the view moves.

use kinetic_core::{
    spring, Action, Camera, DVec2, Ease, Gradient, Group, Handle, Line, LinearRgba, Rect,
    RoundedRect, Scene, Spring, Text, Timeline,
};

/// How many lanterns hang on the wire.
pub const LANTERNS: usize = 7;
/// The lantern the camera moves in on.
const HERO: usize = 4;
/// How far the camera zooms in on it.
const CLOSE_UP: f64 = 2.2;

/// One lantern: the group it swings in, its paper body, and the group that glows.
struct Lantern {
    swing: Handle<Group>,
    body: Handle<RoundedRect>,
    light: Handle<Group>,
}

/// The parts of the scene its beats animate.
struct Cast {
    far: Handle<Group>,
    lanterns: Vec<Lantern>,
    camera: Handle<Camera>,
}

/// sRGB hex to linear light.
fn hex(rgb: u32) -> LinearRgba {
    LinearRgba::from_hex(rgb)
}

/// The wire: a quadratic bezier from one side of the street to the other, sagging in the
/// middle. Its ends are just outside the frame.
const WIRE: [DVec2; 3] =
    [DVec2::new(-760.0, 200.0), DVec2::new(0.0, 40.0), DVec2::new(760.0, 200.0)];

/// Where the `i`th lantern hangs: evenly along the wire.
pub fn hanging_point(i: usize) -> DVec2 {
    let [a, control, b] = WIRE;
    let u = (i as f64 + 1.0) / (LANTERNS as f64 + 1.0);
    let v = 1.0 - u;
    v * v * a + 2.0 * v * u * control + u * u * b
}

/// Builds the street, the lanterns and the camera.
fn cast(s: &mut Scene) -> Cast {
    s.add(Rect::new(3200.0, 1800.0).fill_gradient(Gradient::linear(
        (0.0, 700.0),
        (0.0, -500.0),
        [(0.0, hex(0x0b1026)), (0.6, hex(0x262447)), (1.0, hex(0x4a3253))],
    )));

    // The city behind: blocks of houses with a few lit windows, all in one group so the
    // camera's focus pull can blur them together.
    let far = s.add(Group::new());
    for i in 0..24 {
        let k = i as f64;
        let height = 220.0 + 90.0 * ((i * 37 % 5) as f64) / 4.0;
        let x = -1500.0 + k * 130.0;
        s.add_to(&far, Rect::new(132.0, height).fill(hex(0x17142a)).at((x, -360.0 + height / 2.0)));
        if i % 3 != 1 {
            let window = Rect::new(16.0, 22.0).fill(hex(0xd9a35a)).opacity(0.7);
            s.add_to(&far, window.at((x - 20.0, -360.0 + height - 40.0)));
        }
    }

    // The wire, and the lanterns hanging from it.
    s.add(
        kinetic_core::PathShape::new(
            kinetic_core::PathData::new().move_to(WIRE[0]).quad_to(WIRE[1], WIRE[2]),
        )
        .fill(LinearRgba::TRANSPARENT)
        .stroke(hex(0x0d0a14), 3.0),
    );
    let lanterns = (0..LANTERNS)
        .map(|i| {
            let swing = s.add(Group::new().at(hanging_point(i)));
            s.add_to(&swing, Line::new((0.0, 0.0), (0.0, -46.0)).stroke(hex(0x0d0a14), 2.0));
            let light = s.add_to(&swing, Group::new().at((0.0, -84.0)).glow(0.0, 26.0));
            let body = s.add_to(&light, RoundedRect::new(58.0, 74.0, 24.0).fill(hex(0x5a3d3a)));
            for y in [38.0, -38.0] {
                s.add_to(&light, Rect::new(34.0, 8.0).fill(hex(0x231a1f)).at((0.0, y)));
            }
            Lantern { swing, body, light }
        })
        .collect();

    let camera = s.camera();
    Cast { far, lanterns, camera }
}

/// Writes the scene into `s`.
pub fn scene(s: &mut Scene) {
    perform(s);
}

/// Writes the scene into `s` and returns what it animates.
fn perform(s: &mut Scene) -> Cast {
    s.set_background(hex(0x0b1026));
    s.set_motion_blur(0.5, 8);
    let c = cast(s);
    let lit = hex(0xf2b45a);

    let title = s.add_text_to(
        &c.camera,
        Text::new("Lanterns").bold().size(64.0).fill(hex(0xefe7d6)).opacity(0.0).at((0.0, -262.0)),
    );
    let note = s.add_text_to(
        &c.camera,
        Text::new("groups, glow, blur and the camera")
            .size(24.0)
            .letter_spacing(1.0)
            .fill(hex(0xc9bba0))
            .opacity(0.0)
            .at((0.0, -310.0)),
    );
    s.parallel([title.fade_to(1.0), note.fade_to(0.9)], (0.6, Ease::OutSine));

    // The lanterns light one by one.
    s.stagger(
        c.lanterns.iter().map(|l| Action::all([l.body.fill_to(lit), l.light.glow_to(0.9)])),
        (0.35, Ease::OutCubic),
        0.18,
    );

    // A gust: every lantern swings out and settles back on a wobbly spring.
    s.stagger(c.lanterns.iter().map(|l| l.swing.rotate_to(0.4)), (0.18, Ease::OutQuad), 0.05);
    s.stagger(c.lanterns.iter().map(|l| l.swing.rotate_to(0.0)), Spring::WOBBLY, 0.05);

    // The camera moves in on one lantern while the city behind goes soft.
    let hero = hanging_point(HERO) + DVec2::new(0.0, -84.0);
    s.parallel(
        [
            c.camera.pan_to(hero),
            c.camera.zoom_to(CLOSE_UP),
            c.far.blur_to(7.0),
            title.fade_to(0.0),
            note.fade_to(0.0),
        ],
        (2.0, Ease::InOutCubic),
    );
    s.play(c.lanterns[HERO].light.glow_to(1.4), (0.5, Ease::OutSine));
    s.wait(0.6);

    // And back out, with a slight turn, as the lanterns go dark from right to left.
    s.parallel(
        [c.camera.pan_to((0.0, 0.0)), c.camera.zoom_to(1.0), c.far.blur_to(0.0)],
        spring().stiffness(40.0).damping(11.0),
    );
    s.stagger(
        c.lanterns
            .iter()
            .rev()
            .map(|l| Action::all([l.body.fill_to(hex(0x5a3d3a)), l.light.glow_to(0.0)])),
        (0.3, Ease::InCubic),
        0.12,
    );
    s.wait(0.5);
    c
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
    fn plays_in_under_fifteen_seconds() {
        let tl = build();
        assert!(tl.duration > 5.0 && tl.duration < 15.0, "{}", tl.duration);
    }

    #[test]
    fn the_wire_sags_in_the_middle() {
        let (left, middle) = (hanging_point(0), hanging_point(LANTERNS / 2));
        assert!(middle.y < left.y);
        assert!((hanging_point(0).x + hanging_point(LANTERNS - 1).x).abs() < 1e-9);
    }

    #[test]
    fn lanterns_light_up_and_the_camera_moves_in() {
        let mut s = Scene::new();
        let c = perform(&mut s);
        let tl = s.build();
        let glow =
            |t: f64, i: usize| tl.evaluate(t).nodes[c.lanterns[i].light.id().0 as usize].props.glow;
        let zoom = |t: f64| tl.evaluate(t).nodes[c.camera.id().0 as usize].props.scale.x;
        assert_eq!(glow(0.0, 0), 0.0);
        // Every lantern is lit by the time the gust starts.
        assert!((0..LANTERNS).all(|i| glow(3.0, i) > 0.8));
        // At its closest the camera is zoomed in on the hero lantern, and it ends where it began.
        let closest =
            (0..=200).map(|k| zoom(tl.duration * f64::from(k) / 200.0)).fold(0.0, f64::max);
        assert!((closest - CLOSE_UP).abs() < 0.05, "{closest}");
        assert!((zoom(tl.duration) - 1.0).abs() < 1e-3);
    }
}
