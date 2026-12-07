//! Where an export's frames go: one video file, or a folder of PNG files.

use std::path::{Path, PathBuf};

use crate::{ffmpeg_program, Encoder, ExportError, FrameTime, PngSequence, VideoSettings};

/// Where an export's frames go.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// One video file, encoded by ffmpeg at this x264 quality.
    Video {
        /// The file to write.
        path: PathBuf,
        /// x264's constant rate factor, 0 to 51: lower is sharper and bigger.
        crf: u8,
    },
    /// A folder of numbered PNG files.
    Frames(PathBuf),
}

impl Target {
    /// The file or folder written.
    pub fn path(&self) -> &Path {
        match self {
            Self::Video { path, .. } | Self::Frames(path) => path,
        }
    }
}

/// An open [`Target`] taking frames: a running encoder, or a PNG sequence.
#[derive(Debug)]
pub enum Writer {
    /// Frames piped to ffmpeg.
    Video(Encoder),
    /// Frames saved as PNG files.
    Frames(PngSequence),
}

impl Writer {
    /// Opens `target` for frames `width` x `height` pixels at `fps`. A video's folder is
    /// created if needed, and its settings are checked before ffmpeg starts.
    pub fn open(target: &Target, width: u32, height: u32, fps: f64) -> Result<Self, ExportError> {
        match target {
            Target::Video { path, crf } => {
                let settings = VideoSettings { width, height, fps, crf: *crf };
                settings.validate()?;
                if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
                    std::fs::create_dir_all(dir).map_err(|e| ExportError::io(dir, e))?;
                }
                Ok(Self::Video(Encoder::spawn(ffmpeg_program(), path, &settings)?))
            }
            Target::Frames(dir) => Ok(Self::Frames(PngSequence::create(dir, width, height)?)),
        }
    }

    /// Writes one frame, as [`Encoder::write_frame`] or [`PngSequence::write_frame`].
    pub fn write(&mut self, frame: FrameTime, rgba: &[u8]) -> Result<(), ExportError> {
        match self {
            Self::Video(encoder) => encoder.write_frame(rgba),
            Self::Frames(sequence) => sequence.write_frame(frame, rgba),
        }
    }

    /// Completes the output: waits for a video to be finished; PNG files are already
    /// complete.
    pub fn finish(self) -> Result<(), ExportError> {
        match self {
            Self::Video(encoder) => encoder.finish(),
            Self::Frames(_) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frames_target_writes_numbered_pngs() {
        let dir = std::env::temp_dir().join(format!("kinetic-target-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let target = Target::Frames(dir.clone());
        assert_eq!(target.path(), dir);
        let mut writer = Writer::open(&target, 2, 1, 30.0).expect("open");
        let pixels = [255, 0, 0, 255, 0, 0, 255, 255];
        writer.write(FrameTime { index: 7, time: 7.0 / 30.0 }, &pixels).expect("write");
        writer.finish().expect("finish");
        assert!(dir.join("frame_00007.png").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_video_target_checks_its_settings_before_starting_ffmpeg() {
        let target = Target::Video { path: "never/made.mp4".into(), crf: 16 };
        let error = Writer::open(&target, 333, 200, 30.0).expect_err("odd width");
        assert!(error.to_string().contains("334x200"), "{error}");
        assert!(!Path::new("never").exists(), "no folder is made for settings that fail");
    }
}
