//! The viewer as remote control's live host sees it (src/rpc/host/live.rs): its frame count, whether its scene
//! still loads, and its redraws with the remote's calls run before them (src/remote/live.rs).

use super::*;

impl App {
    /// The frames the window has drawn.
    pub fn frame_count(&self) -> u64 {
        self.frames
    }

    /// The frames the window has shown (the live host's `open`, `step`, `wait` and reads count these).
    pub fn presented(&self) -> u64 {
        self.presented
    }

    /// The demonstration instance on screen: an animation moves only the one it was started on.
    pub fn demo_instance(&self) -> u64 {
        self.model.demo_instance
    }

    /// Whether the scene is still loading (the loading page is shown).
    pub fn is_loading(&self) -> bool {
        self.renderer.is_none()
    }

    /// The free camera placed once timeline mode is entered or left: none, the shot's showing.
    pub const PLACED_AFTER_TOGGLE: Option<crate::camera::FreeCamera> = None;

    /// How many times timeline mode was entered or left, each time leaving `PLACED_AFTER_TOGGLE`.
    pub fn timeline_toggles(&self) -> u64 {
        self.model.timeline_toggles
    }

    /// The free camera the user (or an agent) placed, if any: only their moves change it, never a timeline.
    pub fn free_camera_placed(&self) -> Option<crate::camera::FreeCamera> {
        self.model.free_view
    }

    /// The free camera the window shows: the one the user moved, else the playing timeline's, else the state's.
    pub fn free_camera_shown(&self) -> crate::camera::FreeCamera {
        self.model
            .free_view
            .unwrap_or_else(|| self.render_state().free_camera)
    }

    /// Whether the camera still glides into the shot, as a viewer opens (the intro).
    pub fn intro_playing(&self) -> bool {
        self.intro.is_some()
    }

    /// The size of the text and panels.
    pub fn ui_scale(&self) -> f32 {
        self.options.ui_scale
    }

    /// The frame's size in pixels.
    pub fn target_size(&self) -> [u32; 2] {
        self.renderer
            .as_ref()
            .map_or([self.options.width, self.options.height], |renderer| {
                [renderer.width, renderer.height]
            })
    }

    /// Back to the homepage after this frame, as Esc goes.
    pub fn leave(&mut self) {
        self.exit = ViewerExit::Back;
        self.leaving = true;
    }

    /// The dock's tabs now: each one's id.
    pub fn tab_ids(&self) -> Vec<&'static str> {
        self.features
            .tabs(self.model.timeline_mode)
            .into_iter()
            .map(|(tab, _)| tab.0)
            .collect()
    }

    /// Plays the timeline, from `seconds` into it if given (into timeline mode first); false without a timeline.
    pub fn play_timeline(&mut self, seconds: Option<f32>) -> bool {
        let Some(fps) = self.timeline.as_ref().map(|t| t.fps) else {
            return false;
        };
        if !self.model.timeline_mode {
            self.apply(ViewerAction::ToggleTimeline);
        }
        if let Some(seconds) = seconds {
            self.seek((seconds.max(0.0) * fps as f32) as u64);
        }
        if !self.model.playing {
            self.play();
        }
        true
    }

    /// Pauses the timeline where it is; false without a timeline.
    pub fn pause_timeline(&mut self) -> bool {
        if self.timeline.is_none() {
            return false;
        }
        if self.model.timeline_mode && self.model.playing {
            self.stop();
        }
        true
    }

    /// One redraw, the remote's calls run before it, and the frame read back when one of them waits for it. An
    /// autotest drives the viewer alone.
    pub(super) fn redraw_served(&mut self) -> Result<()> {
        if self.autotest.is_some() {
            return self.redraw(None);
        }
        let readback = crate::remote::live::poll_viewer(self);
        self.redraw(readback.as_ref())?;
        if readback.is_some() {
            crate::remote::live::drawn(self);
        }
        Ok(())
    }

    /// The remote's calls while the scene loads.
    pub(super) fn poll_loading(&mut self) {
        if self.autotest.is_none() {
            crate::remote::live::poll_viewer(self);
        }
    }
}
