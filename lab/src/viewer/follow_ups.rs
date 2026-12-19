//! A message sent through `update`, then the follow-ups it left for the features run with the viewer as their
//! host: the same code for the viewer (`App`) and for the tests' viewer without a GPU.

use super::msg::{After, Change, GestureId, Msg, Outcome, Refusal, Source};
use crate::feature::{DemoChange, Features, Host};
use crate::ui::DockTab;

/// A viewer that follow-ups run on: the features' host, with `update` over its parts and its features.
pub(super) trait Viewer: Host {
    /// `msg` through `update` with the viewer's parts; the follow-ups it leaves are not run.
    fn update_model(&mut self, msg: Msg) -> Result<Outcome, Refusal>;
    /// The features; taken out while a hook runs with the viewer as its host.
    fn features_mut(&mut self) -> &mut Features;
    /// What the features asked of the viewer (`Host::act`) since it was last taken.
    fn take_feature_actions(&mut self) -> Vec<Change>;
    /// The tab the viewer opened on.
    fn opened(&self) -> Option<DockTab>;
    /// The features ran with the viewer as their host, the main camera `before` them: one that wrote it directly
    /// (`Host::state_mut`) moved it.
    fn features_ran(&mut self, before: crate::camera::OrbitCamera);
}

/// Send `msg` through `update`, then run what it left for the features, in order; the outcome lists the
/// follow-ups, already run. A refusal leaves the model as it was.
pub(super) fn send(viewer: &mut impl Viewer, msg: Msg) -> Result<Outcome, Refusal> {
    let source = msg.source.clone();
    let gesture = msg.gesture;
    let outcome = viewer.update_model(msg)?;
    for after in outcome.after.clone() {
        run_after(viewer, after, &source, gesture);
    }
    Ok(outcome)
}

/// One follow-up of a change `source` sent: a feature's hook with the viewer as its host, or an action asked
/// while a follow-up waited.
fn run_after(viewer: &mut impl Viewer, after: After, source: &Source, gesture: Option<GestureId>) {
    let again = |change| Msg {
        source: source.clone(),
        gesture,
        change,
    };
    match after {
        After::SelectFeature => select_feature(viewer, viewer.tab()),
        After::FeatureValue { view, key, value } => with_features(viewer, |features, _| {
            for state in features.states_mut() {
                if state.set_value(view, key, value) {
                    break;
                }
            }
        }),
        After::DemoSelected {
            old,
            old_defaults,
            defaults,
        } => {
            let change = DemoChange {
                opened: viewer.opened(),
                old: &old,
                old_defaults: &old_defaults,
                defaults: &defaults,
            };
            // Every feature sees the change (the experiment may carry the changed values over).
            with_features(viewer, |features, host| {
                for state in features.states_mut() {
                    state.demo_selected(&change, host);
                }
            });
            let _ = send(viewer, again(Change::SettleDemo));
        }
        After::Then(action) => {
            let _ = send(viewer, again(action));
        }
    }
}

/// Tell the feature of `tab` (src/feature/) it was selected.
pub(super) fn select_feature(viewer: &mut impl Viewer, tab: DockTab) {
    with_features(viewer, |features, host| {
        if let Some(state) = features.state_mut(tab.0) {
            state.selected(host);
        }
    });
}

/// Run `f` on the features with the viewer as their host, then apply what they asked of it, as the user's.
pub(super) fn with_features<V: Viewer>(
    viewer: &mut V,
    f: impl FnOnce(&mut Features, &mut dyn Host),
) {
    let camera = viewer.state().camera;
    let mut features = std::mem::take(viewer.features_mut());
    f(&mut features, viewer);
    *viewer.features_mut() = features;
    viewer.features_ran(camera);
    for action in viewer.take_feature_actions() {
        let _ = send(viewer, Msg::user(action));
    }
}
