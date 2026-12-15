//! The ffmpeg encoder against a real ffmpeg: files that play, colours that survive, and
//! failures that say why.
//!
//! These tests need ffmpeg and ffprobe on `PATH`. Without them they are skipped with a
//! notice, unless `KINETIC_REQUIRE_FFMPEG=1` (set in CI), which makes them fail instead.

use std::path::{Path, PathBuf};
use std::process::Command;

use kinetic_export::{
    decode_audio, ffmpeg_program, Encoder, ExportError, Soundtrack, VideoSettings,
};

fn have_ffmpeg() -> bool {
    let works = |program: &std::ffi::OsStr| {
        Command::new(program).arg("-version").output().is_ok_and(|o| o.status.success())
    };
    let found = works(&ffmpeg_program()) && works("ffprobe".as_ref());
    if !found {
        assert!(
            std::env::var("KINETIC_REQUIRE_FFMPEG").as_deref() != Ok("1"),
            "ffmpeg or ffprobe is missing and KINETIC_REQUIRE_FFMPEG=1"
        );
        eprintln!("SKIPPED: ffmpeg or ffprobe not found");
    }
    found
}

fn out_dir() -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ffmpeg");
    std::fs::create_dir_all(&dir).expect("create output dir");
    dir
}

fn solid(settings: &VideoSettings, rgb: [u8; 3]) -> Vec<u8> {
    let pixels = (settings.width * settings.height) as usize;
    std::iter::repeat_n([rgb[0], rgb[1], rgb[2], 255], pixels).flatten().collect()
}

fn probe(path: &Path) -> String {
    let output = Command::new("ffprobe")
        .args(["-v", "error", "-select_streams", "v:0", "-count_frames", "-show_entries"])
        .arg("stream=codec_name,width,height,pix_fmt,nb_read_frames,color_space,r_frame_rate")
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .output()
        .expect("run ffprobe");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).replace('\r', "")
}

#[test]
fn encodes_a_clip_that_ffprobe_reads_back() {
    if !have_ffmpeg() {
        return;
    }
    let path = out_dir().join("clip.mp4");
    let settings = VideoSettings { width: 96, height: 54, fps: 30.0, crf: 18 };
    let mut encoder = Encoder::spawn(ffmpeg_program(), &path, &settings).expect("spawn");
    for i in 0..45u8 {
        encoder.write_frame(&solid(&settings, [i * 5, 100, 255 - i * 5])).expect("frame");
    }
    encoder.finish().expect("finish");

    let info = probe(&path);
    for line in [
        "codec_name=h264",
        "width=96",
        "height=54",
        "pix_fmt=yuv420p",
        "color_space=bt709",
        "r_frame_rate=30/1",
        "nb_read_frames=45",
    ] {
        assert!(info.lines().any(|l| l == line), "missing {line} in\n{info}");
    }
}

/// A three-second 440 Hz tone at an eighth of full scale (RMS 0.088), made by ffmpeg as
/// `name`. Tests run in parallel, so each makes its own file rather than rewriting one that
/// another test is reading.
fn tone(name: &str) -> PathBuf {
    let path = out_dir().join(name);
    let made = Command::new(ffmpeg_program())
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=3"])
        .arg(&path)
        .status()
        .expect("run ffmpeg");
    assert!(made.success());
    path
}

/// The duration ffprobe reports for the audio stream, and the loudness (RMS) of each tenth
/// of a second of it.
fn audio(path: &Path) -> (f64, Vec<f32>) {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_name,duration",
        ])
        .args(["-of", "default=noprint_wrappers=1"])
        .arg(path)
        .output()
        .expect("run ffprobe");
    let info = String::from_utf8_lossy(&output.stdout).replace('\r', "");
    assert!(info.contains("codec_name=aac"), "no AAC stream in\n{info}");
    let duration = info
        .lines()
        .find_map(|l| l.strip_prefix("duration="))
        .and_then(|d| d.parse().ok())
        .expect("duration");
    let pcm = Command::new(ffmpeg_program())
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-map", "0:a:0", "-ac", "1", "-ar", "8000", "-f", "f32le", "pipe:1"])
        .output()
        .expect("decode audio");
    let samples: Vec<f32> =
        pcm.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let rms = samples
        .chunks(800)
        .map(|c| (c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt())
        .collect();
    (duration, rms)
}

#[test]
fn a_soundtrack_is_cut_or_padded_to_the_frames() {
    if !have_ffmpeg() {
        return;
    }
    let settings = VideoSettings { width: 32, height: 32, fps: 30.0, crf: 20 };
    let encode = |name: &str, sound: &Soundtrack| {
        let path = out_dir().join(name);
        let mut encoder =
            Encoder::spawn_with_soundtrack(ffmpeg_program(), &path, &settings, Some(sound))
                .expect("spawn");
        for _ in 0..30 {
            encoder.write_frame(&solid(&settings, [0, 0, 0])).expect("frame");
        }
        encoder.finish().expect("finish");
        audio(&path)
    };

    // One second of frames over a three-second tone: the tone is cut at one second.
    let (duration, rms) = encode("tone-cut.mp4", &Soundtrack::new(tone("tone-for-cut.wav")));
    assert!((duration - 1.0).abs() < 0.05, "{duration}");
    assert!(rms[1..9].iter().all(|&r| r > 0.05), "{rms:?}");

    // Starting 2.5 s in leaves half a second of tone, then silence to the last frame.
    let (duration, rms) =
        encode("tone-pad.mp4", &Soundtrack { path: tone("tone-for-pad.wav"), start: 2.5 });
    assert!((duration - 1.0).abs() < 0.05, "{duration}");
    assert!(rms[1..4].iter().all(|&r| r > 0.05), "{rms:?}");
    assert!(rms[6..9].iter().all(|&r| r < 0.005), "{rms:?}");
}

#[test]
fn colours_survive_the_round_trip() {
    if !have_ffmpeg() {
        return;
    }
    let path = out_dir().join("colour.mp4");
    let settings = VideoSettings { width: 64, height: 64, fps: 24.0, crf: 0 };
    let colours = [[200, 80, 40], [30, 160, 220], [242, 160, 61]];
    let mut encoder = Encoder::spawn(ffmpeg_program(), &path, &settings).expect("spawn");
    for rgb in colours {
        encoder.write_frame(&solid(&settings, rgb)).expect("frame");
    }
    encoder.finish().expect("finish");

    // Decode back to sRGB; the BT.709 tags tell ffmpeg which matrix to undo.
    let output = Command::new(ffmpeg_program())
        .args(["-v", "error", "-i"])
        .arg(&path)
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "pipe:1"])
        .output()
        .expect("decode");
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let frame = 64 * 64 * 3;
    assert_eq!(output.stdout.len(), frame * colours.len());
    for (k, want) in colours.iter().enumerate() {
        let centre = k * frame + (32 * 64 + 32) * 3;
        let got = &output.stdout[centre..centre + 3];
        for (g, w) in got.iter().zip(want) {
            assert!(g.abs_diff(*w) <= 3, "frame {k}: got {got:?}, rendered {want:?}");
        }
    }
}

#[test]
fn a_failing_ffmpeg_reports_what_it_said() {
    if !have_ffmpeg() {
        return;
    }
    let path = out_dir().join("no-such-folder").join("lost.mp4");
    let settings = VideoSettings { width: 32, height: 32, fps: 30.0, crf: 20 };
    let mut encoder = Encoder::spawn(ffmpeg_program(), &path, &settings).expect("spawn");
    let frame = solid(&settings, [0, 0, 0]);
    // ffmpeg gives up on the output and stops reading, so either a write or finish fails.
    let error = (0..200)
        .find_map(|_| encoder.write_frame(&frame).err())
        .unwrap_or_else(|| encoder.finish().expect_err("cannot write into a missing folder"));
    let message = error.to_string();
    assert!(matches!(error, ExportError::Ffmpeg(_)), "{message}");
    assert!(message.contains("lost.mp4"), "the log names the file it could not open: {message}");
}

#[test]
fn a_frame_of_the_wrong_size_is_refused() {
    if !have_ffmpeg() {
        return;
    }
    let path = out_dir().join("wrong-size.mp4");
    let settings = VideoSettings { width: 32, height: 32, fps: 30.0, crf: 20 };
    let mut encoder = Encoder::spawn(ffmpeg_program(), &path, &settings).expect("spawn");
    let error = encoder.write_frame(&[0; 16]).expect_err("too small");
    assert!(error.to_string().contains("4096"), "{error}");
    // Dropping the unfinished encoder stops ffmpeg instead of leaving it waiting.
    drop(encoder);
}

#[test]
fn a_sound_file_decodes_to_stereo_samples_at_the_rate_asked_for() {
    if !have_ffmpeg() {
        return;
    }
    let sound = decode_audio(&tone("tone-to-decode.wav"), 48_000).expect("decode the tone");
    assert_eq!(sound.rate, 48_000);
    assert_eq!(sound.frames(), 3 * 48_000, "three seconds");
    let (left, right): (Vec<f32>, Vec<f32>) =
        sound.stereo.as_chunks::<2>().0.iter().map(|f| (f[0], f[1])).unzip();
    assert_eq!(left, right, "a mono file plays on both sides");
    let rms = (left.iter().map(|s| s * s).sum::<f32>() / left.len() as f32).sqrt();
    assert!((rms - 0.088).abs() < 0.005, "an eighth of full scale on each side, not RMS {rms}");

    let at_8k = decode_audio(&tone("tone-to-resample.wav"), 8_000).expect("decode at 8 kHz");
    assert_eq!(at_8k.frames(), 3 * 8_000, "ffmpeg resamples");

    // Six channels, each its own tone: ffmpeg mixes them down to two.
    let surround = out_dir().join("surround.wav");
    let made = Command::new(ffmpeg_program())
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=1"])
        .args(["-af", "pan=5.1|c0=c0|c1=c0|c2=c0|c3=c0|c4=c0|c5=c0"])
        .arg(&surround)
        .status()
        .expect("run ffmpeg");
    assert!(made.success());
    let mixed = decode_audio(&surround, 48_000).expect("decode 5.1");
    assert_eq!(mixed.frames(), 48_000);
    assert!(mixed.stereo.iter().any(|s| s.abs() > 0.05), "the mix down has sound");
}

#[test]
fn a_file_without_sound_fails_with_what_ffmpeg_said() {
    if !have_ffmpeg() {
        return;
    }
    let path = out_dir().join("not-sound.txt");
    std::fs::write(&path, "no sound here").expect("write the file");
    match decode_audio(&path, 48_000) {
        Err(ExportError::Ffmpeg(why)) => assert!(why.contains("not-sound.txt"), "{why}"),
        other => panic!("expected an ffmpeg error, got {other:?}"),
    }
}
