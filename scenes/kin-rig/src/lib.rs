//! Kin, the character of Kinetic's landing page and film, built from Kinetic paths and
//! groups.
//!
//! Kin is a paper cut-out: every piece is a sheet that casts a soft shadow on the ones
//! beneath, with no outlines. The drawing follows the approved design sheet
//! (`design/kin/kin.js`) shape for shape. As in the design, a pose is plain data
//! ([`Pose`]); the rig turns it into one action that moves every joint, so poses tween,
//! spring and scrub like anything else in a timeline.
//!
//! This is a plain library, not a scene: scenes that show Kin depend on it.

#![warn(missing_docs)]

pub mod palette;
pub mod paper;
pub mod pose;
pub mod props;
pub mod rig;

pub use palette::{Colors, Tone};
pub use pose::{Arm, Expr, Eye, Face, Head, Leg, Mouth, Pose};
pub use props::{kite, KiteColors};
pub use rig::Kin;
