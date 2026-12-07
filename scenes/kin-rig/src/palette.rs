//! Kin's colours, from the approved design: muted paper, a white and grey scarf, and one
//! accent, the red of the kite. They are written as sRGB hex and turned into linear light
//! here, so they match the design sheet.

use kinetic_core::LinearRgba;

/// Every colour Kin is cut from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    /// The kite's red, Kin's one accent.
    pub accent: LinearRgba,
    /// The red in shadow.
    pub accent_deep: LinearRgba,
    /// Off-white for small details: buttons, eye highlights and teeth.
    pub bone: LinearRgba,
    /// The off-white in shadow.
    pub bone_shade: LinearRgba,
    /// Ink blue: the trousers and shoes.
    pub indigo: LinearRgba,
    /// Skin.
    pub skin: LinearRgba,
    /// Skin in shadow.
    pub skin_shade: LinearRgba,
    /// Hair, eyes and brows.
    pub hair: LinearRgba,
    /// The lighter tufts of hair.
    pub hair_light: LinearRgba,
    /// The mouth: its line, and inside when open.
    pub mouth: LinearRgba,
    /// The kite string.
    pub thread: LinearRgba,
    /// The kurta.
    pub kurta: LinearRgba,
    /// The kurta in shadow.
    pub kurta_shade: LinearRgba,
    /// The scarf's white.
    pub scarf: LinearRgba,
    /// The scarf's grey stripes.
    pub scarf_grey: LinearRgba,
    /// A bead of sweat.
    pub sweat: LinearRgba,
    /// The colour every sheet's shadow is cast in.
    pub shadow: LinearRgba,
}

impl Colors {
    /// The approved palette.
    pub fn new() -> Self {
        let hex = LinearRgba::from_hex;
        Self {
            accent: hex(0xd8402f),
            accent_deep: hex(0xa92c22),
            bone: hex(0xe2d6bf),
            bone_shade: hex(0xc9bba0),
            indigo: hex(0x39436b),
            skin: hex(0xd9a273),
            skin_shade: hex(0xbd8558),
            hair: hex(0x1c1924),
            hair_light: hex(0x2d2a3a),
            mouth: hex(0x2a1420),
            thread: hex(0xefe7d6),
            kurta: hex(0x5f7590),
            kurta_shade: hex(0x4c6079),
            scarf: hex(0xf1ede4),
            scarf_grey: hex(0x9c9ca6),
            sweat: hex(0x9db9c9),
            shadow: hex(0x07050a),
        }
    }
}

impl Default for Colors {
    fn default() -> Self {
        Self::new()
    }
}

/// The light of one time of day over the rooftops: the sky, the sun or moon, the far
/// skyline, the near roofs and the ground in front.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tone {
    /// The sky behind everything.
    pub sky: LinearRgba,
    /// The sun or the moon.
    pub disc: LinearRgba,
    /// The far skyline.
    pub far: LinearRgba,
    /// The near roofs.
    pub near: LinearRgba,
    /// The ground in front.
    pub ground: LinearRgba,
}

impl Tone {
    fn hex(sky: u32, disc: u32, far: u32, near: u32, ground: u32) -> Self {
        let hex = LinearRgba::from_hex;
        Self { sky: hex(sky), disc: hex(disc), far: hex(far), near: hex(near), ground: hex(ground) }
    }

    /// Blue before sunrise.
    pub fn dawn() -> Self {
        Self::hex(0x62748a, 0xf0dcc2, 0x4b5c72, 0x2c3848, 0x1f2733)
    }

    /// Dusty gold afternoon.
    pub fn haze() -> Self {
        Self::hex(0xb48d58, 0xefdcb4, 0x93703f, 0x5c4229, 0x3b2a1b)
    }

    /// Violet dusk with a low orange sun.
    pub fn dusk() -> Self {
        Self::hex(0x4d3b58, 0xe9a66a, 0x3b2e47, 0x251c2e, 0x1a141f)
    }

    /// Deep blue night under the moon.
    pub fn night() -> Self {
        Self::hex(0x202943, 0xd9d3c0, 0x182036, 0x101627, 0x0b101b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kite_red_is_the_most_saturated_colour() {
        let c = Colors::new();
        let saturation = |x: LinearRgba| {
            let max = x.r.max(x.g).max(x.b);
            let min = x.r.min(x.g).min(x.b);
            if max > 0.0 {
                (max - min) / max
            } else {
                0.0
            }
        };
        let others = [c.bone, c.indigo, c.skin, c.kurta, c.scarf, c.scarf_grey, c.hair];
        assert!(others.iter().all(|&o| saturation(o) < saturation(c.accent)));
    }

    #[test]
    fn night_is_darker_than_dusk() {
        let luma = |x: LinearRgba| 0.2126 * x.r + 0.7152 * x.g + 0.0722 * x.b;
        let (dusk, night) = (Tone::dusk(), Tone::night());
        assert!(luma(night.sky) < luma(dusk.sky));
        assert!(luma(night.near) < luma(dusk.near));
    }
}
