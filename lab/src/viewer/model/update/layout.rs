//! The windows' layout: a window moved, docked, resized, collapsed, opened, or closed; a task's layout; the layout
//! written to the settings.

use super::Updater;
use crate::popup::Popup;
use crate::ui::windows::{Preset, WindowId};
use crate::ui::{DockTab, WindowChange};
use crate::viewer::Change;

impl Updater<'_, '_> {
    /// `SaveLayout`, `ResetLayout`, and `LayoutPreset`.
    pub(super) fn layout_action(&mut self, action: Change) {
        match action {
            // A window changed by hand: the layout is the user's own again, and written.
            Change::SaveLayout => {
                self.m.preset = None;
                self.m.custom = None;
                self.save_layout();
            }
            Change::ResetLayout => {
                self.m.preset = None;
                self.m.custom = None;
                self.m.layout = Default::default();
                self.save_layout();
            }
            Change::LayoutPreset(preset) => self.layout_preset(preset),
            _ => {}
        }
    }

    /// Move, dock, resize, collapse, open, or close window `id` (src/ui/windows.rs), from where the last
    /// frame drew it.
    pub(super) fn change_window(&mut self, id: WindowId, change: WindowChange) {
        use crate::ui::windows::{Dock, MIN_FLOAT};
        let drawn = self
            .cx
            .renderer
            .as_deref()
            .and_then(|r| r.frame_layout().window(id));
        let area = self.cx.renderer.as_deref().map(|r| r.frame_layout().area);
        let place = self.m.layout.window_mut(id);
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
                place.float[0] += delta[0];
                place.float[1] += delta[1];
            }
            WindowChange::Drop(dock) => place.dock = dock,
            WindowChange::Resize(to) => {
                let Some(drawn) = drawn else { return };
                let to = egui::pos2(to[0], to[1]);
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

    /// Show a task's layout, its tab, and its panel, the user's own layout kept aside and not written; none:
    /// the user's own layout back.
    fn layout_preset(&mut self, preset: Option<Preset>) {
        let Some(preset) = preset else {
            if let Some(custom) = self.m.custom.take() {
                self.m.layout = custom;
            }
            self.m.preset = None;
            return;
        };
        if self.m.preset.is_none() {
            self.m.custom = Some(self.m.layout);
        }
        self.m.layout = preset.layout();
        self.m.preset = Some(preset);
        // The tab it shows, if the investigation has its feature; the Frame graph's with its DAG.
        let tab = match preset {
            Preset::Explore => DockTab::default(),
            Preset::Experiment => crate::feature::experiments::TAB,
            Preset::Debug => crate::feature::graph::TAB,
        };
        if self.cx.features.feature(tab.0).is_some() || tab == DockTab::default() {
            self.apply_now(Change::SelectTab(tab));
        }
        if preset == Preset::Debug && self.cx.features.feature(tab.0).is_some() {
            self.apply_now(Change::SetPanel(crate::shot::PanelMode::Dag));
        }
    }

    /// Write the windows' places to the settings file, the other settings as it has them; docked sizes as
    /// the layout kept them (within the window).
    fn save_layout(&mut self) {
        if let Some(r) = self.cx.renderer.as_deref() {
            let l = r.frame_layout();
            for w in l.windows.iter().flatten().filter(|w| !w.collapsed) {
                // Each docked window keeps the size it was drawn at; floating ones keep their own.
                let place = self.m.layout.window_mut(w.id);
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
            for place in &mut self.m.layout.windows {
                place.float = place.float.map(f32::round);
            }
        }
        let Some(path) = self.cx.options.settings.clone() else {
            return;
        };
        if let Err(e) = crate::config::Config::save_layout(&path, self.m.layout) {
            self.cx.popups.push(
                Popup::new(crate::i18n::tr("ui-layout_not_saved"), format!("{e:#}"))
                    .closing_after(8.0),
            );
        }
    }
}
