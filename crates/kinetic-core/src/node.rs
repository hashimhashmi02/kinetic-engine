//! Nodes in a scene and the properties they expose.

use glam::DVec2;
use serde::{Deserialize, Serialize};

use crate::color::{palette, LinearRgba};
use crate::gradient::Gradient;
use crate::image::{ImageData, ImageError};
use crate::path::PathData;
pub use crate::shape::Shape;
use crate::value::Value;

/// Identifies a node within one timeline. Ids are dense indices in creation order, which
/// is also the default drawing order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NodeId(pub u32);

/// An animatable property of a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PropertyId {
    /// Centre of the node in scene units, +y up. A `Vec2`.
    Position,
    /// Scale factor per axis. A `Vec2`.
    Scale,
    /// Rotation in radians, counter-clockwise. A `Scalar`.
    Rotation,
    /// Opacity in `[0, 1]`. A `Scalar`.
    Opacity,
    /// Fill colour. A `Color`.
    Fill,
    /// The node's geometry. A `Shape`; changing it morphs one shape into another.
    Shape,
    /// Outline colour. A `Color`.
    Stroke,
    /// Outline width in scene units. A `Scalar`.
    StrokeWidth,
    /// The part of the outline that is drawn, as fractions of its length from the start.
    /// A `Vec2` of (start, end); (0, 1) draws all of it.
    Trim,
    /// Gaussian blur of the node and its children, as a standard deviation in scene units;
    /// 0 for none. A `Scalar`. On the camera it blurs the whole frame.
    Blur,
    /// Glow strength: a blurred copy of the node and its children added on top, this many
    /// times as bright; 0 for none. A `Scalar`.
    Glow,
    /// How far the glow spreads, as a standard deviation in scene units. A `Scalar`.
    GlowRadius,
}

/// How the ends of an open outline are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineCap {
    /// Stops exactly at the end.
    Butt,
    /// A half circle past the end.
    #[default]
    Round,
    /// A half square past the end.
    Square,
}

/// How corners of an outline are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum LineJoin {
    /// A sharp point, cut off when very long.
    Miter,
    /// A rounded corner.
    #[default]
    Round,
    /// A corner cut flat.
    Bevel,
}

/// Every animatable property of a node, resolved to a value.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Props {
    /// Where the node's origin sits in its parent's space.
    pub position: DVec2,
    /// Horizontal and vertical scale; 1 is natural size.
    pub scale: DVec2,
    /// Turn about the origin, in radians, counterclockwise.
    pub rotation: f64,
    /// From 0 (invisible) to 1; multiplies down through children.
    pub opacity: f64,
    /// The fill colour, used when there is no gradient.
    pub fill: LinearRgba,
    /// The outline colour.
    pub stroke: LinearRgba,
    /// The outline width in scene units; 0 for no outline.
    pub stroke_width: f64,
    /// Drawn part of the outline: (start, end) as fractions of its length.
    pub trim: DVec2,
    /// Not animated: how outline ends are drawn.
    pub cap: LineCap,
    /// Not animated: how outline corners are drawn.
    pub join: LineJoin,
    /// Gaussian blur, a standard deviation in scene units; 0 for none.
    #[serde(default)]
    pub blur: f64,
    /// Glow strength; 0 for none.
    #[serde(default)]
    pub glow: f64,
    /// Glow spread, a standard deviation in scene units.
    #[serde(default = "default_glow_radius")]
    pub glow_radius: f64,
    /// Not animated: a gradient used instead of the fill colour.
    #[serde(default)]
    pub gradient: Option<Gradient>,
}

fn default_glow_radius() -> f64 {
    16.0
}

impl Default for Props {
    fn default() -> Self {
        Self {
            position: DVec2::ZERO,
            scale: DVec2::ONE,
            rotation: 0.0,
            opacity: 1.0,
            fill: palette::WHITE,
            stroke: LinearRgba::TRANSPARENT,
            stroke_width: 0.0,
            trim: DVec2::new(0.0, 1.0),
            cap: LineCap::default(),
            join: LineJoin::default(),
            blur: 0.0,
            glow: 0.0,
            glow_radius: default_glow_radius(),
            gradient: None,
        }
    }
}

impl Props {
    /// The current value of one property. The shape is not part of `Props`; see
    /// [`NodeDef::get`].
    pub fn get(&self, property: PropertyId) -> Option<Value> {
        Some(match property {
            PropertyId::Position => Value::Vec2(self.position),
            PropertyId::Scale => Value::Vec2(self.scale),
            PropertyId::Rotation => Value::Scalar(self.rotation),
            PropertyId::Opacity => Value::Scalar(self.opacity),
            PropertyId::Fill => Value::Color(self.fill),
            PropertyId::Stroke => Value::Color(self.stroke),
            PropertyId::StrokeWidth => Value::Scalar(self.stroke_width),
            PropertyId::Trim => Value::Vec2(self.trim),
            PropertyId::Blur => Value::Scalar(self.blur),
            PropertyId::Glow => Value::Scalar(self.glow),
            PropertyId::GlowRadius => Value::Scalar(self.glow_radius),
            PropertyId::Shape => return None,
        })
    }

    /// Sets one property. A value of the wrong kind for the property is ignored.
    pub fn set(&mut self, property: PropertyId, value: Value) {
        match (property, value) {
            (PropertyId::Position, Value::Vec2(v)) => self.position = v,
            (PropertyId::Scale, Value::Vec2(v)) => self.scale = v,
            (PropertyId::Rotation, Value::Scalar(v)) => self.rotation = v,
            (PropertyId::Opacity, Value::Scalar(v)) => self.opacity = v.clamp(0.0, 1.0),
            (PropertyId::Fill, Value::Color(v)) => self.fill = v,
            (PropertyId::Stroke, Value::Color(v)) => self.stroke = v,
            (PropertyId::StrokeWidth, Value::Scalar(v)) => self.stroke_width = v.max(0.0),
            (PropertyId::Trim, Value::Vec2(v)) => self.trim = v.clamp(DVec2::ZERO, DVec2::ONE),
            (PropertyId::Blur, Value::Scalar(v)) => self.blur = v.max(0.0),
            (PropertyId::Glow, Value::Scalar(v)) => self.glow = v.max(0.0),
            (PropertyId::GlowRadius, Value::Scalar(v)) => self.glow_radius = v.max(0.0),
            _ => {}
        }
    }
}

/// A node as created: its shape, the values its properties start with, and the node it
/// belongs to, if any.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeDef {
    /// What the node draws.
    pub shape: Shape,
    /// Its properties before any animation.
    pub initial: Props,
    /// The group (or any node) this one moves, turns, scales and fades with. Always
    /// created before this node, so its id is smaller.
    #[serde(default)]
    pub parent: Option<NodeId>,
}

impl NodeDef {
    /// A node with no parent.
    pub fn new(shape: Shape, initial: Props) -> Self {
        Self { shape, initial, parent: None }
    }

    /// The starting value of any property, the shape included.
    pub fn get(&self, property: PropertyId) -> Value {
        match self.initial.get(property) {
            Some(value) => value,
            None => Value::Shape(self.shape.clone()),
        }
    }

    /// Changes the starting value of any property, the shape included. A value of the
    /// wrong kind for the property is ignored.
    pub fn set(&mut self, property: PropertyId, value: Value) {
        match (property, value) {
            (PropertyId::Shape, Value::Shape(shape)) => self.shape = shape,
            (property, value) => self.initial.set(property, value),
        }
    }
}

/// Something that can be added to a scene.
pub trait Node {
    /// The definition this node is created from.
    fn def(&self) -> NodeDef;
}

macro_rules! style_setters {
    () => {
        /// Sets the fill colour.
        pub fn fill(mut self, color: LinearRgba) -> Self {
            self.props.fill = color;
            self
        }

        /// Fills with `gradient` instead of a flat colour. Its geometry is in the node's own
        /// units, so it moves, scales and turns with the node.
        pub fn fill_gradient(mut self, gradient: $crate::Gradient) -> Self {
            self.props.gradient = Some(gradient);
            self
        }

        /// Sets the starting position.
        pub fn at(mut self, position: impl Into<DVec2>) -> Self {
            self.props.position = position.into();
            self
        }

        /// Draws an outline of `width` scene units in `color`.
        pub fn stroke(mut self, color: LinearRgba, width: f64) -> Self {
            self.props.stroke = color;
            self.props.stroke_width = width.max(0.0);
            self
        }

        /// Sets how the ends of an open outline are drawn.
        pub fn line_cap(mut self, cap: LineCap) -> Self {
            self.props.cap = cap;
            self
        }

        /// Sets how the outline's corners are drawn.
        pub fn line_join(mut self, join: LineJoin) -> Self {
            self.props.join = join;
            self
        }

        /// Draws only part of the outline: from `start` to `end`, as fractions of its
        /// length. Animating it gives a draw-on effect.
        pub fn trim(mut self, start: f64, end: f64) -> Self {
            self.props.trim = DVec2::new(start, end).clamp(DVec2::ZERO, DVec2::ONE);
            self
        }

        /// Sets the starting opacity.
        pub fn opacity(mut self, opacity: f64) -> Self {
            self.props.opacity = opacity.clamp(0.0, 1.0);
            self
        }

        $crate::node::transform_setters!();
        $crate::node::effect_setters!();
    };
}

macro_rules! effect_setters {
    () => {
        /// Blurs the node and its children with a Gaussian of standard deviation `radius`
        /// scene units.
        pub fn blur(mut self, radius: f64) -> Self {
            self.props.blur = radius.max(0.0);
            self
        }

        /// Adds a glow: a copy of the node and its children, blurred by `radius` scene
        /// units and `strength` times as bright, on top of them.
        pub fn glow(mut self, strength: f64, radius: f64) -> Self {
            self.props.glow = strength.max(0.0);
            self.props.glow_radius = radius.max(0.0);
            self
        }
    };
}

macro_rules! transform_setters {
    () => {
        /// Sets the starting scale, the same on both axes.
        pub fn scale(mut self, factor: f64) -> Self {
            self.props.scale = DVec2::splat(factor);
            self
        }

        /// Sets the starting scale per axis.
        pub fn scale_xy(mut self, factors: impl Into<DVec2>) -> Self {
            self.props.scale = factors.into();
            self
        }

        /// Sets the starting rotation, in radians counter-clockwise.
        pub fn rotation(mut self, radians: f64) -> Self {
            self.props.rotation = radians;
            self
        }
    };
}

pub(crate) use effect_setters;
pub(crate) use style_setters;
pub(crate) use transform_setters;

/// A picture: a PNG or JPEG image shown in a rectangle, by default one scene unit per
/// pixel. It moves, turns, scales and fades like any node; it has no fill colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    data: std::sync::Arc<ImageData>,
    size: DVec2,
    props: Props,
}

impl Image {
    /// `data` shown at its size in pixels, as scene units, centred on the origin.
    pub fn new(data: std::sync::Arc<ImageData>) -> Self {
        let size = DVec2::new(f64::from(data.width()), f64::from(data.height()));
        Self { data, size, props: Props::default() }
    }

    /// Reads a PNG or JPEG file's bytes, for example from `include_bytes!`.
    pub fn from_bytes(bytes: impl Into<Vec<u8>>) -> Result<Self, ImageError> {
        Ok(Self::new(std::sync::Arc::new(ImageData::from_bytes(bytes)?)))
    }

    /// `width` scene units wide, with the height that keeps the image's proportions.
    pub fn width(mut self, width: f64) -> Self {
        self.size = DVec2::new(width, width * self.size.y / self.size.x);
        self
    }

    /// `height` scene units tall, with the width that keeps the image's proportions.
    pub fn height(mut self, height: f64) -> Self {
        self.size = DVec2::new(height * self.size.x / self.size.y, height);
        self
    }

    /// Exactly `width` x `height` scene units, stretching the image if needed.
    pub fn size(mut self, width: f64, height: f64) -> Self {
        self.size = DVec2::new(width, height);
        self
    }

    style_setters!();
}

impl Node for Image {
    fn def(&self) -> NodeDef {
        NodeDef::new(Shape::Image { data: self.data.clone(), size: self.size }, self.props)
    }
}

/// A node that draws nothing itself and carries its children: they move, turn, scale and
/// fade with it. Add children with [`Scene::add_to`](crate::Scene::add_to).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Group {
    props: Props,
}

impl Group {
    /// An empty group at the origin.
    pub fn new() -> Self {
        Self::default()
    }

    effect_setters!();

    /// Sets the starting position of the group's origin.
    pub fn at(mut self, position: impl Into<DVec2>) -> Self {
        self.props.position = position.into();
        self
    }

    /// Sets the starting opacity; children's opacities are multiplied by it.
    pub fn opacity(mut self, opacity: f64) -> Self {
        self.props.opacity = opacity.clamp(0.0, 1.0);
        self
    }

    transform_setters!();
}

impl Node for Group {
    fn def(&self) -> NodeDef {
        NodeDef::new(Shape::Group, self.props)
    }
}

/// A circle node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Circle {
    radius: f64,
    props: Props,
}

impl Circle {
    /// A white circle of `radius` at the origin.
    pub fn new(radius: f64) -> Self {
        Self { radius, props: Props::default() }
    }

    style_setters!();
}

impl Node for Circle {
    fn def(&self) -> NodeDef {
        NodeDef::new(Shape::Circle { radius: self.radius }, self.props)
    }
}

/// A rectangle node.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    size: DVec2,
    props: Props,
}

impl Rect {
    /// A white `width` x `height` rectangle centred at the origin.
    pub fn new(width: f64, height: f64) -> Self {
        Self { size: DVec2::new(width, height), props: Props::default() }
    }

    style_setters!();
}

impl Node for Rect {
    fn def(&self) -> NodeDef {
        NodeDef::new(Shape::Rect { size: self.size }, self.props)
    }
}

macro_rules! shape_node {
    ($(#[$doc:meta])* $name:ident { $($field:ident: $ty:ty),* } => $shape:expr) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq)]
        pub struct $name {
            $($field: $ty,)*
            props: Props,
        }

        impl $name {
            style_setters!();
        }

        impl Node for $name {
            fn def(&self) -> NodeDef {
                let Self { $($field,)* props } = self.clone();
                NodeDef::new($shape, props)
            }
        }
    };
}

shape_node!(
    /// A rectangle with rounded corners.
    RoundedRect { size: DVec2, radius: f64 } => Shape::RoundedRect { size, radius }
);

impl RoundedRect {
    /// A white `width` x `height` rectangle with corners of `radius`, centred at the origin.
    pub fn new(width: f64, height: f64, radius: f64) -> Self {
        Self { size: DVec2::new(width, height), radius, props: Props::default() }
    }
}

shape_node!(
    /// A regular polygon with a vertex at the top.
    Polygon { sides: u32, radius: f64 } => Shape::Polygon { sides, radius }
);

impl Polygon {
    /// A white regular polygon with `sides` sides and corners `radius` from its centre.
    pub fn new(sides: u32, radius: f64) -> Self {
        Self { sides, radius, props: Props::default() }
    }
}

shape_node!(
    /// A star with a point at the top.
    Star { points: u32, outer: f64, inner: f64 } => Shape::Star { points, outer, inner }
);

impl Star {
    /// A white star with `points` points reaching `outer` from its centre, and inner
    /// corners at `inner`.
    pub fn new(points: u32, outer: f64, inner: f64) -> Self {
        Self { points, outer, inner, props: Props::default() }
    }
}

shape_node!(
    /// A straight line. It has no area, so it shows only when stroked.
    Line { from: DVec2, to: DVec2 } => Shape::Line { from, to }
);

impl Line {
    /// A line from `from` to `to`.
    pub fn new(from: impl Into<DVec2>, to: impl Into<DVec2>) -> Self {
        Self { from: from.into(), to: to.into(), props: Props::default() }
    }
}

shape_node!(
    /// Any path, built with [`PathData`].
    PathShape { path: PathData } => Shape::Path(path)
);

impl PathShape {
    /// A white shape drawn by `path`.
    pub fn new(path: PathData) -> Self {
        Self { path, props: Props::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_def_sets_its_shape_and_its_props() {
        let mut def = Circle::new(5.0).def();
        def.set(PropertyId::Shape, Value::Shape(Shape::Rect { size: DVec2::ONE }));
        def.set(PropertyId::Rotation, Value::Scalar(1.0));
        // The wrong kind of value is ignored.
        def.set(PropertyId::Opacity, Value::Vec2(DVec2::ZERO));
        assert_eq!(def.get(PropertyId::Shape), Value::Shape(Shape::Rect { size: DVec2::ONE }));
        assert_eq!(def.get(PropertyId::Rotation), Value::Scalar(1.0));
        assert_eq!(def.get(PropertyId::Opacity), Value::Scalar(1.0));
    }

    #[test]
    fn get_and_set_round_trip_every_property() {
        let mut props = Props::default();
        let values = [
            (PropertyId::Position, Value::Vec2(DVec2::new(3.0, 4.0))),
            (PropertyId::Scale, Value::Vec2(DVec2::splat(2.0))),
            (PropertyId::Rotation, Value::Scalar(1.5)),
            (PropertyId::Opacity, Value::Scalar(0.25)),
            (PropertyId::Fill, Value::Color(palette::blue())),
        ];
        for (property, value) in values {
            props.set(property, value.clone());
            assert_eq!(props.get(property), Some(value), "{property:?}");
        }
    }

    #[test]
    fn wrong_kind_of_value_is_ignored() {
        let mut props = Props::default();
        props.set(PropertyId::Position, Value::Scalar(9.0));
        assert_eq!(props.position, DVec2::ZERO);
    }

    #[test]
    fn opacity_is_clamped() {
        let mut props = Props::default();
        props.set(PropertyId::Opacity, Value::Scalar(1.4));
        assert_eq!(props.opacity, 1.0);
    }

    #[test]
    fn builders_fill_in_the_definition() {
        let def = Circle::new(80.0).fill(palette::red()).at((10.0, -5.0)).opacity(0.5).def();
        assert_eq!(def.shape, Shape::Circle { radius: 80.0 });
        assert_eq!(def.initial.fill, palette::red());
        assert_eq!(def.initial.position, DVec2::new(10.0, -5.0));
        assert_eq!(def.initial.opacity, 0.5);
        assert_eq!(Rect::new(4.0, 2.0).def().shape, Shape::Rect { size: DVec2::new(4.0, 2.0) });
    }

    #[test]
    fn new_shape_builders_describe_their_shapes() {
        assert_eq!(Polygon::new(6, 3.0).def().shape, Shape::Polygon { sides: 6, radius: 3.0 });
        assert_eq!(
            Star::new(5, 4.0, 2.0).def().shape,
            Shape::Star { points: 5, outer: 4.0, inner: 2.0 }
        );
        let line = Line::new((0.0, 0.0), (1.0, 1.0)).fill(palette::red()).def();
        assert_eq!(line.shape, Shape::Line { from: DVec2::ZERO, to: DVec2::ONE });
        assert_eq!(line.initial.fill, palette::red());
        let rr = RoundedRect::new(4.0, 2.0, 0.5).at((1.0, 1.0)).def();
        assert_eq!(rr.shape, Shape::RoundedRect { size: DVec2::new(4.0, 2.0), radius: 0.5 });
        assert_eq!(rr.initial.position, DVec2::ONE);
        let path =
            PathData::new().move_to((0.0, 0.0)).line_to((1.0, 0.0)).line_to((0.0, 1.0)).close();
        assert_eq!(PathShape::new(path.clone()).def().shape, Shape::Path(path));
    }

    #[test]
    fn stroke_setters_and_defaults() {
        let plain = Props::default();
        assert_eq!((plain.stroke_width, plain.trim), (0.0, DVec2::new(0.0, 1.0)));
        let def = Circle::new(5.0)
            .stroke(palette::red(), 3.0)
            .line_cap(LineCap::Square)
            .line_join(LineJoin::Bevel)
            .trim(0.25, 2.0)
            .def();
        assert_eq!(def.initial.stroke, palette::red());
        assert_eq!(def.initial.stroke_width, 3.0);
        assert_eq!((def.initial.cap, def.initial.join), (LineCap::Square, LineJoin::Bevel));
        assert_eq!(def.initial.trim, DVec2::new(0.25, 1.0), "trim is clamped");
    }

    #[test]
    fn negative_stroke_width_is_clamped() {
        let mut props = Props::default();
        props.set(PropertyId::StrokeWidth, Value::Scalar(-2.0));
        assert_eq!(props.stroke_width, 0.0);
    }

    #[test]
    fn images_default_to_their_pixel_size_and_keep_proportions() {
        use crate::image::tests::png_header;
        let size = |image: Image| match image.def().shape {
            Shape::Image { size, .. } => size,
            other => panic!("{other:?}"),
        };
        let image = Image::from_bytes(png_header(400, 200)).expect("png");
        assert_eq!(size(image.clone()), DVec2::new(400.0, 200.0));
        assert_eq!(size(image.clone().width(100.0)), DVec2::new(100.0, 50.0));
        assert_eq!(size(image.clone().height(100.0)), DVec2::new(200.0, 100.0));
        assert_eq!(size(image.clone().size(10.0, 10.0)), DVec2::splat(10.0));
        let placed = image.at((5.0, 6.0)).opacity(0.5).def();
        assert_eq!((placed.initial.position, placed.initial.opacity), (DVec2::new(5.0, 6.0), 0.5));
        assert!(Image::from_bytes(b"nope".to_vec()).is_err());
        // An image is a rectangle for picking and morphing.
        let rect = Image::from_bytes(png_header(4, 2)).expect("png").def().shape.to_path();
        assert_eq!(rect, Shape::Rect { size: DVec2::new(4.0, 2.0) }.to_path());
    }
}
