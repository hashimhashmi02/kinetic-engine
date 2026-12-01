//! Node shapes from `kinetic-core` lowered to paths.

use kinetic_core::{DMat2, Shape};
use kurbo::{Affine, BezPath};

use crate::convert::to_kurbo;

/// The path for `shape` with the linear part of its transform applied (scale, rotation and
/// any shear from its groups), about the shape's own centre. Translation is left to the
/// renderer, so a node that only moves keeps the same path.
pub fn node_path(shape: &Shape, transform: DMat2) -> BezPath {
    let base = to_kurbo(&shape.to_path());
    let (x, y) = (transform.x_axis, transform.y_axis);
    Affine::new([x.x, x.y, y.x, y.y, 0.0, 0.0]) * base
}

#[cfg(test)]
mod tests {
    use super::*;
    use kinetic_core::DVec2;
    use kurbo::Shape as _;

    #[test]
    fn identity_transform_keeps_the_shape() {
        let path = node_path(&Shape::Rect { size: DVec2::new(4.0, 2.0) }, DMat2::IDENTITY);
        let b = path.bounding_box();
        assert_eq!((b.x0, b.y0, b.x1, b.y1), (-2.0, -1.0, 2.0, 1.0));
    }

    #[test]
    fn scale_applies_per_axis() {
        let scale = DMat2::from_diagonal(DVec2::new(2.0, 0.5));
        let path = node_path(&Shape::Circle { radius: 10.0 }, scale);
        let b = path.bounding_box();
        // Circles are cubic approximations accurate to 1e-3 scene units, scaled here.
        assert!((b.width() - 40.0).abs() < 2e-3 && (b.height() - 10.0).abs() < 2e-3, "{b:?}");
    }

    #[test]
    fn rotation_is_counter_clockwise() {
        // A wide rectangle turned a quarter turn becomes tall.
        let quarter = std::f64::consts::FRAC_PI_2;
        let b = node_path(&Shape::Rect { size: DVec2::new(10.0, 2.0) }, DMat2::from_angle(quarter))
            .bounding_box();
        assert!((b.width() - 2.0).abs() < 1e-9 && (b.height() - 10.0).abs() < 1e-9);
        // The point (1, 0) goes to (0, 1) with +y up.
        let p = Affine::rotate(quarter) * kurbo::Point::new(1.0, 0.0);
        assert!(p.x.abs() < 1e-12 && (p.y - 1.0).abs() < 1e-12);
    }
}
