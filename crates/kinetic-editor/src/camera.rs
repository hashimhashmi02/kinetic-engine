//! How the scene maps onto the viewport: which scene point sits at the viewport's centre,
//! and how far the view is zoomed in from showing the whole scene.

use kinetic_core::DVec2;

/// The viewport's camera. At zoom 1 and centre (0, 0) the scene's rectangle just fits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Camera {
    /// Scene point at the middle of the viewport.
    pub center: DVec2,
    /// 1 fits the scene; 2 shows it twice as large.
    pub zoom: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self { center: DVec2::ZERO, zoom: 1.0 }
    }
}

impl Camera {
    /// The mapping for a viewport `rect` (in points) onto a scene `scene` units large.
    pub fn project(&self, rect: egui::Rect, scene: DVec2) -> Projection {
        let fit =
            (f64::from(rect.width()) / scene.x).min(f64::from(rect.height()) / scene.y).max(1e-9);
        Projection { rect, center: self.center, per_unit: fit * self.zoom }
    }
}

/// A camera applied to one viewport rectangle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Projection {
    rect: egui::Rect,
    center: DVec2,
    /// Points per scene unit.
    pub per_unit: f64,
}

impl Projection {
    /// The scene point under screen point `p`. Scene y points up, screen y down.
    pub fn to_scene(self, p: egui::Pos2) -> DVec2 {
        let d = p - self.rect.center();
        self.center + DVec2::new(f64::from(d.x), -f64::from(d.y)) / self.per_unit
    }

    /// The screen point showing scene point `s`.
    pub fn to_screen(self, s: DVec2) -> egui::Pos2 {
        let d = (s - self.center) * self.per_unit;
        self.rect.center() + egui::vec2(d.x as f32, -d.y as f32)
    }

    /// The size of the scene rectangle the viewport shows, in scene units.
    pub fn visible(&self) -> DVec2 {
        DVec2::new(f64::from(self.rect.width()), f64::from(self.rect.height())) / self.per_unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn rect(w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(w, h))
    }

    #[test]
    fn at_rest_the_scene_fits_and_is_centred() {
        let p = Camera::default().project(rect(640.0, 360.0), DVec2::new(1280.0, 720.0));
        assert_eq!(p.per_unit, 0.5);
        assert_eq!(p.to_screen(DVec2::ZERO), egui::pos2(330.0, 200.0));
        assert_eq!(p.visible(), DVec2::new(1280.0, 720.0));
        // Up in the scene is up on screen.
        assert!(p.to_screen(DVec2::new(0.0, 100.0)).y < 200.0);
    }

    #[test]
    fn a_taller_viewport_shows_more_above_and_below() {
        let p = Camera::default().project(rect(640.0, 640.0), DVec2::new(1280.0, 720.0));
        assert_eq!(p.visible(), DVec2::new(1280.0, 1280.0));
    }

    #[test]
    fn zoom_and_centre_move_the_view() {
        let camera = Camera { center: DVec2::new(100.0, 50.0), zoom: 2.0 };
        let p = camera.project(rect(640.0, 360.0), DVec2::new(1280.0, 720.0));
        assert_eq!(p.per_unit, 1.0);
        assert_eq!(p.to_screen(DVec2::new(100.0, 50.0)), egui::pos2(330.0, 200.0));
        assert_eq!(p.visible(), DVec2::new(640.0, 360.0));
    }

    proptest! {
        #[test]
        fn screen_and_scene_are_inverse(
            cx in -500.0..500.0f64,
            cy in -500.0..500.0f64,
            zoom in 0.05..50.0f64,
            x in -2000.0..2000.0f64,
            y in -2000.0..2000.0f64,
        ) {
            let camera = Camera { center: DVec2::new(cx, cy), zoom };
            let p = camera.project(rect(800.0, 450.0), DVec2::new(1280.0, 720.0));
            let s = DVec2::new(x, y);
            let back = p.to_scene(p.to_screen(s));
            prop_assert!((back - s).length() < 1e-2 * (1.0 + 1.0 / zoom));
        }
    }
}
