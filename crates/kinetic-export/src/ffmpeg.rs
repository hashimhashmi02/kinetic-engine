//! Encoding frames to H.264 with an ffmpeg child process.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::thread::JoinHandle;

use crate::ExportError;

/// The ffmpeg program to run: `KINETIC_FFMPEG` when set, otherwise `ffmpeg` from `PATH`.
pub fn ffmpeg_program() -> OsString {
    std::env::var_os("KINETIC_FFMPEG").unwrap_or_else(|| "ffmpeg".into())
}

/// What to encode: the size and rate of the incoming frames and the quality to keep.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSettings {
    /// Width in pixels; must be even for 4:2:0 video.
    pub width: u32,
    /// Height in pixels; must be even for 4:2:0 video.
    pub height: u32,
    /// Frames per second.
    pub fps: f64,
    /// x264 constant rate factor, 0 (lossless) to 51 (worst). 16 is visually lossless for
    /// flat-coloured motion graphics.
    pub crf: u8,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self { width: 1280, height: 720, fps: 60.0, crf: 16 }
    }
}

impl VideoSettings {
    /// Checks the settings before anything is started.
    pub fn validate(&self) -> Result<(), ExportError> {
        let (w, h) = (self.width, self.height);
        if w == 0 || h == 0 || w % 2 == 1 || h % 2 == 1 {
            return Err(ExportError::Settings(format!(
                "video needs an even, non-zero width and height; got {w}x{h}. Try {}x{}, or \
                 write PNG frames instead",
                (w + 1) & !1,
                (h + 1) & !1
            )));
        }
        if !(self.fps.is_finite() && self.fps > 0.0) {
            return Err(ExportError::Settings(format!("frame rate {} must be above 0", self.fps)));
        }
        if self.crf > 51 {
            return Err(ExportError::Settings(format!(
                "quality (crf) {} must be from 0 to 51",
                self.crf
            )));
        }
        Ok(())
    }

    /// The ffmpeg arguments that read raw frames from stdin and write `output`.
    ///
    /// Frames come in as sRGB RGBA8 and leave as BT.709 limited-range 4:2:0 H.264, tagged
    /// as such, so players show the colours that were rendered.
    pub fn args(&self, output: &Path) -> Vec<OsString> {
        self.args_with_soundtrack(output, None)
    }

    /// As [`VideoSettings::args`], with `soundtrack` as the video's sound: AAC, starting
    /// `soundtrack.start` seconds into the file, padded with silence or cut so it lasts
    /// exactly as long as the frames.
    pub fn args_with_soundtrack(
        &self,
        output: &Path,
        soundtrack: Option<&Soundtrack>,
    ) -> Vec<OsString> {
        let size = format!("{}x{}", self.width, self.height);
        let strings = |items: &[&str]| items.iter().map(OsString::from).collect::<Vec<_>>();
        let mut args = strings(&[
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            &size,
            "-framerate",
            &self.fps.to_string(),
            "-i",
            "pipe:0",
        ]);
        if let Some(sound) = soundtrack {
            if sound.start > 0.0 {
                args.extend(strings(&["-ss", &sound.start.to_string()]));
            }
            args.push("-i".into());
            args.push(sound.path.as_os_str().to_owned());
            args.extend(strings(&["-map", "0:v:0", "-map", "1:a:0"]));
        }
        args.extend(strings(&[
            "-vf",
            "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p",
            "-c:v",
            "libx264",
            "-preset",
            "medium",
            "-crf",
            &self.crf.to_string(),
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            "-color_range",
            "tv",
            "-movflags",
            "+faststart",
        ]));
        if soundtrack.is_some() {
            // apad makes the sound at least as long as the frames, -shortest stops it there.
            args.extend(strings(&["-c:a", "aac", "-b:a", "192k", "-af", "apad", "-shortest"]));
        }
        args.push(output.as_os_str().to_owned());
        args
    }
}

/// A sound file to play under a video.
#[derive(Debug, Clone, PartialEq)]
pub struct Soundtrack {
    /// The file: anything ffmpeg reads that has an audio stream (WAV, FLAC, AAC, MP3, Ogg).
    pub path: PathBuf,
    /// Where in the file the video's first frame falls, in seconds, so a render of a later
    /// stretch of a scene hears the same moment of its sound.
    pub start: f64,
}

impl Soundtrack {
    /// `path`, played from its beginning.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), start: 0.0 }
    }

    /// Checks the file is there and the start is a time, before ffmpeg starts.
    pub fn validate(&self) -> Result<(), ExportError> {
        if !self.path.is_file() {
            return Err(ExportError::Settings(format!(
                "soundtrack {} is not a file",
                self.path.display()
            )));
        }
        if !(self.start.is_finite() && self.start >= 0.0) {
            return Err(ExportError::Settings(format!(
                "soundtrack start {} must be 0 or later",
                self.start
            )));
        }
        Ok(())
    }
}

/// A running ffmpeg that turns raw frames written to it into a video file.
///
/// Write every frame with [`Encoder::write_frame`], then call [`Encoder::finish`] to wait
/// for the file to be complete. Dropping an unfinished encoder stops ffmpeg.
#[derive(Debug)]
pub struct Encoder {
    child: Child,
    stdin: Option<ChildStdin>,
    log: Option<JoinHandle<String>>,
    frame_bytes: usize,
    output: PathBuf,
}

impl Encoder {
    /// Starts `program` (usually [`ffmpeg_program`]) encoding to `output`.
    pub fn spawn(
        program: impl AsRef<std::ffi::OsStr>,
        output: &Path,
        settings: &VideoSettings,
    ) -> Result<Self, ExportError> {
        Self::spawn_with_soundtrack(program, output, settings, None)
    }

    /// As [`Encoder::spawn`], with `soundtrack` mixed in as the video's sound.
    pub fn spawn_with_soundtrack(
        program: impl AsRef<std::ffi::OsStr>,
        output: &Path,
        settings: &VideoSettings,
        soundtrack: Option<&Soundtrack>,
    ) -> Result<Self, ExportError> {
        settings.validate()?;
        if let Some(sound) = soundtrack {
            sound.validate()?;
        }
        let program = program.as_ref();
        let mut child = Command::new(program)
            .args(settings.args_with_soundtrack(output, soundtrack))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::NotFound => {
                    ExportError::FfmpegMissing { program: program.to_string_lossy().into_owned() }
                }
                _ => ExportError::Ffmpeg(format!(
                    "could not start {}: {error}",
                    program.to_string_lossy()
                )),
            })?;
        // Read the log as it comes, so a chatty ffmpeg never blocks on a full pipe.
        let log = child.stderr.take().map(|stderr| {
            std::thread::spawn(move || String::from_utf8_lossy(&drain(stderr)).into_owned())
        });
        Ok(Self {
            stdin: child.stdin.take(),
            child,
            log,
            frame_bytes: settings.width as usize * settings.height as usize * 4,
            output: output.to_path_buf(),
        })
    }

    /// Sends one frame: tightly packed sRGB RGBA8 rows, top to bottom, of the size the
    /// encoder was started with.
    pub fn write_frame(&mut self, rgba: &[u8]) -> Result<(), ExportError> {
        if rgba.len() != self.frame_bytes {
            return Err(ExportError::Settings(format!(
                "frame has {} bytes; the video expects {}",
                rgba.len(),
                self.frame_bytes
            )));
        }
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(ExportError::Ffmpeg("ffmpeg's input is already closed".into()));
        };
        if let Err(error) = stdin.write_all(rgba) {
            // ffmpeg stopped reading, almost always because it failed; its log says why.
            return Err(self.failure(&format!("ffmpeg stopped taking frames ({error})")));
        }
        Ok(())
    }

    /// Closes ffmpeg's input and waits for it to write the end of the file.
    pub fn finish(mut self) -> Result<(), ExportError> {
        drop(self.stdin.take());
        let status = self
            .child
            .wait()
            .map_err(|e| ExportError::Ffmpeg(format!("could not wait for ffmpeg: {e}")))?;
        let log = self.take_log();
        if status.success() {
            Ok(())
        } else {
            Err(ExportError::Ffmpeg(failure_message(
                &format!("ffmpeg could not write {} ({status})", self.output.display()),
                &log,
            )))
        }
    }

    /// Stops ffmpeg after a failed write and collects what it said.
    fn failure(&mut self, what: &str) -> ExportError {
        drop(self.stdin.take());
        let status = self.child.wait().map(|s| format!(", {s}")).unwrap_or_default();
        let log = self.take_log();
        ExportError::Ffmpeg(failure_message(&format!("{what}{status}"), &log))
    }

    fn take_log(&mut self) -> String {
        self.log.take().and_then(|log| log.join().ok()).unwrap_or_default()
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        if self.stdin.is_some() {
            // Never finished: stop ffmpeg rather than leave it waiting for frames.
            drop(self.stdin.take());
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// Reads a pipe until it closes or fails, keeping what arrived.
///
/// This is a loop over `read` rather than `read_to_end` on purpose. On Windows, std
/// implements `read_to_end` for a child's pipe as a synchronous read on a handle opened for
/// asynchronous I/O; when the read has to wait, as it does for an ffmpeg that stays quiet
/// for the whole encode, that can abort the process with "operation failed to complete
/// synchronously". `read` takes the asynchronous path and waits safely.
fn drain(mut pipe: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => bytes.extend_from_slice(&chunk[..n]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            // The log is only used to explain a failure, so a broken pipe ends it.
            Err(_) => break,
        }
    }
    bytes
}

pub(crate) fn failure_message(what: &str, log: &str) -> String {
    let log = log.trim();
    if log.is_empty() {
        what.to_owned()
    } else {
        format!("{what}:\n{log}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drain_reads_until_the_pipe_closes_and_keeps_what_came_before_an_error() {
        let long: Vec<u8> = (0..10_000).map(|i| (i % 251) as u8).collect();
        assert_eq!(drain(&long[..]), long);
        assert!(drain(std::io::empty()).is_empty());

        /// Gives `left` bytes, is interrupted once, then fails.
        struct Flaky {
            left: usize,
            interrupted: bool,
        }
        impl Read for Flaky {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                if !self.interrupted {
                    self.interrupted = true;
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                if self.left == 0 {
                    return Err(std::io::ErrorKind::BrokenPipe.into());
                }
                let n = self.left.min(buf.len()).min(3);
                buf[..n].fill(b'x');
                self.left -= n;
                Ok(n)
            }
        }
        assert_eq!(drain(Flaky { left: 7, interrupted: false }), b"xxxxxxx");
    }

    #[test]
    fn odd_sizes_are_refused_with_a_suggestion() {
        let settings = VideoSettings { width: 333, height: 200, ..Default::default() };
        let error = settings.validate().expect_err("odd width");
        assert!(error.to_string().contains("334x200"), "{error}");
        assert!(VideoSettings { width: 0, ..Default::default() }.validate().is_err());
    }

    #[test]
    fn quality_and_rate_are_checked() {
        assert!(VideoSettings { crf: 52, ..Default::default() }.validate().is_err());
        assert!(VideoSettings { fps: 0.0, ..Default::default() }.validate().is_err());
        assert!(VideoSettings::default().validate().is_ok());
    }

    #[test]
    fn arguments_describe_the_raw_input_and_tag_the_output() {
        let settings = VideoSettings { width: 640, height: 360, fps: 30.0, crf: 20 };
        let args: Vec<String> = settings
            .args(Path::new("out.mp4"))
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        let joined = args.join(" ");
        assert!(joined.contains("-f rawvideo -pix_fmt rgba -s 640x360 -framerate 30 -i pipe:0"));
        assert!(joined.contains("-crf 20"));
        assert!(joined.contains("-colorspace bt709"));
        assert_eq!(args.last().map(String::as_str), Some("out.mp4"));
    }

    #[test]
    fn a_soundtrack_is_a_second_input_mapped_to_aac_and_cut_to_the_frames() {
        let settings = VideoSettings { width: 640, height: 360, fps: 30.0, crf: 20 };
        let joined = |sound: &Soundtrack| {
            settings
                .args_with_soundtrack(Path::new("out.mp4"), Some(sound))
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let later = joined(&Soundtrack { path: "song.wav".into(), start: 2.5 });
        assert!(later.contains("-i pipe:0 -ss 2.5 -i song.wav -map 0:v:0 -map 1:a:0"), "{later}");
        assert!(later.contains("-c:a aac") && later.contains("-af apad -shortest"), "{later}");
        assert!(later.ends_with("out.mp4"));
        assert!(!joined(&Soundtrack::new("song.wav")).contains("-ss"));
        assert_eq!(
            settings.args_with_soundtrack(Path::new("a.mp4"), None),
            settings.args(Path::new("a.mp4"))
        );
    }

    #[test]
    fn a_soundtrack_must_exist_and_start_at_a_time() {
        let missing = Soundtrack::new("no/such/sound.wav").validate().expect_err("missing");
        assert!(missing.to_string().contains("sound.wav"), "{missing}");
        let here = Soundtrack { path: "Cargo.toml".into(), start: -1.0 };
        assert!(here.validate().expect_err("negative").to_string().contains("-1"));
        assert!(Soundtrack { start: f64::NAN, ..here.clone() }.validate().is_err());
        assert!(Soundtrack { start: 3.0, ..here }.validate().is_ok());
    }

    #[test]
    fn a_missing_program_is_reported_as_missing() {
        let error = Encoder::spawn(
            "kinetic-no-such-ffmpeg",
            Path::new("never.mp4"),
            &VideoSettings::default(),
        )
        .expect_err("no such program");
        assert!(matches!(error, ExportError::FfmpegMissing { .. }), "{error}");
        assert!(error.to_string().contains("kinetic-no-such-ffmpeg"), "{error}");
    }
}
