//! Scene graph, animatable properties, timeline, easing and springs. No GPU, no IO.
//!
//! Everything in this crate is deterministic: the same inputs always produce the same
//! outputs, with no dependence on the wall clock, randomness or iteration order.
#![warn(missing_docs)]

pub mod abi;
pub mod bezier;
pub mod color;
pub mod ease;
pub mod gradient;
pub mod image;
pub mod lerp;
pub mod morph;
pub mod node;
pub mod path;
pub mod polyline;
pub mod scene;
pub mod shape;
pub mod spring;
pub mod svg;
pub mod text;
pub mod timeline;
pub mod track;
pub mod value;
pub mod wire;

pub use bezier::CubicBezier;
pub use color::LinearRgba;
pub use ease::Ease;
pub use glam::{DAffine2, DMat2, DVec2};
pub use gradient::{Gradient, GradientKind, GradientStop};
pub use image::{ImageData, ImageError, ImageFormat};
pub use lerp::Lerp;
pub use node::{
    Circle, Group, Image, Line, LineCap, LineJoin, Node, NodeDef, NodeId, PathShape, Polygon,
    PropertyId, Props, Rect, RoundedRect, Star,
};
pub use path::{Contour, PathData, PathEl};
pub use scene::{Action, Camera, Handle, Scene, Timing};
pub use scene::{Glyph, TextHandle};
pub use shape::Shape;
pub use spring::{spring, Spring};
pub use svg::SvgPathError;
pub use text::{Align, Font, FontBook, Text, Weight};
pub use timeline::{FrameState, MotionBlur, NodeState, Timeline};
pub use track::{Curve, Segment, Track};
pub use value::Value;

/// The README's examples, compiled as doc tests so they stay true to the API.
#[doc = include_str!("../../../README.md")]
#[cfg(doctest)]
pub struct ReadmeDoctests;
