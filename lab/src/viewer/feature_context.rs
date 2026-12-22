//! The view can ask for a change and observe its outcome before the next action.
//! Only the viewer owns the mutable model.

use super::*;
use crate::feature::{FeatureModel, FeatureMsg, FeatureView};

pub struct ViewContext<'a> {
    viewer: &'a mut Viewer,
    id: &'static str,
}

impl Viewer {
    pub(super) fn with_feature<T>(
        &mut self,
        id: &'static str,
        f: impl FnOnce(&mut dyn FeatureView, &mut ViewContext<'_>) -> T,
    ) -> T {
        self.features.refresh(id, self.model.features());
        let mut view = self.features.swap_view(id, Box::new(()));
        let result = f(view.as_mut(), &mut ViewContext { viewer: self, id });
        self.features.swap_view(id, view);
        self.features.refresh(id, self.model.features());
        result
    }

    pub(super) fn update_features(&mut self) {
        let ids: Vec<_> = self.model.features().ids().collect();
        for id in ids {
            self.with_feature(id, |view, cx| view.update(cx));
        }
    }
}

impl ViewContext<'_> {
    pub fn state(&self) -> &ShotState {
        self.viewer.model.shot()
    }
    pub fn model<T: FeatureModel>(&self) -> &T {
        self.viewer
            .model
            .features()
            .get(self.id)
            .and_then(|m| m.downcast_ref())
            .expect("feature model")
    }
    pub fn act(&mut self, change: Change) {
        let _ = self.viewer.send(Msg::new(Source::Feature(self.id), change));
    }
    pub fn send<T: Send + Sync + 'static>(&mut self, msg: T) {
        self.act(Change::Feature {
            id: self.id,
            msg: FeatureMsg::new(msg),
        });
    }
    pub fn tick<T: Send + Sync + 'static>(&mut self, msg: T) {
        let change = Change::Feature {
            id: self.id,
            msg: FeatureMsg::new(msg),
        };
        let _ = self.viewer.send(Msg::new(Source::Clock, change));
    }
    pub fn elapsed(&self) -> std::time::Duration {
        self.viewer.clock.elapsed()
    }
    pub fn interactive(&self) -> bool {
        !self.viewer.timeline_playing()
    }
    pub fn ready(&self) -> bool {
        self.viewer.renderer.is_some() && !self.viewer.model.timeline_mode()
    }
    pub fn default_state(&mut self, demo: DemoId) -> ShotState {
        self.viewer.default_state(demo)
    }
    pub fn renderer(&mut self) -> Option<&mut Renderer> {
        self.viewer.renderer.as_mut()
    }
    pub fn tab(&self) -> DockTab {
        self.viewer.model.tab()
    }
    pub fn pointer(&mut self, at: [f32; 2], press: Option<bool>) {
        self.viewer.cursor_moved(Vec2::from(at));
        if let Some(pressed) = press {
            self.viewer.mouse_button(MouseButton::Left, pressed);
        }
    }
    pub fn timeline_chapter(&self) -> Option<u32> {
        self.viewer
            .timeline
            .as_ref()
            .filter(|_| self.viewer.model.timeline_mode())
            .map(|t| t.chapter_at(self.viewer.model.timeline_frame()).number)
    }
    /// Paused: the caption at or last before the frame, and the one before that.
    pub fn captions(&self) -> (Option<String>, Option<String>) {
        let Some(t) = self
            .viewer
            .timeline
            .as_ref()
            .filter(|_| self.viewer.model.timeline_mode() && !self.viewer.model.playing())
        else {
            return (None, None);
        };
        let (_, beat) = t.beat_at(self.viewer.model.timeline_frame());
        let at = beat
            .captions
            .iter()
            .rposition(|c| c.start <= self.viewer.model.timeline_frame());
        (
            at.and_then(|i| i.checked_sub(1))
                .map(|i| beat.captions[i].text.clone()),
            at.map(|i| beat.captions[i].text.clone()),
        )
    }
}
