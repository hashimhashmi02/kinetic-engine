//! An export running on its own thread, so the editor stays responsive: it renders with
//! its own GPU device through `kinetic-export`, reports progress and can be cancelled.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use kinetic_core::Timeline;
use kinetic_export::{AdapterChoice, Export, ExportError, Frames, Gpu, Soundtrack, Target, Writer};

/// What to export.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ExportSettings {
    pub target: Target,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Seconds from and to, both included; the whole timeline when `None`.
    pub range: Option<(f64, f64)>,
    /// The sound file to put under a video, played from the moment its first frame shows.
    pub soundtrack: Option<PathBuf>,
}

impl ExportSettings {
    /// The frames these settings render from a timeline `duration` seconds long.
    pub fn frames(&self, duration: f64) -> Result<Frames, ExportError> {
        let frames = Frames::new(duration, self.fps)?;
        match self.range {
            Some((from, to)) => frames.range(from, to),
            None => Ok(frames),
        }
    }
}

/// How an export is going.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JobState {
    /// Getting the GPU and the output ready.
    Starting,
    Running {
        done: u64,
        total: u64,
        elapsed: Duration,
    },
    Done {
        frames: u64,
        took: Duration,
    },
    Failed(String),
    /// Stopped on request; a partly written video was removed.
    Cancelled,
}

impl JobState {
    /// Whether the job has stopped, one way or another.
    pub fn finished(&self) -> bool {
        matches!(self, Self::Done { .. } | Self::Failed(_) | Self::Cancelled)
    }
}

/// A running (or finished) export.
#[derive(Debug)]
pub(crate) struct ExportJob {
    state: Arc<Mutex<JobState>>,
    cancel: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    /// Where it writes.
    pub target: Target,
}

impl ExportJob {
    /// Starts exporting `timeline` with `settings` on the adapter `adapter` picks.
    pub fn start(timeline: Timeline, settings: ExportSettings, adapter: AdapterChoice) -> Self {
        let state = Arc::new(Mutex::new(JobState::Starting));
        let cancel = Arc::new(AtomicBool::new(false));
        let target = settings.target.clone();
        let thread = {
            let (state, cancel) = (state.clone(), cancel.clone());
            std::thread::spawn(move || {
                let set = |s: JobState| {
                    // A poisoned lock means the editor panicked; nobody is reading any more.
                    if let Ok(mut state) = state.lock() {
                        *state = s;
                    }
                };
                let started = Instant::now();
                let result = run(&timeline, &settings, adapter, &cancel, started, &set);
                set(match result {
                    Ok(frames) => JobState::Done { frames, took: started.elapsed() },
                    Err(ExportError::Cancelled) => {
                        if let Target::Video { path, .. } = &settings.target {
                            // Half a video is no use; frames already written are kept.
                            let _ = std::fs::remove_file(path);
                        }
                        JobState::Cancelled
                    }
                    Err(error) => JobState::Failed(error.to_string()),
                });
            })
        };
        Self { state, cancel, thread: Some(thread), target }
    }

    /// The latest progress.
    pub fn state(&self) -> JobState {
        self.state.lock().map(|s| s.clone()).unwrap_or(JobState::Failed("export crashed".into()))
    }

    /// Asks the export to stop after the frame it is on.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for ExportJob {
    fn drop(&mut self) {
        // Closing the editor stops an export rather than leaving ffmpeg running.
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run(
    timeline: &Timeline,
    settings: &ExportSettings,
    adapter: AdapterChoice,
    cancel: &AtomicBool,
    started: Instant,
    set: &dyn Fn(JobState),
) -> Result<u64, ExportError> {
    let frames = settings.frames(timeline.duration)?;
    let export = Export::new(timeline, frames, settings.width, settings.height)?;
    let gpu = Gpu::headless(adapter)?;
    // A range export hears the same stretch of the sound as it shows of the picture.
    let sound = settings
        .soundtrack
        .as_ref()
        .map(|path| Soundtrack { path: path.clone(), start: frames.time(frames.first()) });
    let (width, height, fps) = (settings.width, settings.height, settings.fps);
    let mut writer =
        Writer::open_with_soundtrack(&settings.target, width, height, fps, sound.as_ref())?;
    let total = frames.len();
    let mut done = 0;
    set(JobState::Running { done, total, elapsed: started.elapsed() });
    export.run(&gpu, |frame, rgba| {
        if cancel.load(Ordering::Relaxed) {
            return Err(ExportError::Cancelled);
        }
        writer.write(frame, rgba)?;
        done += 1;
        set(JobState::Running { done, total, elapsed: started.elapsed() });
        Ok(())
    })?;
    writer.finish()?;
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::tests::{gpu_turn, timeline};

    fn wait(job: &ExportJob) -> JobState {
        let deadline = Instant::now() + Duration::from_secs(120);
        loop {
            let state = job.state();
            if state.finished() || Instant::now() > deadline {
                return state;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn out(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kinetic-job-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn renders_png_frames_in_the_background() {
        let _turn = gpu_turn();
        let dir = out("frames");
        let settings = ExportSettings {
            target: Target::Frames(dir.clone()),
            width: 64,
            height: 36,
            fps: 10.0,
            range: Some((0.5, 1.0)),
            soundtrack: None,
        };
        let job = ExportJob::start(timeline(), settings, AdapterChoice::Software);
        match wait(&job) {
            JobState::Done { frames, .. } => assert_eq!(frames, 6),
            other => panic!("{other:?}"),
        }
        assert!(dir.join("frame_00005.png").is_file() && dir.join("frame_00010.png").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Whether ffmpeg and ffprobe run; CI sets `KINETIC_REQUIRE_FFMPEG=1` so they must.
    fn have_ffmpeg() -> bool {
        let works = |program: &str| {
            std::process::Command::new(program)
                .arg("-version")
                .output()
                .is_ok_and(|o| o.status.success())
        };
        let found = works("ffmpeg") && works("ffprobe");
        if !found {
            assert!(
                std::env::var("KINETIC_REQUIRE_FFMPEG").as_deref() != Ok("1"),
                "ffmpeg or ffprobe is missing and KINETIC_REQUIRE_FFMPEG=1"
            );
            eprintln!("SKIPPED: ffmpeg or ffprobe not found");
        }
        found
    }

    #[test]
    fn a_video_carries_the_soundtrack_from_its_first_frame() {
        if !have_ffmpeg() {
            return;
        }
        let _turn = gpu_turn();
        let dir = out("sound");
        std::fs::create_dir_all(&dir).expect("output folder");
        let tone = dir.join("tone.wav");
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=3"])
            .arg(&tone)
            .status()
            .expect("run ffmpeg");
        assert!(made.success());
        let video = dir.join("sound.mp4");
        let settings = ExportSettings {
            target: Target::Video { path: video.clone(), crf: 30 },
            width: 64,
            height: 36,
            fps: 10.0,
            range: Some((0.5, 2.0)),
            soundtrack: Some(tone),
        };
        let job = ExportJob::start(timeline(), settings, AdapterChoice::Software);
        match wait(&job) {
            JobState::Done { frames, .. } => assert_eq!(frames, 16),
            other => panic!("{other:?}"),
        }
        let probe = std::process::Command::new("ffprobe")
            .args(["-v", "error", "-select_streams", "a:0", "-show_entries"])
            .args(["stream=codec_name,duration", "-of", "default=nw=1"])
            .arg(&video)
            .output()
            .expect("run ffprobe");
        let report = String::from_utf8_lossy(&probe.stdout);
        assert!(report.contains("codec_name=aac"), "{report}");
        let seconds: f64 = report
            .lines()
            .find_map(|l| l.strip_prefix("duration="))
            .and_then(|d| d.parse().ok())
            .unwrap_or_default();
        assert!((seconds - 1.6).abs() < 0.05, "16 frames of sound, not {seconds} s");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bad_settings_fail_with_a_reason() {
        let _turn = gpu_turn();
        let settings = ExportSettings {
            target: Target::Video { path: out("odd").join("odd.mp4"), crf: 16 },
            width: 63,
            height: 36,
            fps: 30.0,
            range: None,
            soundtrack: None,
        };
        let job = ExportJob::start(timeline(), settings, AdapterChoice::Software);
        match wait(&job) {
            JobState::Failed(why) => assert!(why.contains("64x36"), "{why}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_cancelled_export_stops() {
        let _turn = gpu_turn();
        let dir = out("cancel");
        let settings = ExportSettings {
            target: Target::Frames(dir.clone()),
            width: 320,
            height: 180,
            fps: 1000.0,
            range: None,
            soundtrack: None,
        };
        let job = ExportJob::start(timeline(), settings, AdapterChoice::Software);
        job.cancel();
        assert_eq!(wait(&job), JobState::Cancelled);
        let written = std::fs::read_dir(&dir).map(|d| d.count()).unwrap_or(0);
        assert!(written < 2001, "stopped early: {written} of 2001 frames");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
