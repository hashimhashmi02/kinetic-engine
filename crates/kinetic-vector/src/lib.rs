//! Bezier paths, tessellation and shape morphing.

#![warn(missing_docs)]

pub mod convert;
pub mod mesh;
pub mod node;
pub mod shape;
pub mod trim;

pub use convert::to_kurbo;
pub use kurbo::BezPath;
pub use mesh::{fill, stroke, Mesh, StrokeStyle, TessellateError};
pub use node::node_path;
pub use trim::trim;
