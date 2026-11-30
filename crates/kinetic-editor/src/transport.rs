//! Playback state: where the playhead is, whether and how fast it moves, and whether it
//! loops.
//!
//! The wall clock only ever advances `time`; what is drawn depends on `time` alone.

use std::time::Instant;

/// The speeds playback can run at, slowest first.
pub(crate) const SPEEDS: [f64; 7] = [0.1, 0.25, 0.5, 1.0, 1.5, 2.0, 4.0];

/// Frames per second used for stepping frame by frame, the default export rate.
pub(crate) const STEP_FPS: f64 = 60.0;

#[derive(Debug)]
pub(crate) struct Transport {
    pub time: f64,
    pub duration: f64,
    pub playing: bool,
    /// Whether playback starts over at the end, or stops there.
    pub looping: bool,
    /// Seconds of scene time per second of wall time; one of [`SPEEDS`].
    pub speed: f64,
    last_tick: Instant,
}

impl Transport {
    /// At the start of a timeline `duration` seconds long, playing on a loop at 1x.
    pub fn new(duration: f64) -> Self {
        Self {
            time: 0.0,
            duration: duration.max(0.0),
            playing: true,
            looping: true,
            speed: 1.0,
            last_tick: Instant::now(),
        }
    }

    /// Advances by the wall-clock time since the last tick, if playing.
    pub fn tick(&mut self) {
        let now = Instant::now();
        self.advance(now.duration_since(self.last_tick).as_secs_f64());
        self.last_tick = now;
    }

    /// Advances by `seconds` of wall time if playing. At the end it starts over when
    /// looping, and otherwise stops on the last frame. A zero-length timeline stays on its
    /// only frame.
    pub fn advance(&mut self, seconds: f64) {
        if !self.playing {
            return;
        }
        if self.duration <= 0.0 {
            self.time = 0.0;
            return;
        }
        self.time += seconds * self.speed;
        if self.time >= self.duration {
            if self.looping {
                self.time %= self.duration;
            } else {
                self.time = self.duration;
                self.playing = false;
            }
        }
    }

    /// Plays or pauses. Playing from the very end without looping starts from the top.
    pub fn toggle(&mut self) {
        if !self.playing && !self.looping && self.time >= self.duration {
            self.time = 0.0;
        }
        self.playing = !self.playing;
    }

    /// Moves `frames` frames (at [`STEP_FPS`]) from the frame nearest the playhead, staying
    /// within the timeline, and pauses. Frame times come from frame indices, so stepping
    /// lands exactly on the frames an export at that rate renders.
    pub fn step(&mut self, frames: i64) {
        let last = (self.duration * STEP_FPS - 1e-6).ceil().max(0.0) as i64;
        let here = (self.time * STEP_FPS).round() as i64;
        let index = (here + frames).clamp(0, last);
        self.time = (index as f64 / STEP_FPS).min(self.duration);
        self.playing = false;
    }

    /// Moves the playhead to `time`, within the timeline, and pauses.
    pub fn seek(&mut self, time: f64) {
        self.time = time.clamp(0.0, self.duration);
        self.playing = false;
    }

    /// The next speed up (`faster`) or down from the current one, staying within [`SPEEDS`].
    pub fn change_speed(&mut self, faster: bool) {
        let at = SPEEDS.iter().position(|&s| s >= self.speed).unwrap_or(SPEEDS.len() - 1);
        let next = if faster { (at + 1).min(SPEEDS.len() - 1) } else { at.saturating_sub(1) };
        self.speed = SPEEDS[next];
    }

    /// A new version of the timeline arrived. The playhead stays where it was, so editing
    /// a scene keeps you looking at the same moment; it is clamped if the timeline got
    /// shorter. Playing or paused stays as it was.
    pub fn retime(&mut self, duration: f64) {
        self.duration = duration.max(0.0);
        self.time = self.time.clamp(0.0, self.duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn plays_and_loops() {
        let mut t = Transport::new(2.0);
        t.advance(1.5);
        assert_eq!(t.time, 1.5);
        t.advance(1.0);
        assert_eq!(t.time, 0.5);
    }

    #[test]
    fn without_looping_playback_stops_at_the_end() {
        let mut t = Transport::new(2.0);
        t.looping = false;
        t.advance(2.5);
        assert_eq!((t.time, t.playing), (2.0, false));
        // Playing again from the end starts from the top.
        t.toggle();
        assert_eq!((t.time, t.playing), (0.0, true));
    }

    #[test]
    fn speed_scales_how_far_a_tick_goes() {
        let mut t = Transport::new(10.0);
        t.speed = 0.25;
        t.advance(2.0);
        assert_eq!(t.time, 0.5);
        t.speed = 2.0;
        t.advance(1.0);
        assert_eq!(t.time, 2.5);
    }

    #[test]
    fn speed_moves_through_the_list_and_stops_at_its_ends() {
        let mut t = Transport::new(1.0);
        t.change_speed(true);
        assert_eq!(t.speed, 1.5);
        for _ in 0..10 {
            t.change_speed(true);
        }
        assert_eq!(t.speed, 4.0);
        for _ in 0..10 {
            t.change_speed(false);
        }
        assert_eq!(t.speed, 0.1);
    }

    #[test]
    fn stepping_lands_on_frames_and_pauses() {
        let mut t = Transport::new(1.0);
        t.time = 0.5004;
        t.step(1);
        assert_eq!((t.time, t.playing), (31.0 / 60.0, false));
        t.step(-10);
        assert_eq!(t.time, 21.0 / 60.0);
    }

    #[test]
    fn stepping_stays_within_the_timeline() {
        let mut t = Transport::new(1.0);
        t.step(-5);
        assert_eq!(t.time, 0.0);
        t.step(1000);
        assert_eq!(t.time, 1.0);
    }

    #[test]
    fn seeking_clamps_and_pauses() {
        let mut t = Transport::new(3.0);
        t.seek(5.0);
        assert_eq!((t.time, t.playing), (3.0, false));
        t.seek(-1.0);
        assert_eq!(t.time, 0.0);
    }

    #[test]
    fn paused_does_not_move() {
        let mut t = Transport::new(2.0);
        t.playing = false;
        t.advance(1.0);
        assert_eq!(t.time, 0.0);
    }

    #[test]
    fn retime_keeps_the_playhead_and_play_state() {
        let mut t = Transport::new(4.0);
        t.advance(1.25);
        t.playing = false;
        t.retime(6.0);
        assert_eq!((t.time, t.duration, t.playing), (1.25, 6.0, false));
    }

    #[test]
    fn retime_clamps_when_the_timeline_gets_shorter() {
        let mut t = Transport::new(4.0);
        t.advance(3.5);
        t.retime(2.0);
        assert_eq!(t.time, 2.0);
        assert!(t.playing);
    }

    #[test]
    fn zero_length_timeline_holds_still() {
        let mut t = Transport::new(0.0);
        t.advance(1.0);
        assert_eq!(t.time, 0.0);
        t.retime(-3.0);
        assert_eq!(t.duration, 0.0);
    }

    proptest! {
        #[test]
        fn playback_never_leaves_the_timeline(
            duration in 0.0..20.0f64,
            ticks in prop::collection::vec(0.0..3.0f64, 1..40),
            looping: bool,
            speed in 0usize..SPEEDS.len(),
        ) {
            let mut t = Transport::new(duration);
            t.looping = looping;
            t.speed = SPEEDS[speed];
            for dt in ticks {
                t.advance(dt);
                prop_assert!(t.time >= 0.0 && t.time <= duration);
            }
        }

        #[test]
        fn stepping_is_always_on_a_frame(duration in 0.0..20.0f64, start in 0.0..1.0f64, frames in -200i64..200) {
            let mut t = Transport::new(duration);
            t.time = start * duration;
            t.step(frames);
            let index = t.time * STEP_FPS;
            prop_assert!((index - index.round()).abs() < 1e-6 || t.time == duration);
            prop_assert!(t.time >= 0.0 && t.time <= duration);
        }
    }
}
