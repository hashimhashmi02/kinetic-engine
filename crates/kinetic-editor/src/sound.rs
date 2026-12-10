//! The preview's sound: the scene's soundtrack, played through the system's audio output in
//! step with the playhead.
//!
//! The playhead stays the only clock that decides what is drawn. Audio runs on the output
//! device's own clock, in a callback, so every frame the editor tells it where the playhead
//! is and moves it there when the two have drifted apart (a seek, a loop, a slow frame).
//! After every move the sound fades in over a few milliseconds, so jumps never click.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use kinetic_export::{decode_audio, ExportError, Samples};

/// How far, in seconds of scene time per 1x of speed, the sound may wander from the playhead
/// while playing before it is moved back. The playhead moves once per drawn frame and the
/// device takes sound a buffer at a time, so the two are always a little apart.
const TOLERANCE: f64 = 0.08;

/// How long fades in and out take, in seconds.
const FADE: f64 = 0.01;

/// Whether the scene's sound can be heard, for the transport bar.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) enum SoundState {
    /// The scene names no soundtrack.
    #[default]
    Silent,
    /// The soundtrack is being decoded.
    Loading,
    /// The soundtrack plays with the playhead.
    Ready,
    /// There is a soundtrack but it cannot be heard, and why.
    Failed(String),
}

/// The callback's own state: where it is in the clip and how loud it is right now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Voice {
    /// Position in the clip, in frames.
    pub cursor: f64,
    /// 0 is silent, 1 full level.
    pub gain: f32,
    /// How much `gain` may change per frame.
    ramp: f32,
}

impl Voice {
    /// Silent, at the start, fading over [`FADE`] at `rate` frames per second.
    pub fn new(rate: u32) -> Self {
        Self { cursor: 0.0, gain: 0.0, ramp: (1.0 / (f64::from(rate.max(1)) * FADE)) as f32 }
    }
}

/// Fills `out`, `channels` interleaved samples per frame, from `clip` starting at
/// `voice.cursor` and moving `step` clip frames per output frame (the playback speed), while
/// the gain eases toward `target`. Outside the clip is silence. A mono output gets both sides
/// mixed; outputs with more than two channels get left and right on the first two.
pub(crate) fn render(
    out: &mut [f32],
    channels: usize,
    clip: Option<&Samples>,
    voice: &mut Voice,
    step: f64,
    target: f32,
) {
    for frame in out.chunks_mut(channels.max(1)) {
        voice.gain = if voice.gain < target {
            (voice.gain + voice.ramp).min(target)
        } else {
            (voice.gain - voice.ramp).max(target)
        };
        let (left, right) = match clip {
            Some(clip) if voice.gain > 0.0 => at(clip, voice.cursor),
            _ => (0.0, 0.0),
        };
        let (left, right) = (left * voice.gain, right * voice.gain);
        match frame {
            [mono] => *mono = (left + right) * 0.5,
            [l, r, rest @ ..] => {
                (*l, *r) = (left, right);
                rest.fill(0.0);
            }
            [] => {}
        }
        voice.cursor += step;
    }
}

/// The clip's sound at fractional frame `position`, between its two nearest frames.
fn at(clip: &Samples, position: f64) -> (f32, f32) {
    let frame = |i: f64| -> (f32, f32) {
        if i < 0.0 || i >= clip.frames() as f64 {
            return (0.0, 0.0);
        }
        let i = i as usize * 2;
        (clip.stereo[i], clip.stereo[i + 1])
    };
    let below = position.floor();
    let mix = (position - below) as f32;
    let (a, b) = (frame(below), frame(below + 1.0));
    (a.0 + (b.0 - a.0) * mix, a.1 + (b.1 - a.1) * mix)
}

/// Where the sound should jump to, if anywhere, when it is at `heard` seconds and the
/// playhead at `time`. Paused, it sits exactly on the playhead, ready to start from there.
pub(crate) fn resync(heard: f64, time: f64, playing: bool, speed: f64) -> Option<f64> {
    let tolerance = if playing { TOLERANCE * speed.max(1.0) } else { 1e-4 };
    ((heard - time).abs() > tolerance).then_some(time)
}

/// What the editor tells the audio callback, frame by frame.
#[derive(Debug)]
struct Shared {
    clip: Mutex<Option<Arc<Samples>>>,
    /// Position in the clip in frames, as `f64` bits. The callback advances it; the editor
    /// moves it when it has drifted.
    cursor: AtomicU64,
    /// Clip frames per output frame, as `f64` bits: the playback speed, 0 when paused.
    step: AtomicU64,
    /// Playing and not muted.
    audible: AtomicBool,
}

/// An open audio output playing whatever clip it is given, where the editor says.
pub(crate) struct Player {
    _stream: cpal::Stream,
    shared: Arc<Shared>,
    rate: u32,
}

impl std::fmt::Debug for Player {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Player").field("rate", &self.rate).finish_non_exhaustive()
    }
}

impl Player {
    /// Opens the system's default output at its own rate and layout, silent until told to
    /// play.
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| "there is no audio output".to_owned())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("the audio output cannot be used: {e}"))?;
        let config: StreamConfig = supported.config();
        let shared = Arc::new(Shared {
            clip: Mutex::new(None),
            cursor: AtomicU64::new(0f64.to_bits()),
            step: AtomicU64::new(0f64.to_bits()),
            audible: AtomicBool::new(false),
        });
        let stream = match supported.sample_format() {
            SampleFormat::F32 => stream::<f32>(&device, &config, shared.clone()),
            SampleFormat::F64 => stream::<f64>(&device, &config, shared.clone()),
            SampleFormat::I16 => stream::<i16>(&device, &config, shared.clone()),
            SampleFormat::I32 => stream::<i32>(&device, &config, shared.clone()),
            SampleFormat::U16 => stream::<u16>(&device, &config, shared.clone()),
            SampleFormat::I8 => stream::<i8>(&device, &config, shared.clone()),
            SampleFormat::U8 => stream::<u8>(&device, &config, shared.clone()),
            other => return Err(format!("the audio output takes {other} samples")),
        }
        .map_err(|e| format!("the audio output cannot be opened: {e}"))?;
        stream.play().map_err(|e| format!("the audio output will not start: {e}"))?;
        Ok(Self { _stream: stream, shared, rate: config.sample_rate })
    }

    /// The output's sample rate, which clips must be decoded at.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Plays `clip` from now on, or nothing.
    pub fn set_clip(&self, clip: Option<Arc<Samples>>) {
        *self.shared.clip.lock().unwrap_or_else(PoisonError::into_inner) = clip;
    }

    /// Follows the playhead at `time` seconds: playing at `speed`, heard when `audible`.
    pub fn follow(&self, time: f64, playing: bool, speed: f64, audible: bool) {
        let rate = f64::from(self.rate);
        let step = if playing { speed } else { 0.0 };
        self.shared.step.store(step.to_bits(), Ordering::Relaxed);
        self.shared.audible.store(playing && audible, Ordering::Relaxed);
        let heard = f64::from_bits(self.shared.cursor.load(Ordering::Acquire)) / rate;
        if let Some(to) = resync(heard, time, playing, speed) {
            self.shared.cursor.store((to * rate).to_bits(), Ordering::Release);
        }
    }
}

/// An output stream of samples of type `T`, rendering from `shared`.
fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let mut voice = Voice::new(config.sample_rate);
    let mut mixed: Vec<f32> = Vec::new();
    let mut last = shared.cursor.load(Ordering::Acquire);
    device.build_output_stream(
        *config,
        move |out: &mut [T], _| {
            let bits = shared.cursor.load(Ordering::Acquire);
            if bits != last {
                // The editor moved the sound: start again from silence rather than click.
                voice.gain = 0.0;
            }
            voice.cursor = f64::from_bits(bits);
            // The editor only holds the lock to swap clips; meanwhile, a buffer of silence.
            let clip = shared.clip.try_lock().ok().and_then(|clip| clip.clone());
            let step = f64::from_bits(shared.step.load(Ordering::Relaxed));
            let target = if shared.audible.load(Ordering::Relaxed) { 1.0 } else { 0.0 };
            mixed.resize(out.len(), 0.0);
            render(&mut mixed, channels, clip.as_deref(), &mut voice, step, target);
            for (out, &sample) in out.iter_mut().zip(&mixed) {
                *out = T::from_sample(sample);
            }
            let next = voice.cursor.to_bits();
            // If the editor moved the sound meanwhile its position wins, and the next buffer
            // sees the move.
            let moved =
                shared.cursor.compare_exchange(bits, next, Ordering::AcqRel, Ordering::Acquire);
            last = if moved.is_ok() { next } else { bits };
        },
        |error| {
            if !matches!(error.kind(), cpal::ErrorKind::Xrun) {
                eprintln!("kinetic: sound: {error}");
            }
        },
        None,
    )
}

/// The soundtrack the editor wants heard: which file, decoding it, and the output it plays
/// on, opened the first time a scene has sound.
#[derive(Debug, Default)]
pub(crate) struct Sound {
    player: Option<Result<Player, String>>,
    /// The file asked for, and when it was last changed, so a reload that leaves it alone
    /// does not decode it again.
    wanted: Option<(PathBuf, Option<SystemTime>)>,
    pending: Option<Receiver<Result<Samples, ExportError>>>,
    pub state: SoundState,
}

impl Sound {
    /// Plays `path` from now on, or nothing. Decoding happens on its own thread.
    pub fn want(&mut self, path: Option<PathBuf>) {
        let Some(path) = path else {
            self.stop(SoundState::Silent);
            return;
        };
        let changed = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let key = Some((path.clone(), changed));
        if self.wanted == key && !matches!(self.state, SoundState::Failed(_)) {
            return;
        }
        self.wanted = key;
        let player = self.player.get_or_insert_with(Player::open);
        let rate = match player {
            Ok(player) => player.rate(),
            Err(why) => {
                let why = why.clone();
                self.stop(SoundState::Failed(why));
                return;
            }
        };
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            // Only fails when a newer soundtrack replaced this one; then nobody listens.
            let _ = send.send(decode_audio(&path, rate));
        });
        self.pending = Some(receive);
        self.state = SoundState::Loading;
    }

    /// Picks up a finished decode, then follows the playhead.
    pub fn update(&mut self, time: f64, playing: bool, speed: f64, muted: bool) {
        if let Some(pending) = &self.pending {
            let done = match pending.try_recv() {
                Ok(Ok(samples)) => Some(Ok(samples)),
                Ok(Err(error)) => Some(Err(error.to_string())),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err("decoding stopped".to_owned())),
            };
            match done {
                Some(Ok(samples)) => {
                    self.pending = None;
                    if let Some(Ok(player)) = &self.player {
                        player.set_clip(Some(Arc::new(samples)));
                    }
                    self.state = SoundState::Ready;
                }
                Some(Err(why)) => {
                    eprintln!("kinetic: the soundtrack cannot play: {why}");
                    self.stop(SoundState::Failed(why));
                }
                None => {}
            }
        }
        if let Some(Ok(player)) = &self.player {
            player.follow(time, playing, speed, !muted);
        }
    }

    fn stop(&mut self, state: SoundState) {
        self.pending = None;
        if let Some(Ok(player)) = &self.player {
            player.set_clip(None);
        }
        if matches!(state, SoundState::Silent) {
            self.wanted = None;
        }
        self.state = state;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One second at 100 frames per second: left climbs 0, 1, 2 ... and right is its negative.
    fn ramp_clip() -> Samples {
        Samples { rate: 100, stereo: (0..100).flat_map(|i| [i as f32, -(i as f32)]).collect() }
    }

    /// A voice already at full level, so samples come through unscaled.
    fn loud(cursor: f64) -> Voice {
        Voice { cursor, gain: 1.0, ..Voice::new(100) }
    }

    #[test]
    fn plays_the_clip_frame_by_frame_at_1x() {
        let clip = ramp_clip();
        let mut voice = loud(10.0);
        let mut out = [9.0; 6];
        render(&mut out, 2, Some(&clip), &mut voice, 1.0, 1.0);
        assert_eq!(out, [10.0, -10.0, 11.0, -11.0, 12.0, -12.0]);
        assert_eq!(voice.cursor, 13.0);
    }

    #[test]
    fn other_speeds_read_between_frames() {
        let clip = ramp_clip();
        let mut voice = loud(10.0);
        let mut out = [0.0; 6];
        render(&mut out, 2, Some(&clip), &mut voice, 0.5, 1.0);
        assert_eq!(out, [10.0, -10.0, 10.5, -10.5, 11.0, -11.0]);
        let mut voice = loud(10.0);
        render(&mut out, 2, Some(&clip), &mut voice, 4.0, 1.0);
        assert_eq!(out, [10.0, -10.0, 14.0, -14.0, 18.0, -18.0]);
    }

    #[test]
    fn outside_the_clip_is_silence() {
        let clip = ramp_clip();
        let mut out = [9.0; 4];
        render(&mut out, 2, Some(&clip), &mut loud(-5.0), 1.0, 1.0);
        assert_eq!(out, [0.0; 4]);
        render(&mut out, 2, Some(&clip), &mut loud(100.0), 1.0, 1.0);
        assert_eq!(out, [0.0; 4]);
        render(&mut out, 2, None, &mut loud(10.0), 1.0, 1.0);
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn mono_outputs_mix_both_sides_and_wider_ones_leave_the_rest_silent() {
        let clip = Samples { rate: 100, stereo: vec![0.5, 0.25, 0.5, 0.25] };
        let mut mono = [9.0; 2];
        render(&mut mono, 1, Some(&clip), &mut loud(0.0), 1.0, 1.0);
        assert_eq!(mono, [0.375, 0.375]);
        let mut quad = [9.0; 8];
        render(&mut quad, 4, Some(&clip), &mut loud(0.0), 1.0, 1.0);
        assert_eq!(quad, [0.5, 0.25, 0.0, 0.0, 0.5, 0.25, 0.0, 0.0]);
    }

    #[test]
    fn sound_fades_in_and_out_instead_of_clicking() {
        let clip = Samples { rate: 1000, stereo: vec![1.0; 2000] };
        let mut voice = Voice::new(1000);
        let mut out = vec![0.0; 2 * 20];
        render(&mut out, 2, Some(&clip), &mut voice, 1.0, 1.0);
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        assert!(left[0] > 0.0 && left[0] <= 0.11, "starts quiet: {}", left[0]);
        assert!(left.windows(2).all(|w| w[1] >= w[0]), "and only gets louder");
        assert_eq!(left[19], 1.0, "full level after {FADE} s");

        // Pausing: the cursor stops and the held sample fades to nothing.
        render(&mut out, 2, Some(&clip), &mut voice, 0.0, 0.0);
        let left: Vec<f32> = out.iter().step_by(2).copied().collect();
        assert!(left.windows(2).all(|w| w[1] <= w[0]), "only gets quieter");
        assert_eq!((left[19], voice.gain), (0.0, 0.0));
        assert_eq!(voice.cursor, 20.0, "a paused voice stays put");
    }

    #[test]
    fn the_sound_jumps_to_the_playhead_only_when_it_has_wandered() {
        assert_eq!(resync(1.0, 1.05, true, 1.0), None, "a frame or two apart is normal");
        assert_eq!(resync(1.0, 1.2, true, 1.0), Some(1.2));
        assert_eq!(resync(1.0, 1.2, true, 4.0), None, "fast playback moves in bigger steps");
        assert_eq!(resync(41.5, 0.01, true, 1.0), Some(0.01), "a loop starts over");
        assert_eq!(resync(1.0, 1.001, false, 1.0), Some(1.001), "paused, it sits on the playhead");
        assert_eq!(resync(1.0, 1.0, false, 1.0), None);
    }

    #[test]
    fn a_scene_without_sound_needs_no_output() {
        let mut sound = Sound::default();
        sound.want(None);
        sound.update(0.0, true, 1.0, false);
        assert_eq!(sound.state, SoundState::Silent);
        assert!(sound.player.is_none(), "no output is opened for a silent scene");
    }
}
