//! wgpu renderer with MSAA and a post-processing stack.
//!
//! The renderer turns a [`Frame`] (a background colour and a list of coloured meshes) into
//! pixels. It knows nothing about time: evaluating a timeline into a frame happens above
//! this crate.

#![warn(missing_docs)]

mod cache;
mod gpu;
mod headless;
mod lower;
mod pick;
mod post;
mod renderer;
mod textures;

use std::fmt;

use std::sync::Arc;

use kinetic_core::{DMat2, DVec2, Gradient, ImageData, LinearRgba};
use kinetic_vector::Mesh;

pub use cache::MeshCache;
pub use gpu::{AdapterChoice, Gpu};
pub use headless::{padded_row_bytes, render_to_rgba, Offscreen};
pub use pick::{bounds, pick};
pub use renderer::{Renderer, SAMPLE_COUNT};
pub use wgpu;

/// The texture format frames are rendered in: 8-bit sRGB, so blending happens in linear
/// space and the stored bytes are what PNG files and ffmpeg expect.
pub const TARGET_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// How an item's triangles are coloured.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// The item's colour everywhere.
    Solid,
    /// A picture filling a `size` rectangle centred on the node's origin, multiplied by the
    /// item's colour (white at the node's opacity). `inverse` takes offsets from `offset`
    /// back into the node's own space, undoing its scale, rotation and shear.
    Image {
        /// The decoded picture.
        data: Arc<ImageData>,
        /// The rectangle it fills, in the node's own space.
        size: DVec2,
        /// Takes offsets from the item's `offset` back into the node's own space.
        inverse: DMat2,
    },
    /// A gradient laid out in the node's own space, multiplied by the item's colour;
    /// `inverse` as for an image.
    Gradient {
        /// The gradient, boxed to keep `Paint` small.
        gradient: Box<Gradient>,
        /// Takes offsets from the item's `offset` back into the node's own space.
        inverse: DMat2,
    },
}

/// One filled shape in a frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Geometry in scene units, relative to `offset`.
    pub mesh: Mesh,
    /// Fill colour, or what an image is multiplied by.
    pub color: LinearRgba,
    /// Translation applied to the mesh, in scene units.
    pub offset: DVec2,
    /// How the triangles are coloured.
    pub paint: Paint,
}

impl Item {
    /// `mesh` filled with `color`, moved by `offset`.
    pub fn solid(mesh: Mesh, color: LinearRgba, offset: DVec2) -> Self {
        Self { mesh, color, offset, paint: Paint::Solid }
    }
}

/// A stretch of a frame's items drawn on a layer of its own, changed, and put back in its
/// place: how blur and glow apply to a node and its children, or to the whole frame.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Layer {
    /// The first item on the layer.
    pub start: usize,
    /// One past the last item. Layers either nest or do not overlap.
    pub end: usize,
    /// Gaussian blur: the standard deviation in frame units; 0 for none.
    pub blur: f64,
    /// Glow: a blurred copy of the layer added on top, this many times as bright; 0 for
    /// none.
    pub glow: f64,
    /// How far the glow spreads: its standard deviation in frame units.
    pub glow_radius: f64,
}

/// Everything needed to draw one image.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// Colour the target is cleared to.
    pub background: LinearRgba,
    /// Size of the visible scene rectangle in scene units, centred on the origin.
    pub size: DVec2,
    /// Shapes, drawn in order, later ones on top.
    pub items: Vec<Item>,
    /// Stretches of `items` drawn on layers of their own.
    pub layers: Vec<Layer>,
}

/// Something went wrong while setting up the GPU or reading pixels back.
#[derive(Debug)]
pub enum RenderError {
    /// No graphics adapter matched the request.
    NoAdapter(String),
    /// The adapter refused to create a device.
    Device(String),
    /// Reading the rendered image back from the GPU failed.
    Readback(String),
    /// The requested image size is empty or too large for the device.
    Size(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(why) => write!(f, "no usable graphics adapter: {why}"),
            Self::Device(why) => write!(f, "could not create a graphics device: {why}"),
            Self::Readback(why) => write!(f, "could not read the rendered image back: {why}"),
            Self::Size(why) => write!(f, "unsupported image size: {why}"),
        }
    }
}

impl std::error::Error for RenderError {}
