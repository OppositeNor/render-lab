//! A feature's durable choices and the messages its view sends to change them.
//! A saved viewer model shares each feature until its first edit.

use super::{DemoChange, DockTab, Features, ShotState};
use crate::view::ViewId;
use crate::viewer::Change;
use std::any::Any;
use std::sync::Arc;

/// The payload stays typed by its feature, including features supplied by packages.
#[derive(Clone)]
pub struct FeatureMsg(Arc<dyn Any + Send + Sync>);

impl FeatureMsg {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Arc::new(value))
    }

    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref()
    }
}

impl PartialEq for FeatureMsg {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for FeatureMsg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("FeatureMsg")
            .field(&(*self.0).type_id())
            .finish()
    }
}

pub trait FeatureModel: Any + Send + Sync {
    fn clone_box(&self) -> Box<dyn FeatureModel>;
    fn update(&mut self, _msg: &FeatureMsg, _cx: &mut FeatureUpdate<'_>) {}
    fn selected(&mut self, _cx: &mut FeatureUpdate<'_>) {}
    fn demo_selected(&mut self, _change: &DemoChange, _cx: &mut FeatureUpdate<'_>) {}
    /// During playback the timeline owns the shot. Keep the last interactive edit status then.
    fn unsaved(&self, _shot: Option<&ShotState>) -> Option<String> {
        None
    }
    fn view_state(&self, _view: ViewId, _live: &ShotState) -> Option<ShotState> {
        None
    }
    fn set_value(&mut self, _view: ViewId, _key: &'static str, _value: f32) -> bool {
        false
    }
}

impl dyn FeatureModel {
    pub fn downcast_ref<T: FeatureModel>(&self) -> Option<&T> {
        (self as &dyn Any).downcast_ref()
    }
}

impl FeatureModel for () {
    fn clone_box(&self) -> Box<dyn FeatureModel> {
        Box::new(())
    }
}

/// A hook reads the current shot and returns actions in the order they should run.
pub struct FeatureUpdate<'a> {
    pub(crate) shot: &'a ShotState,
    pub(crate) tab: DockTab,
    pub(crate) interactive: bool,
    pub(crate) ready: bool,
    pub(crate) scenes: &'a mut dyn crate::viewer::Scenes,
    pub(crate) actions: Vec<Change>,
}

impl FeatureUpdate<'_> {
    pub fn state(&self) -> &ShotState {
        self.shot
    }
    pub fn tab(&self) -> DockTab {
        self.tab
    }
    pub fn interactive(&self) -> bool {
        self.interactive
    }
    pub fn ready(&self) -> bool {
        self.ready
    }
    pub fn default_state(&mut self, demo: crate::shot::DemoId) -> ShotState {
        self.scenes.default_state(demo)
    }
    pub fn act(&mut self, action: Change) {
        self.actions.push(action);
    }
}

#[derive(Clone)]
struct Entry {
    id: &'static str,
    data: Arc<Box<dyn FeatureModel>>,
}

impl Clone for Box<dyn FeatureModel> {
    fn clone(&self) -> Self {
        self.clone_box()
    }
}

impl Entry {
    fn edit(&mut self) -> &mut dyn FeatureModel {
        Arc::make_mut(&mut self.data).as_mut()
    }
}

#[derive(Clone, Default)]
pub(crate) struct Models(Vec<Entry>);

impl PartialEq for Models {
    fn eq(&self, other: &Self) -> bool {
        self.0.len() == other.0.len()
            && self
                .0
                .iter()
                .zip(&other.0)
                .all(|(a, b)| a.id == b.id && Arc::ptr_eq(&a.data, &b.data))
    }
}

impl std::fmt::Debug for Models {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|entry| entry.id))
            .finish()
    }
}

impl Models {
    pub fn new(features: &Features) -> Self {
        Self(
            features
                .held
                .iter()
                .map(|h| Entry {
                    id: h.feature.id(),
                    data: Arc::new(h.feature.model()),
                })
                .collect(),
        )
    }

    pub fn get(&self, id: &str) -> Option<&dyn FeatureModel> {
        self.0
            .iter()
            .find(|m| m.id == id)
            .map(|m| m.data.as_ref().as_ref())
    }

    pub fn edit(&mut self, id: &str) -> Option<&mut dyn FeatureModel> {
        self.0.iter_mut().find(|m| m.id == id).map(Entry::edit)
    }

    pub fn ids(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.iter().map(|m| m.id)
    }

    pub fn unsaved(&self, shot: Option<&ShotState>) -> Option<String> {
        self.0.iter().find_map(|m| m.data.unsaved(shot))
    }

    pub fn view_state(&self, view: ViewId, live: &ShotState) -> Option<ShotState> {
        self.0.iter().find_map(|m| m.data.view_state(view, live))
    }

    pub fn set_value(&mut self, view: ViewId, key: &'static str, value: f32) {
        self.0
            .iter_mut()
            .any(|m| m.edit().set_value(view, key, value));
    }
}

impl Features {
    /// Refresh only the views whose model changed. The weak reference lets an edit
    /// invalidate the view without retaining a second copy of every shot.
    pub(crate) fn refresh(&mut self, id: &str, models: &Models) {
        let held = self
            .held
            .iter_mut()
            .find(|h| h.feature.id() == id)
            .expect("registered feature");
        let entry = models
            .0
            .iter()
            .find(|m| m.id == id)
            .expect("registered model");
        if held
            .shown
            .as_ref()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|m| Arc::ptr_eq(&m, &entry.data))
        {
            return;
        }
        held.state.sync(entry.data.as_ref().as_ref());
        held.shown = Some(Arc::downgrade(&entry.data));
    }
}
