//! `kinetic render`: builds a scene crate and exports it to a video or PNG frames.

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kinetic_core::Timeline;
use kinetic_export::{
    progress_line, AdapterChoice, Export, Frames, Gpu, Soundtrack, Target, VideoSettings, Writer,
};
use kinetic_reload::{load, SceneCrate};

pub const USAGE: &str =
    "usage: kinetic render <scene-dir> [-o <file.mp4> | --frames <dir>] [options]

options:
  -o, --output <file>   video file to write; the extension picks the container
                        (default: out/<scene-dir name>.mp4)
  --frames <dir>        write frame_00000.png, frame_00001.png, ... instead; needs no ffmpeg
  --fps <rate>          frames per second (default 60)
  --size <W>x<H>        image size in pixels (default: the scene's size)
  --crf <0-51>          x264 quality, lower is better (default 16)
  --range <from>..<to>  only the frames between these times in seconds; either end
                        may be left out, as in 2.5.. or ..4
  --audio <file>        the video's sound, instead of the scene's own soundtrack
  --no-audio            a silent video, even if the scene has a soundtrack

KINETIC_ADAPTER=software renders on the CPU; KINETIC_FFMPEG picks the ffmpeg program.";

const DEFAULT_FPS: f64 = 60.0;
const DEFAULT_CRF: u8 = 16;

/// Where a video's sound comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Sound {
    /// The soundtrack the scene names, if it names one.
    Scene,
    /// This file, whatever the scene says.
    File(PathBuf),
    /// None.
    Silent,
}

/// What `kinetic render` was asked to do.
#[derive(Debug, Clone, PartialEq)]
pub struct RenderArgs {
    pub scene: PathBuf,
    pub output: Target,
    pub fps: f64,
    pub size: Option<(u32, u32)>,
    pub range: Option<(f64, f64)>,
    pub sound: Sound,
}

/// Reads the arguments that follow `kinetic render`.
pub fn parse(args: &[&str]) -> Result<RenderArgs, String> {
    let mut scene = None;
    let (mut video, mut frames) = (None, None);
    let (mut fps, mut size, mut crf, mut range) = (DEFAULT_FPS, None, None, None);
    let (mut audio, mut silent) = (None, false);
    let mut rest = args.iter();
    while let Some(&arg) = rest.next() {
        let mut value = || rest.next().copied().ok_or_else(|| format!("{arg} needs a value"));
        match arg {
            "-o" | "--output" => video = Some(PathBuf::from(value()?)),
            "--frames" => frames = Some(PathBuf::from(value()?)),
            "--fps" => fps = parse_number(arg, value()?)?,
            "--size" => size = Some(parse_size(value()?)?),
            "--crf" => crf = Some(parse_number::<u8>(arg, value()?)?),
            "--range" => range = Some(parse_range(value()?)?),
            "--audio" => audio = Some(PathBuf::from(value()?)),
            "--no-audio" => silent = true,
            flag if flag.starts_with('-') && flag.len() > 1 => {
                return Err(format!("unknown option {flag}"));
            }
            path if scene.is_none() => scene = Some(PathBuf::from(path)),
            extra => return Err(format!("unexpected argument {extra}")),
        }
    }
    let scene = scene.ok_or(
        "render needs a scene directory, for example: kinetic render scenes/hello -o out/hello.mp4",
    )?;
    let sound = match (audio, silent) {
        (Some(_), true) => return Err("choose --audio or --no-audio, not both".into()),
        (Some(file), false) => Sound::File(file),
        (None, true) => Sound::Silent,
        (None, false) => Sound::Scene,
    };
    if frames.is_some() && matches!(sound, Sound::File(_)) {
        return Err("--audio needs a video; PNG frames have no sound".into());
    }
    let output = match (video, frames) {
        (Some(_), Some(_)) => return Err("choose one output: -o for a video or --frames".into()),
        (None, Some(_)) if crf.is_some() => {
            return Err("--crf sets video quality; PNG frames are lossless".into())
        }
        (None, Some(dir)) => Target::Frames(dir),
        (video, None) => {
            let path = match video {
                Some(path) => path,
                None => default_video(&scene)?,
            };
            if path.extension().is_none() {
                return Err(format!(
                    "{} has no extension; add one such as .mp4 so ffmpeg knows the format",
                    path.display()
                ));
            }
            let crf = crf.unwrap_or(DEFAULT_CRF);
            if crf > 51 {
                return Err(format!("--crf {crf} must be from 0 to 51"));
            }
            Target::Video { path, crf }
        }
    };
    Ok(RenderArgs { scene, output, fps, size, range, sound })
}

/// Where a video goes when no output is named: `out/<scene folder>.mp4` under the current
/// directory, so `kinetic render scenes/kin-film` writes `out/kin-film.mp4`.
fn default_video(scene: &Path) -> Result<PathBuf, String> {
    let name = scene.file_name().ok_or_else(|| {
        format!("name an output for {}: -o out/scene.mp4 or --frames out/scene", scene.display())
    })?;
    let mut file = name.to_os_string();
    file.push(".mp4");
    Ok(Path::new("out").join(file))
}

fn parse_number<T: std::str::FromStr>(flag: &str, text: &str) -> Result<T, String> {
    text.parse().map_err(|_| format!("{flag} {text} is not a valid number"))
}

pub(crate) fn parse_size(text: &str) -> Result<(u32, u32), String> {
    let bad = || format!("size {text} should look like 1920x1080");
    let (w, h) = text.split_once(['x', 'X']).ok_or_else(bad)?;
    let (w, h): (u32, u32) = (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?);
    if w == 0 || h == 0 {
        return Err(format!("size {text} has no pixels"));
    }
    Ok((w, h))
}

fn parse_range(text: &str) -> Result<(f64, f64), String> {
    let bad = || format!("range {text} should look like 1.5..4, 2.. or ..3 (seconds)");
    let (from, to) = text.split_once("..").ok_or_else(bad)?;
    let end = |s: &str, default: f64| -> Result<f64, String> {
        if s.is_empty() {
            Ok(default)
        } else {
            s.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or_else(bad)
        }
    };
    let (from, to) = (end(from, 0.0)?, end(to, f64::MAX)?);
    if from > to {
        return Err(format!("range {text} ends before it starts"));
    }
    Ok((from, to))
}

/// The scene's own size in pixels at one pixel per unit, rounded to even numbers as 4:2:0
/// video needs.
fn default_size(timeline: &Timeline) -> (u32, u32) {
    let even = |x: f64| ((x.round().max(2.0) as u32) + 1) & !1;
    (even(timeline.size.x), even(timeline.size.y))
}

/// The sound a video render gets: the scene's soundtrack (a path relative to its crate) or
/// the `--audio` file, starting at the first frame's time so a range hears its own stretch.
/// PNG frames get none.
fn soundtrack(args: &RenderArgs, timeline: &Timeline, frames: &Frames) -> Option<Soundtrack> {
    if !matches!(args.output, Target::Video { .. }) {
        return None;
    }
    let path = match &args.sound {
        Sound::Scene => args.scene.join(timeline.soundtrack.as_ref()?),
        Sound::File(path) => path.clone(),
        Sound::Silent => return None,
    };
    Some(Soundtrack { path, start: frames.time(frames.first()) })
}

/// Builds the scene crate in `dir` and loads its timeline.
pub fn load_scene(dir: &Path) -> Result<Timeline, String> {
    let scene = SceneCrate::open(dir).map_err(|e| e.to_string())?;
    eprintln!("building {}", dir.display());
    let library = scene
        .build(&SceneCrate::default_target_dir())
        .map_err(|e| format!("could not build {}:\n{e}", dir.display()))?;
    let scratch = std::env::temp_dir().join("kinetic").join("scratch");
    load(&library, &scratch).map_err(|e| format!("could not load {}: {e}", dir.display()))
}

/// Runs `kinetic render`.
pub fn run(args: &RenderArgs) -> Result<(), String> {
    // Check what can be checked before the scene build, which may take a while.
    Frames::new(0.0, args.fps).map_err(|e| e.to_string())?;
    if let (Some((width, height)), Target::Video { crf, .. }) = (args.size, &args.output) {
        VideoSettings { width, height, fps: args.fps, crf: *crf }
            .validate()
            .map_err(|e| e.to_string())?;
    }

    let timeline = load_scene(&args.scene)?;
    let mut frames = Frames::new(timeline.duration, args.fps).map_err(|e| e.to_string())?;
    if let Some((from, to)) = args.range {
        frames = frames.range(from, to).map_err(|e| e.to_string())?;
    }
    let soundtrack = soundtrack(args, &timeline, &frames);
    if let Some(sound) = &soundtrack {
        sound.validate().map_err(|e| e.to_string())?;
    }
    let (width, height) = args.size.unwrap_or_else(|| default_size(&timeline));
    let export = Export::new(&timeline, frames, width, height).map_err(|e| e.to_string())?;
    let gpu = Gpu::headless(AdapterChoice::from_env()).map_err(|e| e.to_string())?;
    let mut sink =
        Writer::open_with_soundtrack(&args.output, width, height, args.fps, soundtrack.as_ref())
            .map_err(|e| e.to_string())?;
    eprintln!(
        "rendering {} frames at {width}x{height}, {} fps, on {}",
        frames.len(),
        args.fps,
        gpu.adapter_name
    );
    if let Some(sound) = &soundtrack {
        eprintln!("with sound from {}", sound.path.display());
    }
    let started = Instant::now();
    let mut progress = Progress::new(frames.len(), std::io::stderr().is_terminal());
    let rendered = export.run(&gpu, |frame, rgba| {
        sink.write(frame, rgba)?;
        progress.tick();
        Ok(())
    });
    progress.finish();
    rendered.map_err(|e| e.to_string())?;
    sink.finish().map_err(|e| e.to_string())?;
    let wrote = args.output.path().display();
    eprintln!(
        "wrote {wrote}: {} frames ({:.2} s at {} fps) in {:.1} s",
        frames.len(),
        frames.len() as f64 / args.fps,
        args.fps,
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// A progress bar on stderr, redrawn in place at most ten times a second. Shown only on a
/// terminal, so logs and pipes get the start and end lines alone.
struct Progress {
    total: u64,
    done: u64,
    started: Instant,
    drawn: Option<Instant>,
    live: bool,
}

impl Progress {
    const EVERY: Duration = Duration::from_millis(100);

    fn new(total: u64, live: bool) -> Self {
        Self { total, done: 0, started: Instant::now(), drawn: None, live }
    }

    fn tick(&mut self) {
        self.done += 1;
        let now = Instant::now();
        let due = self.drawn.is_none_or(|at| now - at >= Self::EVERY);
        if self.live && (due || self.done == self.total) {
            let line = progress_line(self.done, self.total, now - self.started);
            let mut err = std::io::stderr().lock();
            // A progress line that cannot be drawn is not worth stopping the render for.
            let _ = write!(err, "\r{line}");
            let _ = err.flush();
            self.drawn = Some(now);
        }
    }

    /// Ends the bar's line, so whatever is printed next starts on its own.
    fn finish(&self) {
        if self.drawn.is_some() {
            eprintln!();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(args: &str) -> RenderArgs {
        parse(&args.split_whitespace().collect::<Vec<_>>()).expect("parses")
    }

    fn err(args: &str) -> String {
        parse(&args.split_whitespace().collect::<Vec<_>>()).expect_err("refused")
    }

    #[test]
    fn defaults_fill_in_what_is_not_given() {
        let args = ok("scenes/hello -o out/hello.mp4");
        assert_eq!(args.scene, PathBuf::from("scenes/hello"));
        assert_eq!(args.output, Target::Video { path: "out/hello.mp4".into(), crf: 16 });
        assert_eq!((args.fps, args.size, args.range), (60.0, None, None));
        assert_eq!(args.sound, Sound::Scene);
    }

    #[test]
    fn every_option_is_read() {
        let args =
            ok("--fps 30 scenes/text --size 1920x1080 --crf 20 --output a.mov --range 1.5..4");
        assert_eq!(args.scene, PathBuf::from("scenes/text"));
        assert_eq!(args.output, Target::Video { path: "a.mov".into(), crf: 20 });
        assert_eq!(args.fps, 30.0);
        assert_eq!(args.size, Some((1920, 1080)));
        assert_eq!(args.range, Some((1.5, 4.0)));
    }

    #[test]
    fn with_no_output_the_video_is_named_after_the_scene() {
        let args = ok("scenes/kin-film");
        let path = Path::new("out").join("kin-film.mp4");
        assert_eq!(args.output, Target::Video { path, crf: 16 });
        let trailing = ok("scenes/v1.2/ --crf 20");
        let path = Path::new("out").join("v1.2.mp4");
        assert_eq!(trailing.output, Target::Video { path, crf: 20 });
    }

    #[test]
    fn sound_comes_from_the_scene_a_file_or_nowhere() {
        assert_eq!(ok("s --audio song.wav").sound, Sound::File("song.wav".into()));
        assert_eq!(ok("s --no-audio").sound, Sound::Silent);
        assert_eq!(ok("s --frames f").sound, Sound::Scene, "frames ignore the scene's sound");
        assert!(err("s --audio a.wav --no-audio").contains("not both"));
        assert!(err("s --frames f --audio a.wav").contains("no sound"));
    }

    #[test]
    fn the_scene_soundtrack_is_relative_to_its_crate_and_starts_at_the_first_frame() {
        let mut scene = kinetic_core::Scene::new();
        scene.set_soundtrack("audio/theme.m4a");
        scene.wait(10.0);
        let timeline = scene.build();
        let frames = Frames::new(timeline.duration, 30.0).expect("frames");
        let later = frames.range(2.5, 4.0).expect("range");

        let args = ok("scenes/kite --range 2.5..4");
        let sound = soundtrack(&args, &timeline, &later).expect("a soundtrack");
        assert_eq!(sound.path, Path::new("scenes/kite").join("audio/theme.m4a"));
        assert_eq!(sound.start, 2.5);
        let file = soundtrack(&ok("s --audio x.wav"), &timeline, &frames).expect("the file");
        assert_eq!((file.path, file.start), (PathBuf::from("x.wav"), 0.0));
        assert_eq!(soundtrack(&ok("s --no-audio"), &timeline, &frames), None);
        assert_eq!(soundtrack(&ok("s --frames f"), &timeline, &frames), None);
        assert_eq!(soundtrack(&ok("s"), &kinetic_core::Scene::new().build(), &frames), None);
    }

    #[test]
    fn frames_go_to_a_folder() {
        let args = ok("scenes/hello --frames out/hello --size 333x201");
        assert_eq!(args.output, Target::Frames("out/hello".into()));
        assert_eq!(args.size, Some((333, 201)));
    }

    #[test]
    fn a_range_may_leave_out_either_end() {
        assert_eq!(ok("s -o a.mp4 --range 2..").range, Some((2.0, f64::MAX)));
        assert_eq!(ok("s -o a.mp4 --range ..3").range, Some((0.0, 3.0)));
    }

    #[test]
    fn mistakes_are_named() {
        assert!(err("-o a.mp4").contains("scene directory"));
        assert!(err("..").contains("-o out/scene.mp4"));
        assert!(err("s -o a.mp4 --frames f").contains("choose one"));
        assert!(err("s --frames f --crf 10").contains("lossless"));
        assert!(err("s -o out").contains("extension"));
        assert!(err("s -o a.mp4 --fps").contains("--fps needs a value"));
        assert!(err("s -o a.mp4 --fps fast").contains("not a valid number"));
        assert!(err("s -o a.mp4 --size 1920").contains("1920x1080"));
        assert!(err("s -o a.mp4 --size 0x10").contains("no pixels"));
        assert!(err("s -o a.mp4 --crf 300").contains("--crf"));
        assert!(err("s -o a.mp4 --crf 52").contains("0 to 51"));
        assert!(err("s -o a.mp4 --range 4..2").contains("ends before"));
        assert!(err("s -o a.mp4 --range 2").contains("1.5..4"));
        assert!(err("s -o a.mp4 --speed 2").contains("unknown option --speed"));
        assert!(err("s t -o a.mp4").contains("unexpected argument t"));
    }

    #[test]
    fn the_default_size_is_the_scene_rounded_to_even_pixels() {
        let mut timeline = kinetic_core::Scene::new().build();
        assert_eq!(default_size(&timeline), (1280, 720));
        timeline.size = kinetic_core::DVec2::new(333.4, 199.0);
        assert_eq!(default_size(&timeline), (334, 200));
    }
}
