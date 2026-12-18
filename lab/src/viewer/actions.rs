//! The viewer's actions (`ViewerAction`, from the dock, the panels, the keys,
//! and the pointer) applied, and those that save or measure.

use super::*;

impl App {
    /// Do `action`; one that would discard what a feature holds unsaved (leaving, the values reset) waits for
    /// the user's answer instead (`ViewerAction::Confirm`).
    pub fn apply(&mut self, action: ViewerAction) {
        if let ViewerAction::Confirm(yes) = action {
            // The held action is done on yes, dropped on no.
            if let Some(confirm) = self.model.confirm.take()
                && yes
            {
                self.apply_now(confirm.action);
            }
            return;
        }
        if matches!(action, ViewerAction::Home | ViewerAction::ResetParameters)
            && let Some(message) = self.features.states().find_map(|s| s.unsaved())
        {
            self.model.confirm = Some(crate::ui::Confirm { action, message });
            return;
        }
        self.apply_now(action);
    }

    fn apply_now(&mut self, action: ViewerAction) {
        let interactive = !self.timeline_playing();
        match action {
            ViewerAction::SelectDemo(d) => self.select_demo(d),
            ViewerAction::TogglePlay => {
                if self.model.playing {
                    self.stop();
                } else {
                    self.play();
                }
            }
            ViewerAction::Step => {
                self.stop();
                if self.model.timeline_mode {
                    self.seek(self.model.timeline_frame + 1);
                } else {
                    // Without a timeline, a step moves the demonstration's animation on by one frame at 30 per second.
                    self.model.drift_from = self.model.demo_time;
                    self.model.demo_time += 1.0 / 30.0;
                    self.bake_animation();
                }
            }
            ViewerAction::ToggleFreeCamera => {
                let shown = self.render_state();
                let mut free = shown.free_camera;
                free.on = !free.on;
                // Turned on, it starts beside the main camera, seeing it and its view.
                if free.on {
                    free.place(&crate::camera::FreeCamera::beside(&shown.camera));
                }
                self.model.free_view = Some(free);
            }
            ViewerAction::Reset => {
                self.model.free_view = None;
                if self.model.timeline_mode {
                    self.seek(0);
                } else {
                    // Without a timeline, the demonstration starts over from its defaults, paused.
                    self.model.state = self.default_state(self.model.state.demo);
                    self.model.demo_time = 0.0;
                    self.model.drift_from = 0.0;
                    self.model.playing = false;
                }
            }
            ViewerAction::ToggleTimeline => {
                if self.timeline.is_some() {
                    self.stop_audio();
                    self.model.playing = false;
                    self.model.timeline_mode = !self.model.timeline_mode;
                    self.model.free_view = Self::PLACED_AFTER_TOGGLE;
                    self.model.timeline_toggles += 1;
                    if self.model.timeline_mode {
                        self.take_timeline_shot();
                    }
                    self.show_tab();
                }
            }
            ViewerAction::Seek(fraction) => {
                let total = self.timeline.as_ref().map_or(0, |t| t.total_frames);
                self.seek((fraction.clamp(0.0, 1.0) as f64 * total as f64) as u64);
            }
            ViewerAction::SelectTab(tab) => {
                self.model.tab = tab;
                self.show_tab();
                self.select_feature();
            }
            ViewerAction::Home => {
                self.stop_audio();
                self.exit = ViewerExit::Back;
                self.leaving = true;
            }
            ViewerAction::Window(id, change) => self.change_window(id, change),
            ViewerAction::ToggleHelp => self.model.help = !self.model.help,
            ViewerAction::Select(id) => {
                self.model.selected = id;
                self.gizmo_hover = None;
            }
            ViewerAction::SetGizmo(mode) => self.model.gizmo_mode = mode,
            // A window changed by hand: the layout is the user's own again, and written.
            ViewerAction::SaveLayout => {
                self.model.preset = None;
                self.model.custom = None;
                self.save_layout();
            }
            ViewerAction::ResetLayout => {
                self.model.preset = None;
                self.model.custom = None;
                self.model.layout = Default::default();
                self.save_layout();
            }
            ViewerAction::LayoutPreset(preset) => self.layout_preset(preset),
            ViewerAction::SetNarration(volume, finished) => {
                self.model.narration = volume;
                if let Some(a) = self.audio.as_mut() {
                    a.set_gain(volume.gain());
                }
                // FFplay takes a volume when it starts: a playing narration restarts where it is.
                if finished && self.timeline_playing() {
                    self.start_audio();
                }
            }
            ViewerAction::SetSpeed(speed) => self.set_speed(speed),
            action => self.apply_edit(action, interactive),
        }
    }

    /// The timeline's and the narration's speed.
    fn set_speed(&mut self, speed: f32) {
        // Playing, the timeline goes on from where it is at the new speed, the narration with it.
        if self.timeline_playing() {
            let total = self.timeline.as_ref().map_or(0, |t| t.total_frames);
            self.model.timeline_frame = self
                .anchored_frame(Instant::now())
                .min(total.saturating_sub(1));
            self.model.speed = speed;
            self.start_audio();
        } else {
            self.model.speed = speed;
        }
    }

    /// The actions that edit the state: a value (of the main view, a view a feature adds, or a view over the main
    /// one), a camera (the main one's, the free one's, or a view's), the record, the highlight, the panel, and the
    /// demonstration's defaults; only while no timeline plays (`interactive`), but the free camera's and a view's.
    fn apply_edit(&mut self, action: ViewerAction, interactive: bool) {
        match action {
            // A view a feature adds focused (the experiment's reference): the slider sets that view's value.
            ViewerAction::SetParam(name, value)
                if interactive
                    && self.model.focus != ViewId::MAIN
                    && self
                        .features
                        .view_state(self.model.focus, &self.model.state)
                        .is_some() =>
            {
                let focus = self.model.focus;
                self.with_features(|features, _| {
                    for state in features.states_mut() {
                        if state.set_value(focus, name, value) {
                            break;
                        }
                    }
                });
            }
            // A view stacked over the main one focused: the slider sets that view's value (src/view.rs).
            ViewerAction::SetParam(name, value)
                if interactive && self.over_camera(self.model.focus).is_some() =>
            {
                let (view, _) = self
                    .over_camera(self.model.focus)
                    .expect("a view over the main one");
                self.model.state.set(&format!("view.{view}.{name}"), value);
                for (k, v) in investigation::current().linked_params(name, value) {
                    self.model.state.set(&format!("view.{view}.{k}"), v);
                }
            }
            ViewerAction::SetParam(name, value) if interactive => self.set_live_value(name, value),
            // The free camera's view focused: the camera sliders move the free camera.
            ViewerAction::SetCamera(camera)
                if self.model.focus == ViewId::FREE && self.free_camera_on() =>
            {
                self.free_view().place(&camera);
            }
            ViewerAction::SetCamera(camera) if self.over_camera(self.model.focus).is_some() => {
                let (view, _) = self
                    .over_camera(self.model.focus)
                    .expect("a view over the main one");
                self.model.state.set_own_camera(view, &camera);
            }
            ViewerAction::SetCamera(camera) if interactive => {
                // The camera sliders show the swayed view; hold it before changing it.
                self.end_intro();
                self.stop();
                self.model.state.camera = camera;
            }
            ViewerAction::SetHighlight(fields) if interactive => {
                self.model.state.highlight = fields
            }
            ViewerAction::SetPanel(mode) if interactive => self.model.state.panel = mode,
            ViewerAction::ResetParameters if interactive => {
                // The camera stays unless the dock shows it (the overview's camera sliders).
                self.stop();
                let demo = self.model.state.demo;
                let defaults = self.default_state(demo);
                let camera = if investigation::current().resets_camera(demo) {
                    defaults.camera
                } else {
                    self.model.state.camera
                };
                self.model.state = ShotState { camera, ..defaults };
                self.model.demo_time = 0.0;
                self.model.drift_from = 0.0;
                self.model.playing = false;
            }
            _ => {}
        }
    }

    /// Move, dock, resize, collapse, open, or close window `id` (src/ui/windows.rs), from where the last
    /// frame drew it.
    fn change_window(&mut self, id: crate::ui::windows::WindowId, change: crate::ui::WindowChange) {
        use crate::ui::WindowChange;
        use crate::ui::windows::{Dock, MIN_FLOAT};
        let drawn = self
            .renderer
            .as_ref()
            .and_then(|r| r.frame_layout().window(id));
        let area = self.renderer.as_ref().map(|r| r.frame_layout().area);
        let place = self.model.layout.window_mut(id);
        match change {
            WindowChange::Move(delta) => {
                let Some(drawn) = drawn else { return };
                // A docked window floats from where it is drawn, its size kept (a collapsed one its float size).
                if place.dock != Dock::Float {
                    let size = if drawn.collapsed {
                        egui::vec2(place.float[2], place.float[3])
                    } else {
                        drawn.frame.size()
                    };
                    place.float = [drawn.frame.min.x, drawn.frame.min.y, size.x, size.y];
                    place.dock = Dock::Float;
                }
                place.float[0] += delta.x;
                place.float[1] += delta.y;
            }
            WindowChange::Drop(dock) => place.dock = dock,
            WindowChange::Resize(to) => {
                let Some(drawn) = drawn else { return };
                // A docked window's edge sets its width (or height, at the bottom); a floating one's corner sets both.
                let f = drawn.frame;
                let size = match place.dock {
                    Dock::Left => to.x - f.min.x,
                    Dock::Right => f.max.x - to.x,
                    Dock::Bottom => f.max.y - to.y,
                    Dock::Float => {
                        let most = area.map_or(egui::Vec2::INFINITY, |a| a.max - f.min);
                        let size = (to - f.min).max(MIN_FLOAT).min(most);
                        place.float[2] = size.x;
                        place.float[3] = size.y;
                        return;
                    }
                };
                // The Panel window keeps a width of its own for wide content (the pseudo-code).
                if drawn.wide {
                    place.wide = size.max(1.0);
                } else {
                    place.size = size.max(1.0);
                }
            }
            WindowChange::Collapse(collapsed) => place.collapsed = collapsed,
            WindowChange::Open(open) => place.open = open,
            WindowChange::Default => *place = id.default_place(),
        }
    }

    /// Write the windows' places to the settings file, the other settings as it has them; docked sizes as
    /// the layout kept them (within the window).
    /// Show a task's layout, its tab, and its panel, the user's own layout kept aside and not written; none:
    /// the user's own layout back.
    fn layout_preset(&mut self, preset: Option<crate::ui::windows::Preset>) {
        use crate::ui::windows::Preset;
        let Some(preset) = preset else {
            if let Some(custom) = self.model.custom.take() {
                self.model.layout = custom;
            }
            self.model.preset = None;
            return;
        };
        if self.model.preset.is_none() {
            self.model.custom = Some(self.model.layout);
        }
        self.model.layout = preset.layout();
        self.model.preset = Some(preset);
        // The tab it shows, if the investigation has its feature; the Frame graph's with its DAG.
        let tab = match preset {
            Preset::Explore => DockTab::default(),
            Preset::Experiment => crate::feature::experiments::TAB,
            Preset::Debug => crate::feature::graph::TAB,
        };
        if self.features.feature(tab.0).is_some() || tab == DockTab::default() {
            self.apply_now(ViewerAction::SelectTab(tab));
        }
        if preset == Preset::Debug && self.features.feature(tab.0).is_some() {
            self.apply_now(ViewerAction::SetPanel(crate::shot::PanelMode::Dag));
        }
    }

    pub(super) fn save_layout(&mut self) {
        if let Some(r) = self.renderer.as_ref() {
            let l = r.frame_layout();
            for w in l.windows.iter().flatten().filter(|w| !w.collapsed) {
                // Each docked window keeps the size it was drawn at; floating ones keep their own.
                let place = self.model.layout.window_mut(w.id);
                let size = match w.dock {
                    crate::ui::windows::Dock::Bottom => w.frame.height(),
                    crate::ui::windows::Dock::Float => continue,
                    _ => w.frame.width(),
                };
                *(if w.wide {
                    &mut place.wide
                } else {
                    &mut place.size
                }) = size.round();
            }
            for place in &mut self.model.layout.windows {
                place.float = place.float.map(f32::round);
            }
        }
        let Some(path) = self.options.settings.clone() else {
            return;
        };
        if let Err(e) = crate::config::Config::save_layout(&path, self.model.layout) {
            self.popups.push(
                Popup::new(crate::i18n::tr("ui-layout_not_saved"), format!("{e:#}"))
                    .closing_after(8.0),
            );
        }
    }

    /// Tell the current tab's feature (src/feature/) it was selected.
    pub(super) fn select_feature(&mut self) {
        let tab = self.model.tab;
        self.with_features(|features, host| {
            if let Some(state) = features.state_mut(tab.0) {
                state.selected(host);
            }
        });
    }

    /// Update every feature: what its UI asked, done with the viewer.
    pub(super) fn update_features(&mut self) {
        self.with_features(|features, host| {
            features.states_mut().for_each(|state| state.update(host))
        });
    }

    /// Run `f` on the features with the viewer as their host, then apply what they asked of it.
    pub(super) fn with_features(
        &mut self,
        f: impl FnOnce(&mut crate::feature::Features, &mut dyn crate::feature::Host),
    ) {
        let mut features = std::mem::take(&mut self.features);
        f(&mut features, self);
        self.features = features;
        for action in std::mem::take(&mut self.feature_actions) {
            self.apply(action);
        }
    }

    /// Set a value of the live state, as its dock slider does: taking hold of an animated value stops the
    /// animation where it is; the values linked to it follow.
    pub(super) fn set_live_value(&mut self, name: &str, value: f32) {
        if self.model.playing && self.animated(name) {
            self.stop();
        }
        let linked = investigation::current().linked_params(name, value);
        self.model.state.set(name, value);
        for (k, v) in &linked {
            self.model.state.set(k, *v);
        }
        if let Some(free) = self.model.free_view.as_mut() {
            // The free camera the frame shows is the user's override: it takes the value, and those linked to it.
            for (k, v) in
                std::iter::once((name, value)).chain(linked.iter().map(|(k, v)| (&**k, *v)))
            {
                crate::values::Reflect::set(free, k, crate::values::Value::F32(v));
            }
        }
    }

    /// Set a value by key, as the dock's slider for it does: the same code path, so the RPC session's
    /// `values.set` and the dock cannot set a value differently.
    pub fn set_value(&mut self, name: &str, value: f32) {
        self.set_live_value(name, value);
    }

    /// The cameras the frame shows: the main one and the free one.
    pub fn cameras(&self) -> (crate::camera::OrbitCamera, crate::camera::FreeCamera) {
        let state = self.render_state();
        (state.camera, state.free_camera)
    }

    /// Places the main camera as the dock's camera sliders do: the intro and any play stop.
    pub fn place_camera(&mut self, camera: crate::camera::OrbitCamera) {
        self.model.focus = ViewId::MAIN;
        self.apply(ViewerAction::SetCamera(camera));
    }

    /// Places the free camera, its `on` showing the scene from it (or hiding it again).
    pub fn place_free_camera(&mut self, free: crate::camera::FreeCamera) {
        self.model.free_view = Some(free);
        self.model.state.free_camera = free;
    }
}

impl crate::feature::Host for App {
    fn state(&self) -> &ShotState {
        &self.model.state
    }

    fn state_mut(&mut self) -> &mut ShotState {
        &mut self.model.state
    }

    fn interactive(&self) -> bool {
        !self.timeline_playing()
    }

    fn ready(&self) -> bool {
        self.renderer.is_some() && !self.model.timeline_mode
    }

    fn default_state(&mut self, demo: DemoId) -> ShotState {
        App::default_state(self, demo)
    }

    fn set_state(&mut self, state: ShotState) {
        self.stop();
        self.intro = None;
        self.model.state = state;
    }

    fn show(&mut self, state: ShotState) {
        self.set_state(state);
        self.model.demo_time = 0.0;
        self.model.drift_from = 0.0;
        self.show_tab();
    }

    fn set_value(&mut self, key: &'static str, value: f32) {
        self.set_live_value(key, value);
    }

    fn renderer(&mut self) -> Option<&mut Renderer> {
        self.renderer.as_mut()
    }

    fn act(&mut self, action: ViewerAction) {
        self.feature_actions.push(action);
    }

    fn pointer(&mut self, at: [f32; 2], press: Option<bool>) {
        self.cursor_moved(Vec2::from(at));
        if let Some(pressed) = press {
            self.mouse_button(MouseButton::Left, pressed);
        }
    }

    fn tab(&self) -> DockTab {
        self.model.tab
    }

    fn timeline_chapter(&self) -> Option<u32> {
        self.timeline
            .as_ref()
            .filter(|_| self.model.timeline_mode)
            .map(|t| t.chapter_at(self.model.timeline_frame).number)
    }

    /// Paused: the caption at or last before the frame, and the one before that.
    fn captions(&self) -> (Option<String>, Option<String>) {
        let Some(t) = self
            .timeline
            .as_ref()
            .filter(|_| self.model.timeline_mode && !self.model.playing)
        else {
            return (None, None);
        };
        let (_, beat) = t.beat_at(self.model.timeline_frame);
        let at = beat
            .captions
            .iter()
            .rposition(|c| c.start <= self.model.timeline_frame);
        (
            at.and_then(|i| i.checked_sub(1))
                .map(|i| beat.captions[i].text.clone()),
            at.map(|i| beat.captions[i].text.clone()),
        )
    }
}
