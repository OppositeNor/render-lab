//! The viewer's clock and narration as the rest of the viewer reads them; what changes them is `update`'s
//! (src/viewer/model/update/playback.rs).

use super::*;

impl App {
    /// Open `demo` at its defaults, paused, as its key does (`source` asking).
    pub(crate) fn select_demo(&mut self, source: Source, demo: impl Into<DemoId>) {
        let _ = self.send(Msg::new(
            source,
            Change::Action(ViewerAction::SelectDemo(demo.into())),
        ));
    }

    /// The playing timeline's frame at `now`, from the wall clock since its anchor.
    pub fn anchored_frame(&self, now: Instant) -> u64 {
        let fps = self.timeline.as_ref().map_or(30.0, |t| t.fps as f64);
        model::anchored_frame(self.timeline_anchor, fps, self.model.speed(), now)
    }

    /// The instant the playing timeline's clock counts from.
    pub fn timeline_anchor(&self) -> Instant {
        self.timeline_anchor.0
    }

    pub fn stop_audio(&mut self) {
        if let Some(a) = self.audio.as_mut() {
            a.stop();
        }
    }

    /// Skip the timeline `seconds` back or forward; presses in the same
    /// direction while the notice shows add up in it.
    pub(super) fn skip(&mut self, seconds: i64) {
        let _ = self.send(Msg::user(Change::Skip(seconds)));
    }
}
