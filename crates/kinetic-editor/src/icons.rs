//! Transport buttons with drawn icons. egui's bundled fonts have no media symbols, so the
//! icons are painted; each button still carries a name for screen readers and tests.

/// What a transport button shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Icon {
    Start,
    StepBack,
    Play,
    Pause,
    StepForward,
    End,
}

impl Icon {
    /// The button's accessible name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "Go to start",
            Self::StepBack => "Back one frame",
            Self::Play => "Play",
            Self::Pause => "Pause",
            Self::StepForward => "Forward one frame",
            Self::End => "Go to end",
        }
    }
}

/// A small button showing `icon`.
pub(crate) fn button(ui: &mut egui::Ui, icon: Icon) -> egui::Response {
    let size = egui::vec2(28.0, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), icon.name())
    });
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
        paint(ui.painter(), rect.center(), visuals.fg_stroke.color, icon);
    }
    response
}

/// Draws `icon` about 10 points tall, centred on `c`.
fn paint(painter: &egui::Painter, c: egui::Pos2, colour: egui::Color32, icon: Icon) {
    let h = 5.0;
    let triangle = |tip_x: f32, base_x: f32| {
        egui::Shape::convex_polygon(
            vec![egui::pos2(base_x, c.y - h), egui::pos2(tip_x, c.y), egui::pos2(base_x, c.y + h)],
            colour,
            egui::Stroke::NONE,
        )
    };
    let bar = |x: f32, w: f32| {
        egui::Shape::rect_filled(
            egui::Rect::from_min_max(egui::pos2(x, c.y - h), egui::pos2(x + w, c.y + h)),
            0.0,
            colour,
        )
    };
    let shapes = match icon {
        Icon::Play => vec![triangle(c.x + 5.0, c.x - 4.0)],
        Icon::Pause => vec![bar(c.x - 4.5, 3.0), bar(c.x + 1.5, 3.0)],
        Icon::StepForward => vec![triangle(c.x + 2.5, c.x - 5.0), bar(c.x + 2.5, 2.0)],
        Icon::StepBack => vec![triangle(c.x - 2.5, c.x + 5.0), bar(c.x - 4.5, 2.0)],
        Icon::End => vec![
            triangle(c.x - 0.5, c.x - 6.5),
            triangle(c.x + 4.5, c.x - 1.5),
            bar(c.x + 4.5, 2.0),
        ],
        Icon::Start => vec![
            triangle(c.x + 0.5, c.x + 6.5),
            triangle(c.x - 4.5, c.x + 1.5),
            bar(c.x - 6.5, 2.0),
        ],
    };
    painter.extend(shapes);
}
