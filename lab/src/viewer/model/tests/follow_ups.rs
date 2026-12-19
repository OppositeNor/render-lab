//! A message's follow-ups run as the viewer runs them (`follow_ups::send`), without a GPU: two test features
//! beside the lab's record when their tab is told it was selected, and act as a package's feature may.

use super::{Parts, model, with_test};
use crate::feature::{DemoChange, Feature, FeatureState, Host, ShowTab};
use crate::renderer::Renderer;
use crate::shot::{DemoId, PanelMode, ShotState, Timeline};
use crate::ui::DockTab;
use crate::view::ViewId;
use crate::viewer::ViewerExit;
use crate::viewer::effect::Effect;
use crate::viewer::follow_ups::{self, Viewer};
use crate::viewer::model::{Model, TimelineFacts};
use crate::viewer::msg::{After, Change, Msg, Outcome, Refusal, Source};
use std::cell::{Cell, RefCell};

const X: DockTab = DockTab("test-x");
const Y: DockTab = DockTab("test-y");

thread_local! {
    /// What the test features' states were told, in order.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The actions X's `show` returns, once.
    static SHOW: RefCell<Option<Vec<Change>>> = const { RefCell::new(None) };
    /// The action X's state asks of the viewer (`Host::act`) when the demonstration changes, once.
    static ON_DEMO: RefCell<Option<Change>> = const { RefCell::new(None) };
    /// X's state holds unsaved work.
    static UNSAVED: Cell<bool> = const { Cell::new(false) };
}

fn log(line: String) {
    LOG.with_borrow_mut(|l| l.push(line));
}

fn logged() -> Vec<String> {
    LOG.with_borrow(|l| l.clone())
}

/// A test feature with a tab; X's also adds the reference view.
struct TestFeature(DockTab);

impl Feature for TestFeature {
    fn id(&self) -> &'static str {
        self.0.0
    }

    fn label(&self) -> Option<String> {
        Some(self.0.0.to_string())
    }

    fn order(&self) -> i32 {
        2000
    }

    fn show(&self, tab: &mut ShowTab) {
        if self.0 == X
            && let Some(actions) = SHOW.take()
        {
            tab.actions.extend(actions);
        }
    }

    fn state(&self) -> Box<dyn FeatureState> {
        Box::new(TestState(self.0))
    }
}

struct TestState(DockTab);

impl FeatureState for TestState {
    fn selected(&mut self, _host: &mut dyn Host) {
        log(format!("selected {}", self.0.0));
    }

    fn demo_selected(&mut self, _change: &DemoChange, host: &mut dyn Host) {
        if self.0 == X
            && let Some(action) = ON_DEMO.take()
        {
            host.act(action);
        }
    }

    fn unsaved(&self) -> Option<String> {
        (self.0 == X && UNSAVED.get()).then(|| "unsaved".to_string())
    }

    fn view_state(&self, view: ViewId, live: &ShotState) -> Option<ShotState> {
        (self.0 == X && view == ViewId::REFERENCE).then(|| live.clone())
    }

    fn set_value(&mut self, view: ViewId, key: &'static str, value: f32) -> bool {
        log(format!("value {} {view:?} {key} {value}", self.0.0));
        self.0 == X
    }
}

static FEATURES: [&dyn Feature; 2] = [&TestFeature(X), &TestFeature(Y)];

/// The viewer the follow-ups run on (its features the test ones and the Frame graph, whose states need no
/// investigation's files): the model, the parts `update` reaches, what the features asked, and every
/// change sent through `update`, in order.
struct TestViewer {
    model: Model,
    parts: Parts,
    actions: Vec<Change>,
    sent: Vec<Change>,
}

impl TestViewer {
    fn new(model: Model, timeline: Option<Timeline>) -> TestViewer {
        let mut parts = Parts::new();
        parts.timeline = timeline;
        parts.features = crate::feature::Features::for_tests(&[
            FEATURES[0],
            FEATURES[1],
            &crate::feature::graph::GraphFeature,
        ]);
        TestViewer {
            model,
            parts,
            actions: Vec::new(),
            sent: Vec::new(),
        }
    }

    fn send(&mut self, source: Source, change: Change) -> Result<Outcome, Refusal> {
        follow_ups::send(self, Msg::new(source, change))
    }

    fn act(&mut self, action: Change) -> Result<Outcome, Refusal> {
        self.send(Source::Script, action)
    }
}

impl Viewer for TestViewer {
    fn update_model(&mut self, msg: Msg) -> Result<Outcome, Refusal> {
        self.sent.push(msg.change.clone());
        let outcome = crate::viewer::model::update(
            &mut self.model,
            &self.parts.cx(),
            &mut crate::viewer::model::NoScenes,
            msg,
        )?;
        self.parts.effects.extend(outcome.effects.iter().cloned());
        Ok(outcome)
    }

    fn features_mut(&mut self) -> &mut crate::feature::Features {
        &mut self.parts.features
    }

    fn take_feature_actions(&mut self) -> Vec<Change> {
        std::mem::take(&mut self.actions)
    }

    fn opened(&self) -> Option<DockTab> {
        None
    }

    fn features_ran(&mut self, _before: crate::camera::OrbitCamera) {}
}

impl Host for TestViewer {
    fn state(&self) -> &ShotState {
        self.model.shot()
    }

    fn state_mut(&mut self) -> &mut ShotState {
        self.model.shot_mut_for_features()
    }

    fn interactive(&self) -> bool {
        !self.model.timeline_playing()
    }

    fn ready(&self) -> bool {
        false
    }

    fn default_state(&mut self, demo: DemoId) -> ShotState {
        ShotState::for_demo(demo)
    }

    fn set_state(&mut self, state: ShotState) {
        let _ = self.send(Source::Feature(""), Change::SetShot(Box::new(state)));
    }

    fn show(&mut self, state: ShotState) {
        let _ = self.send(Source::Feature(""), Change::ShowShot(Box::new(state)));
    }

    fn set_value(&mut self, key: &'static str, value: f32) {
        let key = key.to_string();
        let _ = self.send(Source::Feature(""), Change::SetLiveValue { key, value });
    }

    fn renderer(&mut self) -> Option<&mut Renderer> {
        None
    }

    fn tab(&self) -> DockTab {
        self.model.tab()
    }

    fn timeline_chapter(&self) -> Option<u32> {
        None
    }

    fn captions(&self) -> (Option<String>, Option<String>) {
        (None, None)
    }

    fn act(&mut self, action: Change) {
        self.actions.push(action);
    }

    fn pointer(&mut self, _at: [f32; 2], _press: Option<bool>) {}
}

/// `f` with the test investigation current and the test features beside the lab's; what the test features
/// record and do starts empty, whatever a test before it on this thread left.
fn with_features(f: impl FnOnce()) {
    LOG.with_borrow_mut(Vec::clear);
    SHOW.set(None);
    ON_DEMO.set(None);
    UNSAVED.set(false);
    with_test(|| crate::feature::scoped(&FEATURES, f));
}

/// A timeline of 300 frames at 30 a second with no keys: its shot the first demonstration's.
pub(super) fn timeline() -> Timeline {
    Timeline {
        fps: 30,
        width: 320,
        height: 180,
        total_frames: 300,
        title: String::new(),
        engine_label: String::new(),
        locale: Default::default(),
        part: None,
        chapters: Vec::new(),
        beats: Vec::new(),
        keys: Vec::new(),
    }
}

/// A viewer whose timeline plays, at frame 10.
fn playing() -> TestViewer {
    let t = timeline();
    let mut v = TestViewer::new(model(Some(TimelineFacts::of(&t))), Some(t));
    let cursor = Change::SetTimelineCursor {
        frame: 10,
        mode: true,
        playing: true,
    };
    v.send(Source::Script, cursor).expect("the cursor is set");
    assert!(v.model.timeline_playing());
    v
}

#[test]
fn a_tab_is_told_once_the_change_of_demonstration_it_asked_for_settled() {
    // X's panel asks for a change of demonstration, which makes Y the tab: Y is told, twice, as on main.
    with_features(|| {
        let mut v = TestViewer::new(model(None), None);
        let demo = crate::investigation::current().demos()[0];
        SHOW.set(Some(vec![Change::SelectDemo(demo)]));
        ON_DEMO.set(Some(Change::SelectTab(Y)));
        let outcome = v.act(Change::SelectTab(X)).unwrap();
        assert!(matches!(
            outcome.after[..],
            [After::DemoSelected { .. }, After::SelectFeature]
        ));
        assert_eq!(v.model.tab(), Y);
        assert_eq!(logged(), ["selected test-y", "selected test-y"]);
    });
}

#[test]
fn a_shown_tabs_actions_apply_before_the_timeline_pauses() {
    // Pausing shows the tabs while the timeline still plays: the panel X's `show` asks for after selecting Y is
    // ignored, as on main, and Y is told it was selected.
    with_features(|| {
        let mut v = playing();
        SHOW.set(Some(vec![
            Change::SelectTab(Y),
            Change::SetPanel(PanelMode::Knowledge),
        ]));
        v.send(Source::Script, Change::PauseTimeline).unwrap();
        assert!(!v.model.playing());
        assert_eq!(v.model.tab(), Y);
        assert_eq!(v.model.shot().panel, timeline().state_at(10).panel);
        assert_ne!(v.model.shot().panel, PanelMode::Knowledge);
        assert_eq!(logged(), ["selected test-y"]);
    });
}

#[test]
fn a_task_layout_sets_its_panel_after_its_tab_is_told() {
    // The Debug layout selects the Frame graph tab, then asks for the DAG: the panel waits for the tab's
    // follow-up, then goes through `update` as a message of its own.
    with_features(|| {
        let mut v = TestViewer::new(model(None), None);
        let preset = Change::LayoutPreset(Some(crate::ui::windows::Preset::Debug));
        let outcome = v.act(preset.clone()).unwrap();
        let dag = Change::SetPanel(PanelMode::Dag);
        assert_eq!(
            outcome.after,
            [After::SelectFeature, After::Then(dag.clone())]
        );
        assert_eq!(v.sent, [preset, dag]);
        assert_eq!(v.model.tab(), crate::feature::graph::TAB);
        assert_eq!(v.model.shot().panel, PanelMode::Dag);
    });
}

#[test]
fn a_view_a_feature_adds_takes_the_slider() {
    with_features(|| {
        let mut v = TestViewer::new(model(None), None);
        let before = v.model.shot().clone();
        v.send(Source::Script, Change::SetFocus(ViewId::REFERENCE))
            .unwrap();
        v.act(Change::SetParam("exposure", 2.0)).unwrap();
        assert_eq!(logged(), ["value test-x ViewId(1) exposure 2"]);
        assert_eq!(v.model.shot(), &before);
    });
}

#[test]
fn unsaved_work_holds_home_until_the_user_answers() {
    with_features(|| {
        let mut v = TestViewer::new(model(None), None);
        UNSAVED.set(true);
        v.act(Change::Home).unwrap();
        assert_eq!(
            v.model.confirm().map(|c| c.message.as_str()),
            Some("unsaved")
        );
        assert!(!v.parts.effects.contains(&Effect::Exit(ViewerExit::Back)));
        v.act(Change::Confirm(true)).unwrap();
        assert_eq!(v.model.confirm(), None);
        assert!(v.parts.effects.contains(&Effect::Exit(ViewerExit::Back)));
    });
}

#[test]
fn the_timeline_plays_from_a_time_and_pauses_on_its_last_frame() {
    with_features(|| {
        let t = timeline();
        let mut v = TestViewer::new(model(Some(TimelineFacts::of(&t))), Some(t));
        v.send(Source::Script, Change::PlayTimeline { from: Some(2.0) })
            .unwrap();
        assert!(v.model.timeline_playing());
        assert_eq!(v.model.timeline_frame(), 60);
        // The clock past the end: the last frame, paused, its shot handed over, the Captions tab shown.
        let past = Change::Advance { to: 1000, dt: 0.0 };
        v.send(Source::Clock, past).unwrap();
        assert!(!v.model.playing() && v.model.timeline_mode());
        assert_eq!(v.model.timeline_frame(), 299);
        assert_eq!(v.model.shot(), &timeline().state_at(299));
        assert_eq!(v.model.tab(), DockTab("captions"));
    });
}
