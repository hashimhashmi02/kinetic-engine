//! Reading a sound file back as samples, through the same ffmpeg that mixes soundtracks into
//! videos, so a preview hears exactly what an export writes.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::ffmpeg::{failure_message, ffmpeg_program};
use crate::ExportError;

/// The sample rates [`decode_audio`] accepts, in frames per second.
pub const SAMPLE_RATES: std::ops::RangeInclusive<u32> = 8_000..=384_000;

/// A decoded sound: interleaved stereo samples (left, right, left, ...) at `rate` frames per
/// second, full scale at 1.0.
#[derive(Debug, Clone, PartialEq)]
pub struct Samples {
    /// Frames per second.
    pub rate: u32,
    /// Two samples per frame, left first.
    pub stereo: Vec<f32>,
}

impl Samples {
    /// How many stereo frames there are.
    pub fn frames(&self) -> usize {
        self.stereo.len() / 2
    }

    /// How long the sound lasts, in seconds.
    pub fn duration(&self) -> f64 {
        self.frames() as f64 / f64::from(self.rate)
    }
}

/// Decodes the first audio stream of `path` (anything ffmpeg reads) to stereo at `rate`
/// frames per second. Mono plays at full level on both sides, as a video's mono sound does;
/// more than two channels are mixed down to two by ffmpeg.
pub fn decode_audio(path: &Path, rate: u32) -> Result<Samples, ExportError> {
    if !SAMPLE_RATES.contains(&rate) {
        return Err(ExportError::Settings(format!(
            "sample rate {rate} must be between {} and {}",
            SAMPLE_RATES.start(),
            SAMPLE_RATES.end()
        )));
    }
    if !path.is_file() {
        return Err(ExportError::Settings(format!("sound {} is not a file", path.display())));
    }
    let (channels, samples) = wav(&run_ffmpeg(path, rate, false)?)?;
    let stereo = match channels {
        1 => samples.iter().flat_map(|&s| [s, s]).collect(),
        2 => samples,
        // ffmpeg knows every surround layout's downmix; ask it for two channels.
        _ => wav(&run_ffmpeg(path, rate, true)?)?.1,
    };
    Ok(Samples { rate, stereo })
}

/// Runs ffmpeg to decode `path` as a WAV of 32-bit floats at `rate`, in two channels when
/// `mix_down`, otherwise in the file's own.
fn run_ffmpeg(path: &Path, rate: u32, mix_down: bool) -> Result<Vec<u8>, ExportError> {
    let program = ffmpeg_program();
    let mut command = Command::new(&program);
    command.args(["-v", "error", "-nostdin", "-i"]).arg(path).args(["-map", "0:a:0"]);
    if mix_down {
        command.args(["-ac", "2"]);
    }
    let output = command
        .args(["-ar", &rate.to_string(), "-c:a", "pcm_f32le", "-f", "wav", "pipe:1"])
        .stdin(Stdio::null())
        .output()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => {
                ExportError::FfmpegMissing { program: program.to_string_lossy().into_owned() }
            }
            _ => ExportError::Ffmpeg(format!(
                "could not start {}: {error}",
                program.to_string_lossy()
            )),
        })?;
    if !output.status.success() {
        return Err(ExportError::Ffmpeg(failure_message(
            &format!("ffmpeg could not read the sound in {} ({})", path.display(), output.status),
            &String::from_utf8_lossy(&output.stderr),
        )));
    }
    Ok(output.stdout)
}

/// The channel count and samples of a WAV of 32-bit floats that ffmpeg wrote to a pipe. A
/// pipe cannot be rewound, so the data chunk's size is not filled in: it runs to the end.
/// A torn last frame is dropped.
fn wav(bytes: &[u8]) -> Result<(usize, Vec<f32>), ExportError> {
    let bad = |why: &str| ExportError::Ffmpeg(format!("ffmpeg wrote an unreadable WAV: {why}"));
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(bad("no RIFF header"));
    }
    let mut channels = None;
    let mut at: usize = 12;
    while let Some(header) = at.checked_add(8).and_then(|end| bytes.get(at..end)) {
        let (id, size) = header.split_at(4);
        let size = u32::from_le_bytes([size[0], size[1], size[2], size[3]]) as usize;
        let body = at + 8;
        if id == b"data" {
            let channels = channels.ok_or_else(|| bad("data before fmt"))?;
            let mut samples: Vec<f32> =
                bytes[body..].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            samples.truncate(samples.len() - samples.len() % channels);
            return Ok((channels, samples));
        }
        if id == b"fmt " {
            let count = bytes.get(body + 2..body + 4).ok_or_else(|| bad("short fmt chunk"))?;
            channels = Some(usize::from(u16::from_le_bytes([count[0], count[1]])).max(1));
        }
        // Chunks are padded to an even length.
        at = body.saturating_add(size).saturating_add(size % 2);
    }
    Err(bad("no data chunk"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A WAV as ffmpeg pipes it: `channels` of floats, a LIST chunk of odd length before the
    /// data, and the data chunk's size left unknown.
    fn piped_wav(channels: u16, samples: &[f32]) -> Vec<u8> {
        let mut bytes = b"RIFF\xff\xff\xff\xffWAVEfmt ".to_vec();
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(3u16.to_le_bytes());
        bytes.extend(channels.to_le_bytes());
        bytes.extend([0; 12]);
        bytes.extend(b"LIST");
        bytes.extend(3u32.to_le_bytes());
        bytes.extend(b"abc\0");
        bytes.extend(b"data\xff\xff\xff\xff");
        bytes.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        bytes
    }

    #[test]
    fn a_piped_wav_gives_its_channels_and_whole_frames() {
        let (channels, samples) = wav(&piped_wav(1, &[0.5, -0.25])).expect("mono");
        assert_eq!((channels, samples), (1, vec![0.5, -0.25]));
        let (channels, samples) = wav(&piped_wav(2, &[0.5, -0.25, 1.0])).expect("stereo");
        assert_eq!((channels, samples), (2, vec![0.5, -0.25]), "the torn frame is dropped");
        let sound = Samples { rate: 4, stereo: vec![0.0; 12] };
        assert_eq!((sound.frames(), sound.duration()), (6, 1.5));
    }

    #[test]
    fn a_broken_wav_is_an_error_not_a_panic() {
        let whole = piped_wav(2, &[0.5, 0.5]);
        for broken in [&b"nonsense"[..], &whole[..12], &whole[..22], b"RIFF\0\0\0\0WAVEdata\0"] {
            assert!(wav(broken).is_err(), "{broken:?}");
        }
        let mut huge = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        huge.extend(u32::MAX.to_le_bytes());
        assert!(wav(&huge).is_err(), "a chunk size past the end");
    }

    #[test]
    fn a_bad_rate_or_a_missing_file_fails_before_ffmpeg_runs() {
        let missing = Path::new("no/such/sound.wav");
        let error = decode_audio(missing, 100).map(|_| ()).unwrap_err().to_string();
        assert!(error.contains("sample rate 100"), "{error}");
        let error = decode_audio(missing, 48_000).map(|_| ()).unwrap_err().to_string();
        assert!(error.contains("sound.wav is not a file"), "{error}");
    }
}
