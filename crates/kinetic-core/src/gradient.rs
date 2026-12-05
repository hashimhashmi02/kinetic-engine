//! Gradient fills: colour that changes across a node, along a line or out from a point.

use glam::DVec2;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::color::LinearRgba;

/// Most colour stops a gradient holds.
pub const MAX_STOPS: usize = 8;

/// The shape of a gradient, in the node's own space (before its transform), so the
/// gradient moves, scales and turns with the node.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum GradientKind {
    /// From the first stop at `from` to the last at `to`, constant across.
    Linear {
        /// Where the first stop sits.
        from: DVec2,
        /// Where the last stop sits.
        to: DVec2,
    },
    /// From the first stop at `center` to the last on the circle of `radius`.
    Radial {
        /// Where the first stop sits.
        center: DVec2,
        /// How far out the last stop sits.
        radius: f64,
    },
}

/// One colour at one place along a gradient.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GradientStop {
    /// Where, from 0 (start) to 1 (end).
    pub offset: f64,
    /// The colour there.
    pub color: LinearRgba,
}

/// A gradient fill: up to [`MAX_STOPS`] colours, blended in linear light with
/// premultiplied alpha, so fading to transparent never darkens. Beyond its ends it holds
/// the first and last colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gradient {
    /// Linear or radial, and where it runs.
    pub kind: GradientKind,
    stops: [GradientStop; MAX_STOPS],
    count: usize,
}

impl Gradient {
    /// A gradient of `kind` through `stops`, each an offset from 0 to 1 and a colour.
    /// Stops are sorted by offset and clamped to [0, 1]; beyond [`MAX_STOPS`] they are
    /// dropped. With no stops the gradient is transparent.
    pub fn new(kind: GradientKind, stops: impl IntoIterator<Item = (f64, LinearRgba)>) -> Self {
        let mut list: Vec<GradientStop> = stops
            .into_iter()
            .take(MAX_STOPS)
            .map(|(offset, color)| GradientStop { offset: offset.clamp(0.0, 1.0), color })
            .collect();
        list.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        let unused = GradientStop { offset: 0.0, color: LinearRgba::TRANSPARENT };
        let mut out = [unused; MAX_STOPS];
        out[..list.len()].copy_from_slice(&list);
        Self { kind, stops: out, count: list.len() }
    }

    /// A linear gradient from `from` to `to`, in the node's own scene units.
    pub fn linear(
        from: impl Into<DVec2>,
        to: impl Into<DVec2>,
        stops: impl IntoIterator<Item = (f64, LinearRgba)>,
    ) -> Self {
        Self::new(GradientKind::Linear { from: from.into(), to: to.into() }, stops)
    }

    /// A radial gradient out from `center` to `radius`, in the node's own scene units.
    pub fn radial(
        center: impl Into<DVec2>,
        radius: f64,
        stops: impl IntoIterator<Item = (f64, LinearRgba)>,
    ) -> Self {
        Self::new(GradientKind::Radial { center: center.into(), radius }, stops)
    }

    /// The colour stops, by offset.
    pub fn stops(&self) -> &[GradientStop] {
        &self.stops[..self.count]
    }

    /// The colour at `t` along the gradient (0 at its start, 1 at its end), blended as the
    /// renderer blends it.
    pub fn color_at(&self, t: f64) -> LinearRgba {
        let stops = self.stops();
        let (Some(first), Some(last)) = (stops.first(), stops.last()) else {
            return LinearRgba::TRANSPARENT;
        };
        if t <= first.offset {
            return first.color;
        }
        for pair in stops.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if t <= b.offset {
                let span = b.offset - a.offset;
                let f = if span > 0.0 { ((t - a.offset) / span) as f32 } else { 1.0 };
                let (x, y) = (a.color.to_array(), b.color.to_array());
                let mix = |i: usize| x[i] + (y[i] - x[i]) * f;
                return LinearRgba { r: mix(0), g: mix(1), b: mix(2), a: mix(3) };
            }
        }
        last.color
    }
}

/// On the wire, only the stops in use.
#[derive(Serialize, Deserialize)]
struct Wire {
    kind: GradientKind,
    stops: Vec<GradientStop>,
}

impl Serialize for Gradient {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Wire { kind: self.kind, stops: self.stops().to_vec() }.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Gradient {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let wire = Wire::deserialize(deserializer)?;
        Ok(Self::new(wire.kind, wire.stops.into_iter().map(|s| (s.offset, s.color))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::palette;

    #[test]
    fn stops_are_sorted_clamped_and_capped() {
        let g = Gradient::linear(
            (0.0, 0.0),
            (1.0, 0.0),
            [(0.9, palette::blue()), (-1.0, palette::red()), (0.5, palette::WHITE)],
        );
        let offsets: Vec<f64> = g.stops().iter().map(|s| s.offset).collect();
        assert_eq!(offsets, [0.0, 0.5, 0.9]);
        let many = Gradient::radial(
            (0.0, 0.0),
            1.0,
            (0..20).map(|i| (f64::from(i) / 20.0, palette::WHITE)),
        );
        assert_eq!(many.stops().len(), MAX_STOPS);
    }

    #[test]
    fn colours_blend_between_stops_and_hold_beyond_the_ends() {
        let g = Gradient::linear(
            (0.0, 0.0),
            (1.0, 0.0),
            [(0.25, palette::BLACK), (0.75, palette::WHITE)],
        );
        assert_eq!(g.color_at(0.0), palette::BLACK);
        assert_eq!(g.color_at(1.0), palette::WHITE);
        let mid = g.color_at(0.5);
        assert!((mid.r - 0.5).abs() < 1e-6 && (mid.a - 1.0).abs() < 1e-6, "{mid:?}");
        let empty = Gradient::linear((0.0, 0.0), (1.0, 0.0), []);
        assert_eq!(empty.color_at(0.5), LinearRgba::TRANSPARENT);
    }

    #[test]
    fn fading_to_transparent_keeps_the_colour() {
        // Premultiplied: half way, half the red and half the alpha, so still pure red.
        let g = Gradient::linear(
            (0.0, 0.0),
            (1.0, 0.0),
            [(0.0, palette::red()), (1.0, LinearRgba::TRANSPARENT)],
        );
        let mid = g.color_at(0.5);
        let red = palette::red();
        assert!((mid.r / mid.a - red.r / red.a).abs() < 1e-5, "{mid:?}");
    }

    #[test]
    fn gradients_travel_with_only_their_stops() {
        let g = Gradient::radial((1.0, 2.0), 30.0, [(0.0, palette::red()), (1.0, palette::blue())]);
        let json = serde_json::to_string(&g).expect("encode");
        assert_eq!(json.matches("offset").count(), 2, "{json}");
        let back: Gradient = serde_json::from_str(&json).expect("decode");
        assert_eq!(back, g);
    }
}
