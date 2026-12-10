//! The export dialog: what to export, then a progress bar while it runs.

use std::path::PathBuf;

use kinetic_core::{DVec2, Timeline};
use kinetic_export::{progress_line, AdapterChoice, Soundtrack, Target, VideoSettings};

use crate::export_job::{ExportJob, ExportSettings, JobState};

/// Which part of the timeline to export.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Span {
    Whole,
    FromPlayhead,
    Between(f64, f64),
}

/// The dialog's fields and the export it started, if any.
#[derive(Debug)]
pub(crate) struct ExportDialog {
    pub open: bool,
    pub video: bool,
    pub video_path: String,
    pub frames_path: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub crf: u8,
    pub span: Span,
    /// Whether a video carries the scene's soundtrack, when it has one.
    pub sound: bool,
    /// The scene crate's folder, which a soundtrack path is relative to.
    pub scene_dir: PathBuf,
    /// The adapter exports render on; tests ask for the software one.
    pub adapter: AdapterChoice,
    pub job: Option<ExportJob>,
}

const RATES: [f64; 5] = [24.0, 25.0, 30.0, 50.0, 60.0];

impl ExportDialog {
    /// A closed dialog that writes to `out/<name>.mp4` or `out/<name>/`.
    pub fn new(name: &str) -> Self {
        Self {
            open: false,
            video: true,
            video_path: format!("out/{name}.mp4"),
            frames_path: format!("out/{name}"),
            width: 1280,
            height: 720,
            fps: 60.0,
            crf: 16,
            span: Span::Whole,
            sound: true,
            scene_dir: PathBuf::new(),
            adapter: AdapterChoice::from_env(),
            job: None,
        }
    }

    /// Opens the dialog, sized to the scene unless a size was already chosen.
    pub fn show_for(&mut self, scene: DVec2) {
        if !self.open && self.job.is_none() {
            (self.width, self.height) = even_size(scene);
        }
        self.open = true;
    }

    /// Whether an export is running, so the window keeps redrawing to show its progress.
    pub fn busy(&self) -> bool {
        self.job.as_ref().is_some_and(|job| !job.state().finished())
    }

    /// The settings for exporting `timeline` as they stand, with the playhead at `playhead`.
    pub fn settings(&self, timeline: &Timeline, playhead: f64) -> ExportSettings {
        let target = if self.video {
            Target::Video { path: PathBuf::from(self.video_path.trim()), crf: self.crf }
        } else {
            Target::Frames(PathBuf::from(self.frames_path.trim()))
        };
        let range = match self.span {
            Span::Whole => None,
            Span::FromPlayhead => Some((playhead, f64::MAX)),
            Span::Between(from, to) => Some((from, to)),
        };
        let soundtrack = match &timeline.soundtrack {
            Some(path) if self.video && self.sound => Some(self.scene_dir.join(path)),
            _ => None,
        };
        ExportSettings {
            target,
            width: self.width,
            height: self.height,
            fps: self.fps,
            range,
            soundtrack,
        }
    }

    /// Why the current settings cannot export from `timeline`, if they cannot.
    pub fn problem(&self, timeline: &Timeline, playhead: f64) -> Option<String> {
        let settings = self.settings(timeline, playhead);
        if settings.target.path().as_os_str().is_empty() {
            return Some("Choose where to write.".into());
        }
        if self.video {
            let video = VideoSettings {
                width: self.width,
                height: self.height,
                fps: self.fps,
                crf: self.crf,
            };
            if let Err(error) = video.validate() {
                return Some(error.to_string());
            }
        }
        if let Some(Err(error)) =
            settings.soundtrack.as_ref().map(|p| Soundtrack::new(p).validate())
        {
            return Some(error.to_string());
        }
        settings.frames(timeline.duration).err().map(|e| e.to_string())
    }

    /// Draws the dialog if it is open.
    pub fn ui(&mut self, ctx: &egui::Context, timeline: Option<&Timeline>, playhead: f64) {
        let mut open = self.open;
        egui::Window::new("Export")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| match timeline {
                Some(timeline) => self.contents(ui, timeline, playhead),
                None => {
                    ui.label("The scene has not built yet.");
                }
            });
        // The window's own close button: keep a running export going, just hide the dialog.
        self.open = open;
    }

    fn contents(&mut self, ui: &mut egui::Ui, timeline: &Timeline, playhead: f64) {
        let running = self.busy();
        ui.add_enabled_ui(!running, |ui| self.fields(ui, timeline, playhead));
        ui.separator();

        let problem = self.problem(timeline, playhead);
        if !running {
            let settings = self.settings(timeline, playhead);
            match (&problem, settings.frames(timeline.duration)) {
                (Some(why), _) => {
                    ui.colored_label(ui.visuals().error_fg_color, why);
                }
                (None, Ok(frames)) => {
                    ui.weak(format!(
                        "{} frames, {} x {}, {:.2} s of video{}",
                        frames.len(),
                        self.width,
                        self.height,
                        frames.len() as f64 / self.fps,
                        if settings.soundtrack.is_some() { " with sound" } else { "" }
                    ));
                }
                (None, Err(_)) => {}
            }
        }

        if let Some(job) = &self.job {
            match job.state() {
                JobState::Starting => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Starting");
                    });
                }
                JobState::Running { done, total, elapsed } => {
                    let fraction = done as f32 / total.max(1) as f32;
                    ui.add(egui::ProgressBar::new(fraction).show_percentage());
                    ui.monospace(progress_line(done, total, elapsed));
                }
                JobState::Done { frames, took } => {
                    ui.label(format!(
                        "Wrote {}: {frames} frames in {:.1} s",
                        job.target.path().display(),
                        took.as_secs_f64()
                    ));
                }
                JobState::Failed(why) => {
                    ui.colored_label(ui.visuals().error_fg_color, format!("Export failed: {why}"));
                }
                JobState::Cancelled => {
                    ui.label("Export cancelled.");
                }
            }
        }

        ui.horizontal(|ui| {
            if running {
                if ui.button("Cancel export").clicked() {
                    if let Some(job) = &self.job {
                        job.cancel();
                    }
                }
            } else if ui.add_enabled(problem.is_none(), egui::Button::new("Start export")).clicked()
            {
                let settings = self.settings(timeline, playhead);
                self.job = Some(ExportJob::start(timeline.clone(), settings, self.adapter));
            }
        });
    }

    fn fields(&mut self, ui: &mut egui::Ui, timeline: &Timeline, playhead: f64) {
        egui::Grid::new("export-fields").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
            ui.label("Format");
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.video, true, "Video (H.264)");
                ui.radio_value(&mut self.video, false, "PNG frames");
            });
            ui.end_row();

            if self.video {
                let label = ui.label("File");
                ui.text_edit_singleline(&mut self.video_path).labelled_by(label.id);
            } else {
                let label = ui.label("Folder");
                ui.text_edit_singleline(&mut self.frames_path).labelled_by(label.id);
            }
            ui.end_row();

            let size = ui.label("Size");
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.width).range(1..=8192).suffix(" w"));
                ui.add(egui::DragValue::new(&mut self.height).range(1..=8192).suffix(" h"));
                egui::ComboBox::from_id_salt("export-size")
                    .selected_text("Presets")
                    .show_ui(ui, |ui| {
                        let scene = even_size(timeline.size);
                        let presets = [
                            ("Scene size", scene),
                            ("720p", (1280, 720)),
                            ("1080p", (1920, 1080)),
                            ("1440p", (2560, 1440)),
                            ("4K", (3840, 2160)),
                        ];
                        for (name, (w, h)) in presets {
                            if ui.selectable_label(false, format!("{name}  {w} x {h}")).clicked() {
                                (self.width, self.height) = (w, h);
                            }
                        }
                    })
                    .response
                    .labelled_by(size.id);
            });
            ui.end_row();

            let rate_label = ui.label("Frame rate");
            egui::ComboBox::from_id_salt("export-fps")
                .selected_text(format!("{} fps", self.fps))
                .show_ui(ui, |ui| {
                    for rate in RATES {
                        ui.selectable_value(&mut self.fps, rate, format!("{rate} fps"));
                    }
                })
                .response
                .labelled_by(rate_label.id);
            ui.end_row();

            if let Some(path) = timeline.soundtrack.as_ref().filter(|_| self.video) {
                ui.label("Sound");
                ui.checkbox(&mut self.sound, path.as_str()).on_hover_text(
                    "The scene's soundtrack, from the moment the first exported frame shows",
                );
                ui.end_row();
            }

            if self.video {
                ui.label("Quality");
                ui.add(egui::Slider::new(&mut self.crf, 0..=51).text("crf")).on_hover_text(
                    "x264 constant rate factor: lower is better, 16 is near lossless",
                );
                ui.end_row();
            }

            ui.label("Range");
            ui.vertical(|ui| {
                let duration = timeline.duration;
                ui.radio_value(
                    &mut self.span,
                    Span::Whole,
                    format!("Whole timeline, {duration:.2} s"),
                );
                ui.radio_value(
                    &mut self.span,
                    Span::FromPlayhead,
                    format!("From the playhead ({playhead:.2} s) to the end"),
                );
                let between = matches!(self.span, Span::Between(..));
                if ui.radio(between, "Between").clicked() && !between {
                    self.span = Span::Between(0.0, duration);
                }
                if let Span::Between(from, to) = &mut self.span {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(from)
                                .range(0.0..=duration)
                                .speed(0.01)
                                .suffix(" s"),
                        );
                        ui.label("and");
                        ui.add(
                            egui::DragValue::new(to).range(0.0..=duration).speed(0.01).suffix(" s"),
                        );
                    });
                }
            });
            ui.end_row();
        });
    }
}

/// The scene's size in pixels at one pixel per unit, rounded to even numbers for video.
fn even_size(scene: DVec2) -> (u32, u32) {
    let even = |x: f64| ((x.round().max(2.0) as u32) + 1) & !1;
    (even(scene.x), even(scene.y))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::editor::tests::timeline;

    #[test]
    fn settings_follow_the_fields() {
        let tl = timeline();
        let mut dialog = ExportDialog::new("hello");
        assert_eq!(
            dialog.settings(&tl, 0.0).target,
            Target::Video { path: "out/hello.mp4".into(), crf: 16 }
        );
        dialog.video = false;
        dialog.span = Span::FromPlayhead;
        let settings = dialog.settings(&tl, 1.5);
        assert_eq!(settings.target, Target::Frames("out/hello".into()));
        assert_eq!(settings.range, Some((1.5, f64::MAX)));
    }

    #[test]
    fn videos_carry_the_scene_soundtrack_unless_turned_off() {
        let mut tl = timeline();
        let mut dialog = ExportDialog::new("hello");
        dialog.scene_dir = PathBuf::from("scenes/hello");
        assert_eq!(dialog.settings(&tl, 0.0).soundtrack, None, "the scene has no sound");

        tl.soundtrack = Some("audio/theme.wav".into());
        let path = Path::new("scenes/hello").join("audio/theme.wav");
        assert_eq!(dialog.settings(&tl, 0.0).soundtrack, Some(path));
        dialog.sound = false;
        assert_eq!(dialog.settings(&tl, 0.0).soundtrack, None, "turned off");
        dialog.sound = true;
        dialog.video = false;
        assert_eq!(dialog.settings(&tl, 0.0).soundtrack, None, "PNG frames have no sound");
    }

    #[test]
    fn a_missing_soundtrack_is_named_before_anything_starts() {
        let mut tl = timeline();
        tl.soundtrack = Some("audio/missing.wav".into());
        let mut dialog = ExportDialog::new("hello");
        dialog.scene_dir = std::env::temp_dir().join("kinetic-no-such-scene");
        let problem = dialog.problem(&tl, 0.0).unwrap_or_default();
        assert!(problem.contains("missing.wav") && problem.contains("not a file"), "{problem}");
        dialog.sound = false;
        assert_eq!(dialog.problem(&tl, 0.0), None, "a silent video needs no soundtrack");
    }

    #[test]
    fn problems_are_named_before_anything_starts() {
        let tl = timeline();
        let mut dialog = ExportDialog::new("hello");
        assert_eq!(dialog.problem(&tl, 0.0), None);
        dialog.width = 1281;
        assert!(dialog.problem(&tl, 0.0).is_some_and(|p| p.contains("1282x720")));
        dialog.video = false;
        assert_eq!(dialog.problem(&tl, 0.0), None, "PNG frames take any size");
        dialog.span = Span::Between(1.501, 1.509);
        dialog.fps = 24.0;
        assert!(dialog.problem(&tl, 0.0).is_some_and(|p| p.contains("no frame")));
        dialog.frames_path = "  ".into();
        assert_eq!(dialog.problem(&tl, 0.0).as_deref(), Some("Choose where to write."));
    }

    #[test]
    fn opening_takes_the_scene_size_once() {
        let mut dialog = ExportDialog::new("hello");
        dialog.show_for(DVec2::new(333.0, 200.0));
        assert_eq!((dialog.width, dialog.height), (334, 200));
        dialog.width = 640;
        dialog.show_for(DVec2::new(1280.0, 720.0));
        assert_eq!(dialog.width, 640, "an open dialog keeps what was typed");
    }
}
