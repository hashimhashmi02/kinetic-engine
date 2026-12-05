//! The set: a paper theatre of the old city's rooftops at dusk. Its layers rise into place
//! at the start and its light turns to night near the end.
//!
//! Drawn in the design sheet's orientation, y down, inside a group flipped to the scene's
//! y up, at one unit per scene unit: a point (x, y) here is (x, -y) in the scene. Kin's
//! roof begins at y = 232, behind a parapet that rises to y = 190.

use kin_rig::paper::{ellipse, fill, path, round_rect, sheet, strip};
use kin_rig::{Colors, Tone};
use kinetic_core::{Action, Circle, DVec2, Gradient, Group, Handle, LinearRgba, PathShape, Scene};

use crate::Lcg;

/// Kin's roof, in the set's units.
pub const FLOOR: f64 = 232.0;
/// Top of the parapet behind Kin.
const PARAPET: f64 = 190.0;
/// Middle of the mosque on the skyline, which the sun sets behind.
const MOSQUE: f64 = 380.0;
/// Half the set's width: wide enough for every camera move in the film.
const HALF_WIDTH: f64 = 1500.0;
/// How far below its place each layer starts before it rises.
pub const BELOW: f64 = 620.0;

/// Which colour of the light a piece takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shade {
    Far,
    Mid,
    Near,
    Ground,
    Stone,
}

fn shade(tone: &Tone, shade: Shade) -> LinearRgba {
    use kinetic_core::Lerp;
    match shade {
        Shade::Far => tone.far,
        Shade::Mid => tone.far.lerp(&tone.near, 0.55),
        Shade::Near => tone.near,
        Shade::Ground => tone.ground,
        Shade::Stone => tone.near.lerp(&tone.far, 0.45),
    }
}

/// The set's parts that the film animates.
#[derive(Debug, Clone)]
pub struct Set {
    sky_dusk: Handle<Group>,
    stars: Vec<(Handle<Circle>, f64)>,
    pub sun: Handle<Group>,
    moon: Handle<Group>,
    /// The far skyline, the houses and wires, and Kin's roof: each rises into place.
    pub layers: [Handle<Group>; 3],
    /// Where distant kites fly: behind the houses, in front of the skyline. Unlike the
    /// rest of the set it is in scene units, y up, like every other kite.
    pub distant: Handle<Group>,
    pieces: Vec<(Handle<PathShape>, Shade)>,
    windows: Handle<Group>,
    panes: Vec<Handle<PathShape>>,
    pub wires: Vec<Handle<PathShape>>,
    bulbs: Handle<Group>,
    lamps: Vec<Handle<Circle>>,
}

impl Set {
    /// Cuts the set into `parent`, at dusk, with every layer waiting below its place.
    pub fn add(s: &mut Scene, parent: &Handle<Group>) -> Set {
        let c = Colors::new();
        let dusk = Tone::dusk();
        let root = s.add_to(parent, Group::new().scale_xy((1.0, -1.0)));
        let mut pieces = Vec::new();
        let mut rng = Lcg(7);

        // Two skies, so dusk can fade into night: gradients do not tween, opacity does.
        let sky = rect(-HALF_WIDTH, -1400.0, HALF_WIDTH, 420.0);
        s.add_to(
            &root,
            PathShape::new(path(&sky)).fill_gradient(Gradient::linear(
                (0.0, -900.0),
                (0.0, 160.0),
                [(0.0, hex(0x0a0f20)), (0.55, hex(0x1d2742)), (1.0, hex(0x36446e))],
            )),
        );
        let sky_dusk = s.add_to(&root, Group::new().opacity(0.0));
        s.add_to(
            &sky_dusk,
            PathShape::new(path(&sky)).fill_gradient(Gradient::linear(
                (0.0, -900.0),
                (0.0, 160.0),
                [(0.0, hex(0x231a33)), (0.55, dusk.sky), (1.0, hex(0xa3665a))],
            )),
        );
        let stars = (0..48)
            .map(|_| {
                let at = (rng.range(-1400.0, 1400.0), rng.range(-1250.0, -140.0));
                let star = s.add_to(
                    &root,
                    Circle::new(rng.range(1.0, 2.3)).fill(c.thread).at(at).opacity(0.0),
                );
                (star, rng.range(0.35, 0.9))
            })
            .collect();
        let moon = s.add_to(&root, Group::new().at((-560.0, -400.0)).opacity(0.0).glow(0.0, 26.0));
        s.add_to(&moon, Circle::new(36.0).fill(hex(0xe6e0cc)));
        let sun = s.add_to(&root, Group::new().at((MOSQUE, 40.0 + BELOW)).glow(0.0, 34.0));
        s.add_to(&sun, Circle::new(64.0).fill(dusk.disc));

        // The far skyline: blocks of the old city and the mosque with its domes and
        // minarets, as one silhouette.
        let far = s.add_to(&root, Group::new().at((0.0, BELOW)));
        let (_, far_pieces) = sheet(s, &far, c.shadow, |s, g, ink| {
            far_skyline()
                .iter()
                .map(|d| (fill(s, g, d, ink.paint(dusk.far)), Shade::Far))
                .collect::<Vec<_>>()
        });
        pieces.extend(far_pieces);
        let distant = s.add_to(&root, Group::new().scale_xy((1.0, -1.0)));

        // Houses closer in, with windows that light up at night, and the wires.
        let mid = s.add_to(&root, Group::new().at((0.0, BELOW)));
        let houses = houses(&mut rng);
        let (_, mid_pieces) = sheet(s, &mid, c.shadow, |s, g, ink| {
            houses
                .iter()
                .map(|h| (fill(s, g, &h.outline, ink.paint(shade(&dusk, Shade::Mid))), Shade::Mid))
                .collect::<Vec<_>>()
        });
        pieces.extend(mid_pieces);
        let windows = s.add_to(&mid, Group::new().glow(0.0, 12.0));
        let unlit = shade(&dusk, Shade::Near);
        let panes = houses
            .iter()
            .flat_map(|h| h.windows.iter())
            .map(|&(x, y)| fill(s, &windows, &rect(x, y, x + 13.0, y + 19.0), unlit))
            .collect();
        let wire_paths = [
            format!("M{},40 Q-200,150 {},18", -HALF_WIDTH, HALF_WIDTH),
            format!("M{},-12 Q300,118 {},62", -HALF_WIDTH, HALF_WIDTH),
        ];
        let wires = wire_paths
            .iter()
            .map(|d| {
                s.add_to(
                    &mid,
                    PathShape::new(path(d))
                        .fill(LinearRgba::TRANSPARENT)
                        .stroke(dusk.near, 1.8)
                        .trim(0.0, 0.0),
                )
            })
            .collect();
        // A string of bulbs hanging from the first wire.
        let bulbs = s.add_to(&mid, Group::new().glow(0.0, 9.0));
        let lamps = (1..18)
            .map(|k| {
                let u = 0.18 + 0.64 * f64::from(k) / 18.0;
                let p = quad(
                    DVec2::new(-HALF_WIDTH, 40.0),
                    DVec2::new(-200.0, 150.0),
                    DVec2::new(HALF_WIDTH, 18.0),
                    u,
                );
                s.add_to(&bulbs, Circle::new(3.6).fill(unlit).at((p.x, p.y + 5.0)))
            })
            .collect();

        // Kin's roof: the parapet behind them, a water tank, an aerial, and the floor.
        let near = s.add_to(&root, Group::new().at((0.0, BELOW)));
        let (_, near_pieces) = sheet(s, &near, c.shadow, |s, g, ink| {
            let mut add =
                |d: &str, which: Shade| (fill(s, g, d, ink.paint(shade(&dusk, which))), which);
            vec![
                add(&rect(-HALF_WIDTH, PARAPET, HALF_WIDTH, 700.0), Shade::Near),
                add(&rect(-HALF_WIDTH, PARAPET - 6.0, HALF_WIDTH, PARAPET + 4.0), Shade::Stone),
                add(&round_rect(470.0, 104.0, 128.0, 128.0, 10.0), Shade::Stone),
                add(&round_rect(462.0, 98.0, 144.0, 14.0, 5.0), Shade::Near),
                add(&rect(-HALF_WIDTH, FLOOR, HALF_WIDTH, 700.0), Shade::Ground),
            ]
        });
        pieces.extend(near_pieces);
        let aerial = [
            strip(s, &near, &[[-640.0, PARAPET], [-640.0, 30.0]], 3.0, dusk.near),
            strip(s, &near, &[[-668.0, 52.0], [-612.0, 52.0]], 2.5, dusk.near),
            strip(s, &near, &[[-660.0, 76.0], [-620.0, 76.0]], 2.5, dusk.near),
        ];
        pieces.extend(aerial.map(|h| (h, Shade::Near)));
        // Brick courses on the parapet: lines a shade darker than the wall.
        for y in [204.0, 218.0] {
            let course = strip(s, &near, &[[-HALF_WIDTH, y], [HALF_WIDTH, y]], 1.2, dusk.ground);
            pieces.push((course, Shade::Ground));
        }

        Set {
            sky_dusk,
            stars,
            sun,
            moon,
            layers: [far, mid, near],
            distant,
            pieces,
            windows,
            panes,
            wires,
            bulbs,
            lamps,
        }
    }

    /// The dusk sky fading in.
    pub fn sky_in(&self) -> Action {
        self.sky_dusk.fade_to(1.0)
    }

    /// The sun rising to sit behind the mosque's great dome, glowing.
    pub fn sun_up(&self) -> Action {
        Action::all([self.sun.move_to((MOSQUE, -30.0)), self.sun.glow_to(0.7)])
    }

    /// Layer `i` rising into its place.
    pub fn rise(&self, i: usize) -> Action {
        self.layers[i].move_to((0.0, 0.0))
    }

    /// Every piece taking the colour of `tone`, the sky turning to night, the sun setting
    /// behind the mosque and the moon coming out.
    pub fn nightfall(&self, tone: &Tone) -> Action {
        let mut actions: Vec<Action> =
            self.pieces.iter().map(|(piece, which)| piece.fill_to(shade(tone, *which))).collect();
        actions.extend(self.wires.iter().map(|w| w.stroke_to(tone.near)));
        actions.extend([
            self.sky_dusk.fade_to(0.0),
            self.sun.move_to((MOSQUE, 300.0)),
            self.sun.glow_to(0.0),
            self.moon.fade_to(1.0),
            self.moon.glow_to(0.6),
            self.moon.move_to((-560.0, -440.0)),
        ]);
        Action::all(actions)
    }

    /// The stars, one by one in a fixed order.
    pub fn stars(&self) -> Vec<Action> {
        self.stars.iter().map(|(star, brightness)| star.fade_to(*brightness)).collect()
    }

    /// The windows, one by one.
    pub fn windows(&self) -> (Action, Vec<Action>) {
        let lamp = hex(0xe9b866);
        let mut order: Vec<usize> = (0..self.panes.len()).collect();
        Lcg(31).shuffle(&mut order);
        let each = order.into_iter().map(|i| self.panes[i].fill_to(lamp)).collect();
        (self.windows.glow_to(0.9), each)
    }

    /// The string of bulbs, from left to right.
    pub fn bulbs(&self) -> (Action, Vec<Action>) {
        let lamp = hex(0xf2d08a);
        (self.bulbs.glow_to(1.1), self.lamps.iter().map(|b| b.fill_to(lamp)).collect())
    }

    /// The wires drawing themselves across the sky.
    pub fn wires_drawn(&self) -> Vec<Action> {
        self.wires.iter().map(|w| w.trim_to(0.0, 1.0)).collect()
    }
}

/// sRGB hex to linear light.
fn hex(rgb: u32) -> LinearRgba {
    LinearRgba::from_hex(rgb)
}

/// SVG path data for an axis-aligned rectangle between two corners.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("M{x0},{y0} H{x1} V{y1} H{x0} Z")
}

/// A point on a quadratic bezier.
fn quad(a: DVec2, c: DVec2, b: DVec2, u: f64) -> DVec2 {
    let v = 1.0 - u;
    v * v * a + 2.0 * v * u * c + u * u * b
}

/// An onion dome on a drum whose top edge is at `base`.
fn dome(cx: f64, base: f64, r: f64) -> String {
    format!(
        "M{},{base} C{},{} {},{} {cx},{} C{},{} {},{} {},{base} Z",
        cx - r,
        cx - 1.25 * r,
        base - 1.1 * r,
        cx - 0.3 * r,
        base - 1.5 * r,
        base - 1.95 * r,
        cx + 0.3 * r,
        base - 1.5 * r,
        cx + 1.25 * r,
        base - 1.1 * r,
        cx + r,
    )
}

/// The far skyline, as paths in one colour: the city's blocks, then the mosque.
fn far_skyline() -> Vec<String> {
    let steps = [
        (-1500.0, 110.0),
        (-1250.0, 110.0),
        (-1250.0, 80.0),
        (-1120.0, 80.0),
        (-1120.0, 120.0),
        (-980.0, 120.0),
        (-980.0, 70.0),
        (-860.0, 70.0),
        (-860.0, 100.0),
        (-700.0, 100.0),
        (-700.0, 60.0),
        (-600.0, 60.0),
        (-600.0, 95.0),
        (-430.0, 95.0),
        (-430.0, 75.0),
        (-300.0, 75.0),
        (-300.0, 115.0),
        (-150.0, 115.0),
        (-150.0, 85.0),
        (0.0, 85.0),
        (0.0, 105.0),
        (150.0, 105.0),
        (150.0, 130.0),
        (600.0, 130.0),
        (600.0, 90.0),
        (720.0, 90.0),
        (720.0, 120.0),
        (860.0, 120.0),
        (860.0, 75.0),
        (1000.0, 75.0),
        (1000.0, 105.0),
        (1150.0, 105.0),
        (1150.0, 85.0),
        (1500.0, 85.0),
    ];
    let mut blocks = format!("M{},700", -HALF_WIDTH);
    for (x, y) in steps {
        blocks.push_str(&format!(" L{x},{y}"));
    }
    blocks.push_str(&format!(" L{HALF_WIDTH},700 Z"));

    let m = MOSQUE;
    let mut paths = vec![
        blocks,
        rect(m - 180.0, 100.0, m + 180.0, 700.0),
        rect(m - 62.0, 52.0, m + 62.0, 700.0),
        dome(m, 60.0, 60.0),
        dome(m - 116.0, 102.0, 34.0),
        dome(m + 116.0, 102.0, 34.0),
    ];
    for x in [m - 220.0, m + 220.0] {
        paths.push(rect(x - 9.0, -104.0, x + 9.0, 700.0));
        paths.push(rect(x - 15.0, -20.0, x + 15.0, -13.0));
        paths.push(rect(x - 14.0, -74.0, x + 14.0, -68.0));
        paths.push(dome(x, -104.0, 13.0));
    }
    // Finials on the domes and minarets.
    for (x, top) in [(m, 60.0 - 117.0), (m - 116.0, 102.0 - 66.3), (m + 116.0, 102.0 - 66.3)] {
        paths.push(rect(x - 1.5, top - 14.0, x + 1.5, top + 2.0));
    }
    for x in [m - 220.0, m + 220.0] {
        paths.push(rect(x - 1.2, -104.0 - 25.4 - 10.0, x + 1.2, -104.0 - 24.0));
    }
    paths.push(ellipse(m, 60.0 - 117.0 - 16.0, 3.0, 3.0));
    paths
}

/// One house in the middle distance: its outline and where its windows are.
struct House {
    outline: String,
    windows: Vec<(f64, f64)>,
}

/// A row of houses across the set, with flat roofs at different heights.
fn houses(rng: &mut Lcg) -> Vec<House> {
    let mut houses = Vec::new();
    let mut x = -HALF_WIDTH;
    while x < HALF_WIDTH {
        let width = rng.range(110.0, 210.0);
        let top = rng.range(96.0, 152.0);
        let mut outline = rect(x, top, x + width + 2.0, 700.0);
        // Some roofs carry a small tank or a stair hut.
        if rng.next() < 0.45 {
            let hut = x + rng.range(10.0, width - 50.0);
            outline.push(' ');
            outline.push_str(&rect(hut, top - 22.0, hut + 38.0, top + 1.0));
        }
        let count = (width / 52.0).floor() as usize;
        let windows = (0..count)
            .filter(|_| rng.next() < 0.8)
            .map(|k| (x + 18.0 + k as f64 * 48.0, top + 16.0))
            .collect();
        houses.push(House { outline, windows });
        x += width;
    }
    houses
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::{PathData, Shape};

    #[test]
    fn every_set_path_is_valid() {
        for d in far_skyline() {
            assert!(PathData::from_svg(&d).is_ok(), "{d}");
        }
        for house in houses(&mut Lcg(7)) {
            assert!(PathData::from_svg(&house.outline).is_ok(), "{}", house.outline);
        }
    }

    #[test]
    fn houses_cover_the_whole_width() {
        let houses = houses(&mut Lcg(7));
        assert!(houses.len() > 10);
        let windows: usize = houses.iter().map(|h| h.windows.len()).sum();
        assert!(windows > 20, "{windows} windows");
    }

    #[test]
    fn layers_start_below_and_rise_to_their_place() {
        let mut s = Scene::new();
        let world = s.add(Group::new());
        let set = Set::add(&mut s, &world);
        for i in 0..3 {
            s.play(set.rise(i), 1.0);
        }
        let tl = s.build();
        for layer in set.layers {
            let id = layer.id().0 as usize;
            assert_eq!(tl.evaluate(0.0).nodes[id].props.position, DVec2::new(0.0, BELOW));
            assert_eq!(tl.evaluate(3.0).nodes[id].props.position, DVec2::ZERO);
        }
        // Two skies, each a path filled with a gradient.
        let skies = tl
            .nodes
            .iter()
            .filter(|n| matches!(n.shape, Shape::Path(_)) && n.initial.gradient.is_some());
        assert_eq!(skies.count(), 2);
    }
}
