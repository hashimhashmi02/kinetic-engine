//! Props: the kite, in Kin's red or in other colours for the kites of other roofs.

use kinetic_core::{Group, Handle, LinearRgba, Scene};

use crate::palette::Colors;
use crate::paper::{fill, line, sheet, strip};

/// The colours a kite is cut from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KiteColors {
    /// The sail.
    pub sail: LinearRgba,
    /// The folded half of the sail, a shade darker.
    pub fold: LinearRgba,
    /// The spine and the bowed spar.
    pub spar: LinearRgba,
    /// The paper tail.
    pub tail: LinearRgba,
}

impl KiteColors {
    /// Kin's kite: the one saturated colour in any frame.
    pub fn red(c: &Colors) -> Self {
        Self { sail: c.accent, fold: c.accent_deep, spar: c.bone, tail: c.bone }
    }
}

/// Cuts a diamond kite into `parent`, centred on its origin: the sail with its darker fold,
/// a spine and a bowed spar on top, and a paper tail below if `tail` is set. Sizes are half
/// the kite's width and height in the parent's units, y down as in the design sheet.
pub fn kite(
    s: &mut Scene,
    parent: &Handle<Group>,
    half_width: f64,
    half_height: f64,
    tail: bool,
    colors: &KiteColors,
    shadow: LinearRgba,
) {
    let (hw, hh) = (half_width, half_height);
    let top = [0.0, -hh];
    let right = [hw, -hh * 0.12];
    let bottom = [0.0, hh];
    let left = [-hw, -hh * 0.12];
    let p = |q: [f64; 2]| format!("{},{}", q[0], q[1]);
    if tail {
        let d =
            format!("M{},{} L0,{} L{},{} Z", -hw * 0.2, hh * 0.78, hh * 1.26, hw * 0.2, hh * 0.78);
        sheet(s, parent, shadow, |s, g, ink| fill(s, g, &d, ink.paint(colors.tail)));
    }
    let sail = format!("M{} L{} L{} L{} Z", p(top), p(right), p(bottom), p(left));
    let fold = format!("M{} L{} L{} Z", p(top), p(right), p(bottom));
    sheet(s, parent, shadow, |s, g, ink| {
        fill(s, g, &sail, ink.paint(colors.sail));
        if !ink.is_shadow() {
            fill(s, g, &fold, colors.fold);
        }
    });
    let bow = format!("M{} Q0,{} {}", p(left), -hh * 0.86, p(right));
    sheet(s, parent, shadow, |s, g, ink| {
        strip(s, g, &[top, bottom], 2.4, ink.paint(colors.spar));
        line(s, g, &bow, 2.4, ink.paint(colors.spar));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::Shape;

    #[test]
    fn a_kite_is_three_sheets_and_a_tail() {
        let c = Colors::new();
        let count = |tail: bool| {
            let mut s = Scene::new();
            let g = s.add(Group::new());
            kite(&mut s, &g, 42.0, 48.0, tail, &KiteColors::red(&c), c.shadow);
            s.build().nodes.len()
        };
        // Each sheet is a shadow group with its shadow pieces, then the pieces in colour:
        // tail 1 + 1 + 1, sail 1 + 1 + 2 (the fold has no shadow of its own), spars 1 + 2 + 2.
        assert_eq!(count(false), 1 + 4 + 5);
        assert_eq!(count(true), 1 + 3 + 4 + 5);
    }

    #[test]
    fn the_sail_spans_the_requested_size() {
        let c = Colors::new();
        let mut s = Scene::new();
        let g = s.add(Group::new());
        kite(&mut s, &g, 42.0, 48.0, false, &KiteColors::red(&c), c.shadow);
        let tl = s.build();
        let sail = tl.nodes.iter().find(|n| n.initial.fill == c.accent).map(|n| &n.shape);
        let Some(Shape::Path(path)) = sail else { panic!("the kite has a red sail") };
        let points = &path.flatten(0.1)[0].points;
        let span = |f: fn(&kinetic_core::DVec2) -> f64| {
            let v: Vec<f64> = points.iter().map(f).collect();
            v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min)
        };
        assert_eq!(span(|p| p.x), 84.0);
        assert_eq!(span(|p| p.y), 96.0);
    }
}
