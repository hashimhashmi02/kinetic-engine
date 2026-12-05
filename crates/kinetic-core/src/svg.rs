//! Reading SVG path data, the `d` attribute of a `<path>`, into a [`PathData`].

use std::f64::consts::{FRAC_PI_2, TAU};
use std::fmt;

use glam::DVec2;

use crate::path::PathData;

/// Why SVG path data could not be read: what was wrong, and the byte offset where reading
/// stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SvgPathError {
    /// The byte offset where reading stopped.
    pub offset: usize,
    /// What was wrong there.
    pub reason: &'static str,
}

impl fmt::Display for SvgPathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "SVG path data: {} at byte {}", self.reason, self.offset)
    }
}

impl std::error::Error for SvgPathError {}

impl PathData {
    /// Reads SVG path data, as written in the `d` attribute of a `<path>`:
    ///
    /// ```
    /// use kinetic_core::{PathData, PathEl, DVec2};
    ///
    /// let path = PathData::from_svg("M0,0 L10,0 q5,5 0,10 Z").unwrap();
    /// assert_eq!(path.els[2], PathEl::QuadTo(DVec2::new(15.0, 5.0), DVec2::new(10.0, 10.0)));
    /// ```
    ///
    /// Every command is understood, absolute and relative: `M L H V C S Q T A Z`. Arcs
    /// become cubic beziers. Coordinates are kept as written, and SVG's y axis points
    /// down while Kinetic's points up, so a drawing copied from SVG appears upside down
    /// unless it is flipped with [`PathData::map`] or placed in a group scaled by (1, -1).
    pub fn from_svg(d: &str) -> Result<PathData, SvgPathError> {
        Parser { s: d.as_bytes(), i: 0, ..Parser::default() }.run()
    }
}

#[derive(Default)]
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    path: PathData,
    pen: DVec2,
    start: DVec2,
    /// Second control point of the previous command, if it was a cubic (`C` or `S`).
    last_cubic: Option<DVec2>,
    /// Control point of the previous command, if it was a quadratic (`Q` or `T`).
    last_quad: Option<DVec2>,
}

impl Parser<'_> {
    fn run(mut self) -> Result<PathData, SvgPathError> {
        let mut command: Option<u8> = None;
        loop {
            self.skip_separators();
            let Some(&c) = self.s.get(self.i) else { break };
            if c.is_ascii_alphabetic() {
                self.i += 1;
                if command.is_none() && !matches!(c, b'M' | b'm') {
                    return Err(self.error("path data must start with a move"));
                }
                command = Some(c);
                if matches!(c, b'Z' | b'z') {
                    self.path = std::mem::take(&mut self.path).close();
                    self.pen = self.start;
                    (self.last_cubic, self.last_quad) = (None, None);
                    continue;
                }
            }
            let next = match command {
                None => return Err(self.error("path data must start with a command")),
                Some(b'Z' | b'z') => return Err(self.error("numbers after a close")),
                Some(c) => self.segment(c)?,
            };
            // After a move, further coordinate pairs are lines.
            command = Some(next);
        }
        Ok(self.path)
    }

    /// Reads one segment's arguments for `command` and draws it. Returns the command that
    /// repeated arguments continue with.
    fn segment(&mut self, command: u8) -> Result<u8, SvgPathError> {
        let relative = command.is_ascii_lowercase();
        let origin = if relative { self.pen } else { DVec2::ZERO };
        let (mut cubic, mut quad) = (None, None);
        let mut next = command;
        let path = std::mem::take(&mut self.path);
        self.path = match command.to_ascii_uppercase() {
            b'M' => {
                let p = origin + self.point()?;
                self.start = p;
                self.pen = p;
                next = if relative { b'l' } else { b'L' };
                path.move_to(p)
            }
            b'L' => {
                self.pen = origin + self.point()?;
                path.line_to(self.pen)
            }
            b'H' => {
                let x = self.number()?;
                self.pen.x = if relative { self.pen.x + x } else { x };
                path.line_to(self.pen)
            }
            b'V' => {
                let y = self.number()?;
                self.pen.y = if relative { self.pen.y + y } else { y };
                path.line_to(self.pen)
            }
            b'C' => {
                let (c1, c2, p) =
                    (origin + self.point()?, origin + self.point()?, origin + self.point()?);
                (cubic, self.pen) = (Some(c2), p);
                path.cubic_to(c1, c2, p)
            }
            b'S' => {
                let c1 = self.last_cubic.map_or(self.pen, |c| 2.0 * self.pen - c);
                let (c2, p) = (origin + self.point()?, origin + self.point()?);
                (cubic, self.pen) = (Some(c2), p);
                path.cubic_to(c1, c2, p)
            }
            b'Q' => {
                let (c, p) = (origin + self.point()?, origin + self.point()?);
                (quad, self.pen) = (Some(c), p);
                path.quad_to(c, p)
            }
            b'T' => {
                let c = self.last_quad.map_or(self.pen, |c| 2.0 * self.pen - c);
                let p = origin + self.point()?;
                (quad, self.pen) = (Some(c), p);
                path.quad_to(c, p)
            }
            b'A' => {
                let radii = DVec2::new(self.number()?, self.number()?);
                let rotation = self.number()?.to_radians();
                let (large, sweep) = (self.flag()?, self.flag()?);
                let p = origin + self.point()?;
                let from = self.pen;
                self.pen = p;
                arc(path, from, radii, rotation, large, sweep, p)
            }
            _ => {
                self.path = path;
                return Err(self.error("unknown command"));
            }
        };
        (self.last_cubic, self.last_quad) = (cubic, quad);
        Ok(next)
    }

    fn error(&self, reason: &'static str) -> SvgPathError {
        SvgPathError { offset: self.i, reason }
    }

    fn skip_separators(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace() || *c == b',') {
            self.i += 1;
        }
    }

    fn point(&mut self) -> Result<DVec2, SvgPathError> {
        Ok(DVec2::new(self.number()?, self.number()?))
    }

    /// An arc flag: a single `0` or `1`, which may run straight into what follows.
    fn flag(&mut self) -> Result<bool, SvgPathError> {
        self.skip_separators();
        let flag = match self.s.get(self.i) {
            Some(b'0') => false,
            Some(b'1') => true,
            _ => return Err(self.error("expected an arc flag")),
        };
        self.i += 1;
        Ok(flag)
    }

    /// A number such as `-12`, `.5` or `1e-3`. Numbers may run together where the next
    /// one starts with a sign or a second decimal point, as in `10-5.5.5`.
    fn number(&mut self) -> Result<f64, SvgPathError> {
        self.skip_separators();
        let begin = self.i;
        let digits = |p: &mut Self| {
            let from = p.i;
            while p.s.get(p.i).is_some_and(u8::is_ascii_digit) {
                p.i += 1;
            }
            p.i > from
        };
        if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
            self.i += 1;
        }
        let mut any = digits(self);
        if self.s.get(self.i) == Some(&b'.') {
            self.i += 1;
            any |= digits(self);
        }
        if !any {
            self.i = begin;
            return Err(self.error("expected a number"));
        }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            let mark = self.i;
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !digits(self) {
                self.i = mark;
            }
        }
        // The bytes are ASCII digits, signs, a point and an exponent, so they are valid
        // UTF-8 and a valid float.
        std::str::from_utf8(&self.s[begin..self.i])
            .ok()
            .and_then(|text| text.parse().ok())
            .ok_or_else(|| self.error("expected a number"))
    }
}

/// Appends an SVG elliptical arc from `from` to `to` as cubic beziers, following the
/// conversion in the SVG specification (appendix B.2.4).
fn arc(
    path: PathData,
    from: DVec2,
    radii: DVec2,
    rotation: f64,
    large: bool,
    sweep: bool,
    to: DVec2,
) -> PathData {
    if from == to {
        return path;
    }
    let mut r = radii.abs();
    if r.x == 0.0 || r.y == 0.0 {
        return path.line_to(to);
    }
    let (sin, cos) = rotation.sin_cos();
    let unrotate = |v: DVec2| DVec2::new(cos * v.x + sin * v.y, -sin * v.x + cos * v.y);
    let rotate = |v: DVec2| DVec2::new(cos * v.x - sin * v.y, sin * v.x + cos * v.y);

    let p = unrotate((from - to) / 2.0);
    // Radii too small to reach are scaled up until they just do.
    let lambda = (p.x / r.x).powi(2) + (p.y / r.y).powi(2);
    if lambda > 1.0 {
        r *= lambda.sqrt();
    }
    let num = (r.x * r.y).powi(2) - (r.x * p.y).powi(2) - (r.y * p.x).powi(2);
    let den = (r.x * p.y).powi(2) + (r.y * p.x).powi(2);
    let sign = if large == sweep { -1.0 } else { 1.0 };
    let k = sign * (num / den).max(0.0).sqrt();
    let centre_p = DVec2::new(k * r.x * p.y / r.y, -k * r.y * p.x / r.x);
    let centre = rotate(centre_p) + (from + to) / 2.0;

    let angle = |u: DVec2, v: DVec2| u.perp_dot(v).atan2(u.dot(v));
    let start = (p - centre_p) / r;
    let end = (-p - centre_p) / r;
    let theta = angle(DVec2::X, start);
    let mut delta = angle(start, end);
    if !sweep && delta > 0.0 {
        delta -= TAU;
    } else if sweep && delta < 0.0 {
        delta += TAU;
    }

    // At most a quarter turn per cubic keeps each within 0.03% of the true ellipse.
    let n = (delta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let step = delta / n as f64;
    let t = 4.0 / 3.0 * (step / 4.0).tan();
    let on_ellipse = |v: DVec2| rotate(v * r) + centre;
    let mut path = path;
    for k in 0..n {
        let a = theta + step * k as f64;
        let b = a + step;
        let (pa, pb) = (DVec2::from_angle(a), DVec2::from_angle(b));
        let c1 = pa + t * pa.perp();
        let c2 = pb - t * pb.perp();
        let end = if k + 1 == n { to } else { on_ellipse(pb) };
        path = path.cubic_to(on_ellipse(c1), on_ellipse(c2), end);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::PathEl;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn end(path: &PathData) -> DVec2 {
        match path.els.last() {
            Some(PathEl::MoveTo(p) | PathEl::LineTo(p) | PathEl::QuadTo(_, p)) => *p,
            Some(PathEl::CubicTo(_, _, p)) => *p,
            _ => panic!("path ends without a point"),
        }
    }

    #[test]
    fn reads_absolute_commands() {
        let path = PathData::from_svg("M1,2 L3,4 C5,6 7,8 9,10 Q11,12 13,14 Z").unwrap();
        assert_eq!(
            path.els,
            vec![
                PathEl::MoveTo(v(1.0, 2.0)),
                PathEl::LineTo(v(3.0, 4.0)),
                PathEl::CubicTo(v(5.0, 6.0), v(7.0, 8.0), v(9.0, 10.0)),
                PathEl::QuadTo(v(11.0, 12.0), v(13.0, 14.0)),
                PathEl::Close,
            ]
        );
    }

    #[test]
    fn relative_commands_match_their_absolute_forms() {
        let rel = PathData::from_svg("m10 10 l5 0 h5 v5 c1 1 2 2 3 3 q1 0 2 2 z").unwrap();
        let abs =
            PathData::from_svg("M10 10 L15 10 H20 V15 C21 16 22 17 23 18 Q24 18 25 20 Z").unwrap();
        assert_eq!(rel, abs);
    }

    #[test]
    fn coordinates_after_a_move_are_lines() {
        let path = PathData::from_svg("M0 0 10 0 10 10 m5 5 1 1").unwrap();
        assert_eq!(path.els[1], PathEl::LineTo(v(10.0, 0.0)));
        assert_eq!(path.els[2], PathEl::LineTo(v(10.0, 10.0)));
        assert_eq!(path.els[3], PathEl::MoveTo(v(15.0, 15.0)));
        assert_eq!(path.els[4], PathEl::LineTo(v(16.0, 16.0)));
    }

    #[test]
    fn smooth_curves_reflect_the_previous_control_point() {
        let cubic = PathData::from_svg("M0 0 C0 10 10 10 10 0 S20 -10 20 0").unwrap();
        assert_eq!(cubic.els[2], PathEl::CubicTo(v(10.0, -10.0), v(20.0, -10.0), v(20.0, 0.0)));
        let quad = PathData::from_svg("M0 0 Q5 10 10 0 T20 0").unwrap();
        assert_eq!(quad.els[2], PathEl::QuadTo(v(15.0, -10.0), v(20.0, 0.0)));
        // With no curve before it, the reflected point is the pen.
        let lone = PathData::from_svg("M0 0 L5 5 S10 10 15 5").unwrap();
        assert_eq!(lone.els[2], PathEl::CubicTo(v(5.0, 5.0), v(10.0, 10.0), v(15.0, 5.0)));
    }

    #[test]
    fn numbers_may_run_together() {
        let path = PathData::from_svg("M10-5.5L.5.5l1e1-2E0").unwrap();
        assert_eq!(path.els[0], PathEl::MoveTo(v(10.0, -5.5)));
        assert_eq!(path.els[1], PathEl::LineTo(v(0.5, 0.5)));
        assert_eq!(path.els[2], PathEl::LineTo(v(10.5, -1.5)));
    }

    #[test]
    fn arcs_lie_on_their_circle() {
        let circle = PathData::from_svg("M-10 0 A10 10 0 1 0 10 0 A10 10 0 1 0 -10 0 Z").unwrap();
        let points = &circle.flatten(0.01)[0].points;
        assert!(points.len() > 16);
        for p in points {
            assert!((p.length() - 10.0).abs() < 0.01, "{p} is off the circle");
        }
    }

    #[test]
    fn arc_flags_pick_the_side_and_the_size() {
        // A half circle from (0,0) to (20,0): the sweep flag decides whether it bulges up
        // or down.
        let up = PathData::from_svg("M0 0 A10 10 0 0 1 20 0").unwrap();
        let down = PathData::from_svg("M0 0 A10 10 0 0 0 20 0").unwrap();
        let lowest =
            |p: &PathData| p.flatten(0.01)[0].points.iter().map(|q| q.y).fold(0.0, f64::min);
        let highest =
            |p: &PathData| p.flatten(0.01)[0].points.iter().map(|q| q.y).fold(0.0, f64::max);
        assert!((lowest(&up) + 10.0).abs() < 0.01 && highest(&up) < 1e-9);
        assert!((highest(&down) - 10.0).abs() < 0.01 && lowest(&down) > -1e-9);
    }

    #[test]
    fn arcs_too_small_to_reach_are_scaled_up() {
        let path = PathData::from_svg("M0 0 A1 1 0 0 1 20 0").unwrap();
        assert_eq!(end(&path), v(20.0, 0.0));
        let points = &path.flatten(0.01)[0].points;
        assert!(points.iter().all(|p| (p.distance(v(10.0, 0.0)) - 10.0).abs() < 0.01));
    }

    #[test]
    fn arc_flags_need_no_separators() {
        let path = PathData::from_svg("M0,0 a5,5 0 1018,0").unwrap();
        assert_eq!(end(&path), v(18.0, 0.0));
    }

    #[test]
    fn degenerate_arcs_become_lines_or_nothing() {
        let flat = PathData::from_svg("M0 0 A0 5 0 0 1 10 0").unwrap();
        assert_eq!(flat.els[1], PathEl::LineTo(v(10.0, 0.0)));
        let still = PathData::from_svg("M3 3 A5 5 0 0 1 3 3").unwrap();
        assert_eq!(still.els.len(), 1);
    }

    #[test]
    fn rejects_malformed_data_with_its_position() {
        let err = |d: &str| PathData::from_svg(d).unwrap_err();
        assert_eq!(err("L1,2").reason, "path data must start with a move");
        assert_eq!(err("10 10").reason, "path data must start with a command");
        assert_eq!(err("M1").reason, "expected a number");
        assert_eq!(err("M1").offset, 2);
        assert_eq!(err("M0,0 X1").reason, "unknown command");
        assert_eq!(err("M0,0 Z 5").reason, "numbers after a close");
        assert_eq!(err("M0,0 A5,5 0 2 0 1,1").reason, "expected an arc flag");
        assert!(err("M0,0 L").to_string().contains("at byte 6"));
    }

    #[test]
    fn empty_data_is_an_empty_path() {
        assert_eq!(PathData::from_svg("  ").unwrap(), PathData::new());
    }
}
