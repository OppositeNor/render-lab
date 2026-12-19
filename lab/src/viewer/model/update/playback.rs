//! What the viewer shows and when: the demonstration and the tab, the Play animation, the timeline's clock, its
//! narration, and seeking.

use super::Updater;
use crate::shot::{self, DemoId};
use crate::ui::DockTab;
use crate::viewer::Change;
use crate::viewer::msg::After;
use crate::viewer::{AUDIO_START_DELAY, SKIP_NOTICE, drift};
use std::sync::atomic::Ordering;
use std::time::Instant;

/// The playing timeline's frame at `now`, from the wall clock since its anchor (`anchor`: the instant it was, or
/// will be, at a frame), at `fps` frames a second times `speed`.
pub(crate) fn anchored_frame(anchor: (Instant, u64), fps: f64, speed: f32, now: Instant) -> u64 {
    let (at, from) = anchor;
    from + (now.saturating_duration_since(at).as_secs_f64() * fps * speed as f64) as u64
}

impl Updater<'_, '_> {
    /// The first half of a change of demonstration: a new instance, its defaults. The features see the change
    /// (`After::DemoSelected`) before `settle_demo` finishes it.
    pub(super) fn select_demo(&mut self, demo: DemoId) {
        self.m.demo_instance = crate::viewer::NEXT_DEMO_INSTANCE.fetch_add(1, Ordering::Relaxed);
        *self.cx.intro = None;
        self.stop_audio();
        let old = self.m.state.clone();
        let old_defaults = self.default_state(old.demo);
        self.m.state = self.default_state(demo);
        let defaults = self.m.state.clone();
        // Every feature sees the change (the experiment may carry the changed values over).
        self.after.push(After::DemoSelected {
            old: Box::new(old),
            old_defaults: Box::new(old_defaults),
            defaults: Box::new(defaults),
        });
    }

    /// The second half of a change of demonstration: the clock at its start, paused, the tab's panel shown.
    pub(super) fn settle_demo(&mut self) {
        self.m.demo_time = 0.0;
        self.m.drift_from = 0.0;
        self.m.playing = false;
        self.m.timeline_mode = false;
        self.show_tab();
    }

    /// The tab shown puts its panel up (src/feature/: the Code tab the demonstration's first listing), and the
    /// others give theirs back: the demonstration's panel. A timeline's tab (the Captions) is the timeline's only.
    pub(super) fn show_tab(&mut self) {
        if !self.m.timeline_mode && crate::feature::find(self.m.tab.0).is_some_and(|f| f.timeline())
        {
            self.m.tab = DockTab::default();
        }
        let defaults = self.default_state(self.m.state.demo);
        // The features' tabs put their panels up, and give them back when left (src/feature/: the
        // Prerequisites tab its knowledge graph, the Frame graph tab its DAG, the Code tab its listing).
        let mut actions = Vec::new();
        for feature in crate::feature::all() {
            feature.show(&mut crate::feature::ShowTab {
                state: &mut self.m.state,
                defaults: &defaults,
                shown: self.m.tab.0 == feature.id(),
                actions: &mut actions,
            });
        }
        for action in actions {
            // Each action applies at once, before what follows `show_tab`, the follow-ups waiting set aside; the
            // ones it leaves join them in order.
            let waiting = std::mem::take(&mut self.after);
            self.apply(action);
            let left = std::mem::replace(&mut self.after, waiting);
            self.after.extend(left);
        }
    }

    /// Whether the demonstration's animation drives `param`.
    pub(super) fn animated(&self, param: &str) -> bool {
        crate::investigation::current()
            .animation(self.m.state.demo, self.m.demo_time)
            .iter()
            .any(|p| p.0 == param)
            || crate::script::runtime::animate(
                self.m.state.demo,
                self.m.demo_time,
                &mut self.m.state.clone(),
            )
            .is_some_and(|keys| keys.iter().any(|k| k == param))
    }

    /// Keep the animation's current values and the swayed camera, so that
    /// the sliders and the view hold the pose it stopped at.
    pub(super) fn bake_animation(&mut self) {
        let m = &mut *self.m;
        for (k, v) in crate::investigation::current().animation(m.state.demo, m.demo_time) {
            m.state.set(k, v);
        }
        crate::script::runtime::animate(m.state.demo, m.demo_time, &mut m.state);
        m.state.camera =
            shot::camera_drift(m.state.camera, m.drift_from, m.demo_time, drift(&m.state));
        m.drift_from = m.demo_time;
    }

    pub(super) fn play(&mut self) {
        self.m.playing = true;
        // The camera sways from where it is now.
        self.m.drift_from = self.m.demo_time;
        if self.m.timeline_mode {
            // The timeline takes the shot back from where it paused, with its narration.
            self.start_audio();
        }
    }

    pub(super) fn stop(&mut self) {
        if self.m.playing && !self.m.timeline_mode {
            self.bake_animation();
        }
        if self.m.playing && self.m.timeline_mode {
            self.stop_audio();
            self.take_timeline_shot();
            // Paused, the dock shows the timeline's tab (the caption, to read again).
            if let Some(tab) = crate::feature::all().into_iter().find(|f| f.timeline()) {
                self.m.tab = DockTab(tab.id());
            }
            self.show_tab();
        }
        self.m.playing = false;
    }

    /// A paused timeline hands its shot to the user: the interactive state
    /// starts as the timeline's state at the current frame.
    pub(super) fn take_timeline_shot(&mut self) {
        if let Some(t) = self.cx.timeline {
            self.m.state = t.state_at(self.m.timeline_frame);
            self.m.demo_time = 0.0;
            self.m.drift_from = 0.0;
        }
    }

    /// The playing timeline's frame at `now`, from the wall clock since its anchor.
    pub(super) fn anchored_frame(&self, now: Instant) -> u64 {
        anchored_frame(*self.cx.timeline_anchor, self.fps(), self.m.speed, now)
    }

    fn fps(&self) -> f64 {
        self.cx.timeline.map_or(30.0, |t| t.fps as f64)
    }

    /// Start the narration at the current frame, and anchor the timeline's
    /// clock there. FFplay takes about a tenth of a second to start sounding,
    /// so the picture holds this frame that long.
    pub(super) fn start_audio(&mut self) {
        let seconds = self.m.timeline_frame as f64 / self.fps();
        let speed = self.m.speed;
        let started = self.cx.audio.as_deref_mut().is_some_and(|a| {
            a.set_speed(speed);
            a.play_from(seconds)
        });
        let delay = if started {
            AUDIO_START_DELAY
        } else {
            std::time::Duration::ZERO
        };
        *self.cx.timeline_anchor = (Instant::now() + delay, self.m.timeline_frame);
    }

    pub(super) fn stop_audio(&mut self) {
        if let Some(a) = self.cx.audio.as_deref_mut() {
            a.stop();
        }
    }

    /// Move the timeline to `frame`: playing, the narration follows; paused,
    /// the new frame's shot is handed over.
    pub(super) fn seek(&mut self, frame: u64) {
        let Some(total) = self.cx.timeline.map(|t| t.total_frames) else {
            return;
        };
        self.m.timeline_frame = frame.min(total.saturating_sub(1));
        if self.m.timeline_playing() {
            self.start_audio();
        } else if self.m.timeline_mode {
            self.take_timeline_shot();
        }
    }

    /// Skip the timeline `seconds` back or forward; presses in the same
    /// direction while the notice shows add up in it.
    pub(super) fn skip(&mut self, seconds: i64) {
        let Some(fps) = self.cx.timeline.map(|t| t.fps as i64) else {
            return;
        };
        self.seek((self.m.timeline_frame as i64 + seconds * fps).max(0) as u64);
        let now = Instant::now();
        let total = match *self.cx.skip {
            Some((s, at)) if now - at < SKIP_NOTICE && s.signum() == seconds.signum() => {
                s + seconds
            }
            _ => seconds,
        };
        *self.cx.skip = Some((total, now));
    }

    /// The clock moved on: a playing timeline to frame `to` (pausing on its last), or a playing demonstration's
    /// time by `dt`; the timeline's frame kept within it.
    pub(super) fn advance(&mut self, to: u64, dt: f32) {
        if self.m.playing {
            if self.m.timeline_mode {
                if let Some(t) = self.cx.timeline {
                    self.m.timeline_frame = to.min(t.total_frames - 1);
                    if self.m.timeline_frame + 1 >= t.total_frames {
                        // The end: pause on the last frame.
                        self.stop();
                    }
                }
            } else {
                self.m.demo_time += dt;
            }
        }
        if let Some(t) = self.cx.timeline {
            self.m.timeline_frame = self.m.timeline_frame.min(t.total_frames - 1);
        }
    }

    /// Play the timeline, from `from` seconds into it if given (into timeline mode first).
    pub(super) fn play_timeline(&mut self, from: Option<f32>) {
        let Some(fps) = self.cx.timeline.map(|t| t.fps) else {
            return;
        };
        if !self.m.timeline_mode {
            self.apply(Change::ToggleTimeline);
        }
        if let Some(seconds) = from {
            self.seek((seconds.max(0.0) * fps as f32) as u64);
        }
        if !self.m.playing {
            self.play();
        }
    }

    /// Pause the timeline where it is.
    pub(super) fn pause_timeline(&mut self) {
        if self.m.timeline_mode && self.m.playing {
            self.stop();
        }
    }
}
