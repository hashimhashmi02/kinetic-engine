//! Paper. Every piece of Kin is a sheet that casts a soft shadow on the sheets beneath it;
//! there are no outlines, and edges come from those shadows.
//!
//! Shapes are cut from SVG path data, copied from the design sheet as written. They are
//! placed inside a group scaled by (1, -1), so the design's y-down coordinates need no
//! conversion.

use kinetic_core::{Circle, DVec2, Group, Handle, LinearRgba, PathData, PathShape, Scene};

/// How far a sheet's shadow falls, in Kin's units, y down as in the design.
pub const SHADOW_OFFSET: DVec2 = DVec2::new(1.2, 2.6);
/// How soft the shadow is: a blur's standard deviation in Kin's units.
pub const SHADOW_SOFTNESS: f64 = 2.0;
/// How dark the shadow is.
pub const SHADOW_OPACITY: f64 = 0.5;

/// What a sheet is being cut as: itself in colour, or its own shadow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    shadow: Option<LinearRgba>,
}

impl Ink {
    /// The sheet itself.
    pub const COLOR: Ink = Ink { shadow: None };

    /// The sheet's shadow, cast in `color`.
    pub fn shadow(color: LinearRgba) -> Ink {
        Ink { shadow: Some(color) }
    }

    /// The colour to cut a piece in: `color` for the sheet, the shadow colour otherwise.
    pub fn paint(self, color: LinearRgba) -> LinearRgba {
        self.shadow.unwrap_or(color)
    }

    /// Whether this is the shadow pass, which can skip detail drawn inside the sheet.
    pub fn is_shadow(self) -> bool {
        self.shadow.is_some()
    }
}

/// Cuts one sheet into `parent`: first its shadow (offset, blurred and dark, in a group of
/// its own), then the sheet in colour. `cut` adds the pieces to the group it is given and
/// runs once for each pass; what it returns comes back as (shadow, colour).
pub fn sheet<T>(
    s: &mut Scene,
    parent: &Handle<Group>,
    shadow: LinearRgba,
    mut cut: impl FnMut(&mut Scene, &Handle<Group>, Ink) -> T,
) -> (T, T) {
    let shade = s.add_to(
        parent,
        Group::new().at(SHADOW_OFFSET).blur(SHADOW_SOFTNESS).opacity(SHADOW_OPACITY),
    );
    let under = cut(s, &shade, Ink::shadow(shadow));
    let over = cut(s, parent, Ink::COLOR);
    (under, over)
}

/// SVG path data from the design sheet. The data is fixed and every path Kin uses is
/// checked by a test, so a typo shows up there; here it would draw nothing.
pub fn path(d: &str) -> PathData {
    PathData::from_svg(d).unwrap_or_default()
}

/// A filled piece.
pub fn fill(
    s: &mut Scene,
    parent: &Handle<Group>,
    d: &str,
    color: LinearRgba,
) -> Handle<PathShape> {
    s.add_to(parent, PathShape::new(path(d)).fill(color))
}

/// A line of `width`, with round ends and corners.
pub fn line(
    s: &mut Scene,
    parent: &Handle<Group>,
    d: &str,
    width: f64,
    color: LinearRgba,
) -> Handle<PathShape> {
    s.add_to(parent, PathShape::new(path(d)).fill(LinearRgba::TRANSPARENT).stroke(color, width))
}

/// A strip of paper of `width` through `points`, with round ends and corners.
pub fn strip(
    s: &mut Scene,
    parent: &Handle<Group>,
    points: &[[f64; 2]],
    width: f64,
    color: LinearRgba,
) -> Handle<PathShape> {
    let mut d = PathData::new();
    for (i, &[x, y]) in points.iter().enumerate() {
        d = if i == 0 { d.move_to((x, y)) } else { d.line_to((x, y)) };
    }
    s.add_to(parent, PathShape::new(d).fill(LinearRgba::TRANSPARENT).stroke(color, width))
}

/// A filled circle.
pub fn dot(
    s: &mut Scene,
    parent: &Handle<Group>,
    centre: [f64; 2],
    radius: f64,
    color: LinearRgba,
) -> Handle<Circle> {
    s.add_to(parent, Circle::new(radius).fill(color).at((centre[0], centre[1])))
}

/// SVG path data for an ellipse, as the design sheet draws one.
pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> String {
    format!(
        "M{},{cy} A{rx},{ry} 0 1 0 {},{cy} A{rx},{ry} 0 1 0 {},{cy} Z",
        cx - rx,
        cx + rx,
        cx - rx
    )
}

/// SVG path data for a rectangle with quarter-curve corners, as the design sheet draws one.
pub fn round_rect(x: f64, y: f64, w: f64, h: f64, r: f64) -> String {
    let (x1, y1) = (x + w, y + h);
    format!(
        "M{},{y} H{} Q{x1},{y} {x1},{} V{} Q{x1},{y1} {},{y1} H{} Q{x},{y1} {x},{} V{} Q{x},{y} {},{y} Z",
        x + r,
        x1 - r,
        y + r,
        y1 - r,
        x1 - r,
        x + r,
        y1 - r,
        y + r,
        x + r,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::Shape;

    #[test]
    fn a_sheet_is_its_shadow_then_itself() {
        let mut s = Scene::new();
        let parent = s.add(Group::new());
        let c = LinearRgba::from_hex(0x336699);
        let (under, over) =
            sheet(&mut s, &parent, kinetic_core::color::palette::BLACK, |s, g, ink| {
                fill(s, g, "M0,0 L10,0 L10,10 Z", ink.paint(c))
            });
        let tl = s.build();
        let (under, over) = (&tl.nodes[under.id().0 as usize], &tl.nodes[over.id().0 as usize]);
        assert_eq!(under.initial.fill, kinetic_core::color::palette::BLACK);
        assert_eq!(over.initial.fill, c);
        // The shadow sits in an offset, blurred, half-dark group; the sheet in the parent.
        let shade = &tl.nodes[under.parent.map_or(0, |p| p.0 as usize)];
        assert_eq!(shade.initial.position, SHADOW_OFFSET);
        assert_eq!(shade.initial.blur, SHADOW_SOFTNESS);
        assert_eq!(shade.initial.opacity, SHADOW_OPACITY);
        assert_eq!(over.parent, Some(parent.id()));
    }

    #[test]
    fn ellipses_and_round_rects_are_valid_path_data() {
        for d in [ellipse(1.0, 2.0, 8.0, 10.0), round_rect(-7.0, -12.0, 14.0, 24.0, 3.0)] {
            assert!(PathData::from_svg(&d).is_ok(), "{d}");
        }
        let oval = Shape::Path(path(&ellipse(0.0, 0.0, 8.0, 4.0))).to_path().flatten(0.01);
        let widest = oval[0].points.iter().map(|p| p.x.abs()).fold(0.0, f64::max);
        let tallest = oval[0].points.iter().map(|p| p.y.abs()).fold(0.0, f64::max);
        assert!((widest - 8.0).abs() < 1e-6 && (tallest - 4.0).abs() < 1e-3);
    }

    #[test]
    fn strips_are_open_lines_with_no_fill() {
        let mut s = Scene::new();
        let parent = s.add(Group::new());
        let piece = strip(
            &mut s,
            &parent,
            &[[0.0, 0.0], [0.0, 10.0], [5.0, 12.0]],
            4.0,
            kinetic_core::color::palette::WHITE,
        );
        let tl = s.build();
        let node = &tl.nodes[piece.id().0 as usize];
        assert_eq!(node.initial.fill, LinearRgba::TRANSPARENT);
        assert_eq!(node.initial.stroke_width, 4.0);
        assert!(!node.shape.to_path().flatten(0.1)[0].closed);
    }
}
