//! The Experiments tab's snapshot pages: the tab, a comparison with a reference, the session carried across
//! demonstrations, and saving over a file.

use super::{Asked, Experiments, Pending};
use crate::experiment::Compare;
use crate::feature::{Snapshot, ViewContext};
use crate::investigation;
use crate::values::{self, Entry, Reflect};
use crate::viewer::Change;
use anyhow::Result;

impl Experiments {
    /// One step of `page`. The demonstration at its defaults, rendered over eighteen frames; `viewer-compare`
    /// first sets it as the reference, moves one engine setting (else any ranged value) to its other end,
    /// compares them with a wipe, and measures them before the fifteenth; `viewer-compare-stale` then puts the
    /// value back before the sixteenth, so the measurement no longer shows the live state;
    /// `viewer-compare-drag` drags the wipe's line instead of measuring (`drag_step`); `viewer-compare-paused`
    /// pauses the reference at the sixth and resumes it at the fourteenth, so it is still warming up.
    /// `viewer-experiments-session` changes demonstrations (`session_step`).
    pub(super) fn page_step(
        &mut self,
        page: &str,
        step: usize,
        host: &mut ViewContext<'_>,
    ) -> Result<Snapshot> {
        if page == "viewer-experiments-session" {
            return Ok(self.session_step(step, host));
        }
        if page == "viewer-experiments-overwrite" {
            return self.overwrite_step(step, host);
        }
        let stale_page = page == "viewer-compare-stale";
        let drag_page = page == "viewer-compare-drag";
        let paused_page = page == "viewer-compare-paused";
        let compare = page == "viewer-compare" || stale_page || drag_page || paused_page;
        if paused_page && (step == 6 || step == 14) {
            self.pause_step(step == 6, host);
        }
        if drag_page && let Some(next) = self.drag_step(step, host) {
            return Ok(next);
        }
        if step == 0 {
            let defaults = host.default_state(host.state().demo);
            host.act(Change::ReplaceShot(Box::new(defaults)));
            if compare {
                // The comparison page: the defaults as the reference, then one ranged value moved to its far end.
                self.request(host, Asked::SetReference);
                if let Some((key, now, to)) = move_far(host) {
                    self.report
                        .push(format!("reference compared with {key} {now} → {to}"));
                }
                self.request(host, Asked::SetCompare(Compare::Wipe));
                // A setting baked into the scene data: its build waited for, so the snapshot shows it.
                let state = host.state().clone();
                if let Some(renderer) = host.renderer() {
                    renderer.prepare_scene_data(&state);
                }
            }
        }
        if step == 18 {
            if let Some(m) = self.trial.session.measurement {
                self.report.push(format!(
                    "PSNR {:.2} dB, SSIM {:.4}, FLIP {:.4}",
                    m.psnr, m.ssim, m.flip
                ));
            }
            if paused_page {
                let n = self.reference_frames;
                self.report.push(format!(
                    "A rendered {n} frames since, {}",
                    if n < super::WARM_FRAMES {
                        "warming up"
                    } else {
                        "warm"
                    }
                ));
            } else if compare && !drag_page {
                let state = host.state().clone();
                let status = match (self.trial.session.measurement.is_some(), self.stale(&state)) {
                    (false, _) => "no measurement",
                    (true, false) => "measurement current",
                    (true, true) => "measurement stale",
                };
                self.report.push(status.into());
            }
            return Ok(Snapshot::Done(self.report.join("; ")));
        }
        if compare && !drag_page && !paused_page && step == 15 {
            self.request(host, Asked::Measure);
        }
        if stale_page
            && step == 16
            && let Some(e) = ranged_entry()
        {
            // The moved value goes back to its default: the live state is no longer the one measured.
            let default = host.default_state(host.state().demo).p(e.key);
            host.act(Change::SetLiveValue {
                key: e.key.into(),
                value: default,
            });
            self.report.push(format!("{} back to {default}", e.key));
        }
        Ok(Snapshot::Settle)
    }

    /// `viewer-experiments-session`, from the carry off as Explore opens the viewer: a value moved and another
    /// demonstration selected (step 0); what that kept of the value, then the carry on, the value moved again,
    /// and another demonstration selected (step 1); what that kept (step 2); settled until step 8.
    fn session_step(&mut self, step: usize, host: &mut ViewContext<'_>) -> Snapshot {
        match step {
            0 | 1 => {
                // Each switch starts from a moved value; the first with the carry off, the second with it on.
                if step == 0 {
                    let defaults = host.default_state(host.state().demo);
                    host.act(Change::ReplaceShot(Box::new(defaults)));
                    self.request(host, Asked::SetCarry(false));
                } else {
                    self.report_carried(host);
                    self.request(host, Asked::SetCarry(true));
                }
                let demo = host.state().demo;
                let other = investigation::current()
                    .demos()
                    .iter()
                    .copied()
                    .find(|d| *d != demo);
                let (Some((key, now, to)), Some(other)) = (move_far(host), other) else {
                    return Snapshot::Done("needs a ranged value and two demonstrations".into());
                };
                self.report.push(format!(
                    "{key} {now} → {to}, {} → {}",
                    demo.key(),
                    other.key()
                ));
                host.act(Change::SelectDemo(other));
                Snapshot::Settle
            }
            2 => {
                self.report_carried(host);
                Snapshot::Settle
            }
            8.. => Snapshot::Done(self.report.join("; ")),
            _ => Snapshot::Settle,
        }
    }

    /// `viewer-experiments-overwrite`: an experiment saved under the page's own name, a value moved, and saved
    /// again under it, which asks to replace the file and leaves it as it was (step 0); Home, which asks to
    /// discard the unsaved change (step 2); both questions shown, then Replace, which writes the file, and the
    /// file removed (step 8). A file of that name the page did not write is left alone.
    fn overwrite_step(&mut self, step: usize, host: &mut ViewContext<'_>) -> Result<Snapshot> {
        const NAME: &str = "render-lab-snapshot-overwrite";
        let path = crate::experiment::user_file(NAME)?;
        let read = || std::fs::read_to_string(&path).unwrap_or_default();
        match step {
            0 => {
                if path.exists() {
                    return Ok(Snapshot::Done(format!(
                        "{} exists: left alone, nothing checked",
                        path.display()
                    )));
                }
                let defaults = host.default_state(host.state().demo);
                host.act(Change::ReplaceShot(Box::new(defaults)));
                self.request(host, Asked::SavePreset(NAME.into()));
                let first = read();
                move_far(host);
                self.request(host, Asked::SavePreset(NAME.into()));
                let asked = matches!(&self.trial.pending, Some(Pending::Replace(n)) if n == NAME);
                self.report.push(format!(
                    "saved; saved again: {}, file {}",
                    if asked {
                        "asked to replace"
                    } else {
                        "not asked"
                    },
                    if read() == first {
                        "unchanged"
                    } else {
                        "changed"
                    }
                ));
                self.report_page = first;
            }
            2 => {
                host.act(Change::Home);
                self.report.push(format!(
                    "Home: {}",
                    if self.trial.unsaved {
                        "asked to discard"
                    } else {
                        "nothing unsaved"
                    }
                ));
            }
            8 => {
                // The questions are on the last frame drawn; Replace now writes the file, which then goes.
                self.request(host, Asked::ReplacePreset(NAME.into()));
                let replaced = read() != self.report_page;
                std::fs::remove_file(&path).ok();
                self.report.push(format!(
                    "Replace: file {}; removed",
                    if replaced {
                        "written"
                    } else {
                        "unchanged"
                    }
                ));
                return Ok(Snapshot::Done(self.report.join("; ")));
            }
            _ => {}
        }
        Ok(Snapshot::Settle)
    }

    /// `viewer-compare-drag`'s drag of the wipe's line through the viewer's input, below the views' titles:
    /// the pointer onto the line (step 4), pressed (5), moved a fifth of the view's width to the right in five
    /// steps (6 to 10), and released (11); then the split and the camera reported (12). None: not a drag step.
    fn drag_step(&mut self, step: usize, host: &mut ViewContext<'_>) -> Option<Snapshot> {
        const BY: f32 = 0.2;
        if !(4..=12).contains(&step) {
            return None;
        }
        let [x, y, w, h] = host
            .renderer()?
            .frame_layout()
            .viewport_px()
            .map(|v| v as f32);
        let (split, camera) = *self
            .page_drag
            .get_or_insert((self.trial.session.split, host.state().camera));
        let at = |share: f32| [x + w * (split + share * BY), y + h * 0.6];
        match step {
            4 => host.pointer(at(0.0), None),
            5 => host.pointer(at(0.0), Some(true)),
            6..=10 => host.pointer(at((step - 5) as f32 / 5.0), None),
            11 => host.pointer(at(1.0), Some(false)),
            _ => {
                let kept = if host.state().camera == camera {
                    "camera kept"
                } else {
                    "camera moved"
                };
                self.report.push(format!(
                    "wipe dragged: split {split:.3} → {:.3} (expected {:.3}), {kept}",
                    self.trial.session.split,
                    split + BY
                ));
                return Some(Snapshot::Settle);
            }
        }
        Some(Snapshot::Render)
    }

    /// `viewer-compare-paused`: the reference paused (`pause`) or resumed, and whether the last frame drew it.
    fn pause_step(&mut self, pause: bool, host: &mut ViewContext<'_>) {
        let drawn = host
            .renderer()
            .and_then(|r| r.read_view(crate::renderer::ViewKind::Reference))
            .is_some();
        self.request(host, Asked::PauseReference(pause));
        let did = if pause {
            "paused"
        } else {
            "resumed"
        };
        self.report
            .push(format!("A {did} (the frame before drew A: {drawn})"));
    }

    /// For the session page's report: whether the carry is on, and whether the moved value kept its value
    /// through the switch or is at the new demonstration's default.
    fn report_carried(&mut self, host: &mut ViewContext<'_>) {
        let Some(e) = ranged_entry() else {
            return;
        };
        let now = host.state().p(e.key);
        let default = host.default_state(host.state().demo).p(e.key);
        let carry = if self.trial.carries() {
            "on"
        } else {
            "off"
        };
        let kept = if now == default {
            "its default"
        } else {
            "carried"
        };
        self.report
            .push(format!("carry {carry}: {} = {now} ({kept})", e.key));
    }
}

/// The value the pages move: an engine setting with a range, else any ranged value of the dock (no camera
/// value, no choice, no vector).
fn ranged_entry() -> Option<&'static Entry> {
    let entries = values::list();
    let camera = crate::camera::OrbitCamera::schema();
    let ranged = |e: &&'static Entry| {
        e.range.is_some()
            && e.components.is_empty()
            && e.choices.is_none()
            && !camera.iter().any(|c| std::ptr::eq(c, *e))
    };
    entries
        .iter()
        .copied()
        .find(|e| e.engine.is_some() && ranged(e))
        .or_else(|| {
            entries
                .iter()
                .copied()
                .find(|e| ranged(e) && !e.labels.is_empty())
        })
}

/// The pages' value moved to whichever end of its range is farther from where it is: its key, from, and to.
fn move_far(host: &mut ViewContext<'_>) -> Option<(&'static str, f32, f32)> {
    let e = ranged_entry()?;
    let (lo, hi) = e.range.expect("ranged");
    let now = host.state().p(e.key);
    let to = if (now - lo).abs() > (now - hi).abs() {
        lo
    } else {
        hi
    };
    host.act(Change::SetLiveValue {
        key: e.key.into(),
        value: to,
    });
    Some((e.key, now, to))
}
