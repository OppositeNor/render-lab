//! The experiment's file effects. An existing file and unsaved changes each need a separate confirmation.

use super::{Trial, ViewContext};
use crate::experiment::{Compare, Experiment, Preset, Source};
use crate::feature::FeatureUpdate;
use crate::i18n::{args, tr_with};
use crate::shot::ShotState;
use crate::viewer::Change;
use anyhow::Result;

/// A question the tools ask before they act.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Pending {
    Replace(String),
    Load(usize),
}

#[derive(Clone)]
pub(super) struct Saved {
    pub(super) name: String,
    live: ShotState,
    reference: Option<ShotState>,
}

#[derive(Clone)]
pub(super) enum Effect {
    Refresh,
    SaveExperiment(String, bool),
    LoadExperiment(Preset),
    Measure,
}

pub(super) enum Readout {
    Presets(Vec<Preset>),
    Replace(String),
    Saved(String, Result<String, String>, Vec<Preset>),
    Loaded(Result<Box<Saved>, String>),
    Measured(Option<(crate::metrics::Measurement, [u32; 2])>),
    Unavailable,
}

impl Effect {
    pub(super) fn run(self, cx: &mut ViewContext<'_>) -> Readout {
        match self {
            Self::Refresh => Readout::Presets(crate::experiment::presets()),
            Self::SaveExperiment(name, replace) => {
                if !replace && crate::experiment::user_file(&name).is_ok_and(|p| p.exists()) {
                    return Readout::Replace(name);
                }
                let defaults = cx.default_state(cx.state().demo);
                let trial = &cx.model::<super::ExperimentModel>().trial;
                let data = Experiment::capture(
                    &name,
                    cx.state(),
                    &defaults,
                    trial.session.reference.as_ref(),
                );
                let result = crate::experiment::save_user(&data)
                    .map(|path| path.display().to_string())
                    .map_err(|e| format!("{e:#}"));
                Readout::Saved(name, result, crate::experiment::presets())
            }
            Self::LoadExperiment(preset) => Readout::Loaded(
                load(&preset, cx)
                    .map(Box::new)
                    .map_err(|e| format!("{e:#}")),
            ),
            Self::Measure => {
                let Some(renderer) = cx.renderer() else {
                    return Readout::Unavailable;
                };
                Readout::Measured(super::measure(renderer))
            }
        }
    }
}

/// Apply the experiment's base and camera over its demonstration's defaults, then derive the reference.
fn load(preset: &Preset, cx: &mut ViewContext<'_>) -> Result<Saved> {
    let experiment = preset.load()?;
    experiment.check()?;
    let mut live = cx.default_state(experiment.start_demo()?);
    experiment.apply(&mut live, &experiment.base)?;
    let reference = match experiment.reference_values() {
        Some(values) => {
            let mut reference = live.clone();
            experiment.apply(&mut reference, &values)?;
            Some(reference)
        }
        None => None,
    };
    Ok(Saved {
        name: preset.name.clone(),
        live,
        reference,
    })
}

impl Trial {
    pub(super) fn readout(&mut self, result: &Readout, cx: &mut FeatureUpdate<'_>) {
        match result {
            Readout::Presets(list) => self.session.presets.clone_from(list),
            Readout::Replace(name) => self.pending = Some(Pending::Replace(name.clone())),
            Readout::Saved(name, result, list) => {
                self.pending = None;
                self.session.message = Some(match result {
                    Ok(path) => self.saved(name, path, cx.state()),
                    Err(message) => message.clone(),
                });
                self.session.presets.clone_from(list);
            }
            Readout::Loaded(Ok(saved)) => {
                self.saved = Some(saved.as_ref().clone());
                self.session.reference.clone_from(&saved.reference);
                if saved.reference.is_some() && self.session.compare == Compare::Off {
                    self.session.compare = Compare::Wipe;
                }
                self.session.measurement = None;
                self.session.message = Some(tr_with(
                    "experiments-loaded",
                    args!(name = saved.name.clone()),
                ));
                cx.act(Change::SetShot(Box::new(saved.live.clone())));
            }
            Readout::Loaded(Err(message)) => self.session.message = Some(message.clone()),
            Readout::Measured(result) => self.measured(*result, cx.state()),
            Readout::Unavailable => {}
        }
    }

    fn saved(&mut self, name: &str, path: &str, live: &ShotState) -> String {
        self.saved = Some(Saved {
            name: name.to_string(),
            live: live.clone(),
            reference: self.session.reference.clone(),
        });
        let shipped = self
            .session
            .presets
            .iter()
            .any(|p| p.name == name && matches!(p.source, Source::Shipped(_)));
        if shipped {
            tr_with(
                "experiments-saved_beside_shipped",
                args!(path = path, name = name),
            )
        } else {
            tr_with("experiments-saved", args!(path = path))
        }
    }

    /// A different camera alone does not change the values that an experiment saves.
    pub(super) fn changed(&self, live: &ShotState) -> bool {
        let reference = self.session.reference.as_ref().map(|r| &r.values);
        match (&self.saved, &self.defaults) {
            (Some(saved), _) => {
                saved.live.demo != live.demo
                    || saved.live.values != live.values
                    || saved.reference.as_ref().map(|r| &r.values) != reference
            }
            (None, Some(defaults)) => {
                self.used && (live.values != defaults.values || reference.is_some())
            }
            (None, None) => false,
        }
    }
}
