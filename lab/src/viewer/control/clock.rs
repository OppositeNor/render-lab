//! The clock controller: the viewer's wall-clock time. Each frame it measures the step, and turns the time gone
//! by into messages for `update` (a playing timeline's next frame, a playing demonstration's time); it keeps the
//! playing timeline's anchor, the skip notice, and the frame times the Experiments tab reads.

use crate::viewer::msg::{Change, Msg, Source};
use crate::viewer::{Model, SKIP_NOTICE};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How long FFplay takes from starting to sounding (measured on this lab's machine: 0.11–0.17 s of overhead for
/// one second of audio, start and end together).
const AUDIO_START_DELAY: Duration = Duration::from_millis(100);

/// The frame times kept for the readout.
const FRAME_TIMES: usize = 120;

/// The playing timeline's frame at `now`, from the wall clock since its anchor (`anchor`: the instant it was, or
/// will be, at a frame), at `fps` frames a second times `speed`.
fn anchored_frame(anchor: (Instant, u64), fps: f64, speed: f32, now: Instant) -> u64 {
    let (at, from) = anchor;
    from + (now.saturating_duration_since(at).as_secs_f64() * fps * speed as f64) as u64
}

pub(crate) struct ClockController {
    /// When the last frame was measured from.
    last_tick: Instant,
    elapsed: Duration,
    /// The seconds every frame advances the clocks by, instead of the wall clock's (offscreen snapshots), so a
    /// snapshot draws the same frame on every run; the frame-time readout still measures the wall clock.
    fixed_dt: Option<f32>,
    /// A playing timeline moves on one frame per render, not by the wall clock (the autotest's, and a snapshot's
    /// that plays it).
    frame_by_frame: bool,
    /// While the timeline plays: the instant it was (or will be) at a frame. Its position is read from the wall
    /// clock against this anchor, so a slow or skipped redraw drops frames instead of falling behind the narration.
    anchor: (Instant, u64),
    /// When the camera's intro started gliding into the first shot.
    intro_start: Instant,
    /// The last skip: the seconds skipped by presses in a row, and when the last one was.
    skip: Option<(i64, Instant)>,
    /// Recent frame times in milliseconds (the Experiments tab's readout).
    frame_times: VecDeque<f64>,
}

impl ClockController {
    /// A clock at `now`, the timeline anchored at `frame`.
    pub fn new(now: Instant, frame: u64) -> ClockController {
        ClockController {
            last_tick: now,
            elapsed: Duration::ZERO,
            fixed_dt: None,
            frame_by_frame: false,
            anchor: (now, frame),
            intro_start: now,
            skip: None,
            frame_times: VecDeque::new(),
        }
    }

    /// The clocks start now, the timeline anchored at `frame`, the intro at its start (the scene loaded).
    pub fn start(&mut self, now: Instant, frame: u64) {
        self.last_tick = now;
        self.anchor = (now, frame);
        self.intro_start = now;
    }

    /// The frame step is measured from `now` (a snapshot's scene loaded).
    pub fn reset_tick(&mut self, now: Instant) {
        self.last_tick = now;
    }

    /// The playing timeline holds `frame`: its clock starts counting an hour from now (a snapshot's).
    pub fn hold(&mut self, frame: u64) {
        self.anchor = (Instant::now() + Duration::from_secs(3600), frame);
    }

    pub fn set_fixed_dt(&mut self, dt: Option<f32>) {
        self.fixed_dt = dt;
    }

    pub fn set_frame_by_frame(&mut self, on: bool) {
        self.frame_by_frame = on;
    }

    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// A frame at `now`: its step, at most 0.1 s of the wall clock (or the fixed step), its time recorded.
    pub fn frame(&mut self, now: Instant) -> f32 {
        let elapsed = (now - self.last_tick).as_secs_f32();
        self.last_tick = now;
        self.frame_times.push_back(elapsed as f64 * 1000.0);
        if self.frame_times.len() > FRAME_TIMES {
            self.frame_times.pop_front();
        }
        self.elapsed += Duration::from_secs_f32(self.fixed_dt.unwrap_or(elapsed));
        self.fixed_dt.unwrap_or(elapsed.min(0.1))
    }

    /// What the time gone by this frame (`dt`, at `now`) changes, for `update`: a playing timeline's frame (the
    /// wall clock since its anchor, at `fps`, so the narration stays in step; the next one frame by frame), or a
    /// playing demonstration's time; then the intro's glide, while it lasts.
    pub fn messages(&self, model: &Model, fps: f64, now: Instant, dt: f32) -> Vec<Msg> {
        let to = if self.frame_by_frame {
            model.timeline_frame() + 1
        } else {
            self.anchored_frame(fps, model.speed(), now)
        };
        let mut msgs = vec![Msg::new(Source::Clock, Change::Advance { to, dt })];
        if model.intro().is_some() {
            let t = (now - self.intro_start).as_secs_f32();
            msgs.push(Msg::new(Source::Clock, Change::IntroStep { t }));
        }
        msgs
    }

    /// The playing timeline's frame at `now`, at `fps` times `speed`.
    pub fn anchored_frame(&self, fps: f64, speed: f32, now: Instant) -> u64 {
        anchored_frame(self.anchor, fps, speed, now)
    }

    /// The narration was asked to start at `frame` (`started`: it did): the timeline's clock is anchored there,
    /// holding the frame while FFplay starts sounding.
    pub fn anchor_audio(&mut self, started: bool, frame: u64, now: Instant) {
        let delay = if started {
            AUDIO_START_DELAY
        } else {
            Duration::ZERO
        };
        self.anchor = (now + delay, frame);
    }

    /// The timeline was skipped `seconds` at `now`; presses in the same direction while the notice shows add up
    /// in it.
    pub fn skipped(&mut self, seconds: i64, now: Instant) {
        let total = match self.skip {
            Some((s, at)) if now - at < SKIP_NOTICE && s.signum() == seconds.signum() => {
                s + seconds
            }
            _ => seconds,
        };
        self.skip = Some((total, now));
    }

    /// The skip notice at `now`: the seconds skipped, and its opacity, while it shows.
    pub fn skip_notice(&self, now: Instant) -> Option<(i64, f32)> {
        self.skip.and_then(|(s, at)| {
            let left = 1.0 - (now - at).as_secs_f32() / SKIP_NOTICE.as_secs_f32();
            (left > 0.0).then(|| (s, (left * 3.0).min(1.0)))
        })
    }

    /// Recent frame times in milliseconds, oldest first.
    pub fn frame_times(&self) -> impl Iterator<Item = f64> + '_ {
        self.frame_times.iter().copied()
    }
}
