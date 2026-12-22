use super::{Parts, model, with_test};
use crate::feature::{DemoChange, Feature, FeatureModel, FeatureUpdate, FeatureView, ShowTab};
use crate::shot::{PanelMode, ShotState, Timeline};
use crate::ui::DockTab;
use crate::view::ViewId;
use crate::viewer::ViewerExit;
use crate::viewer::effect::Effect;
use crate::viewer::model::{Model, TimelineFacts};
use crate::viewer::msg::{Change, Outcome, Refusal, Source};
use std::cell::{Cell, RefCell};

const X: DockTab = DockTab("test-x");
const Y: DockTab = DockTab("test-y");

thread_local! {
    /// What the test features' states were told, in order.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The actions X's `show` returns, once.
    static SHOW: RefCell<Option<Vec<Change>>> = const { RefCell::new(None) };
    /// The action X's state asks of the viewer (`FeatureUpdate::act`) when the demonstration changes, once.
    static ON_DEMO: RefCell<Option<Change>> = const { RefCell::new(None) };
    /// X's state holds unsaved work.
    static ON_SELECT: RefCell<Option<Change>> = const { RefCell::new(None) };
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

    fn view(&self) -> Box<dyn FeatureView> {
        Box::new(())
    }
    fn model(&self) -> Box<dyn FeatureModel> {
        Box::new(TestState(self.0))
    }
}

struct TestState(DockTab);

impl FeatureModel for TestState {
    fn clone_box(&self) -> Box<dyn FeatureModel> {
        Box::new(Self(self.0))
    }
    fn selected(&mut self, host: &mut FeatureUpdate<'_>) {
        log(format!("selected {}", self.0.0));
        if let Some(action) = ON_SELECT.take() {
            host.act(action);
        }
    }

    fn demo_selected(&mut self, _change: &DemoChange, host: &mut FeatureUpdate<'_>) {
        if self.0 == X
            && let Some(action) = ON_DEMO.take()
        {
            host.act(action);
        }
    }

    fn unsaved(&self, _shot: Option<&ShotState>) -> Option<String> {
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
}

impl TestViewer {
    fn new(mut model: Model, timeline: Option<Timeline>) -> TestViewer {
        let mut parts = Parts::new();
        parts.timeline = timeline;
        parts.features = crate::feature::Features::for_tests(&[
            FEATURES[0],
            FEATURES[1],
            &crate::feature::graph::GraphFeature,
        ]);
        model.features = crate::feature::Models::new(&parts.features);
        TestViewer { model, parts }
    }

    fn send(&mut self, source: Source, change: Change) -> Result<Outcome, Refusal> {
        self.parts.outcome(&mut self.model, source, change)
    }

    fn act(&mut self, action: Change) -> Result<Outcome, Refusal> {
        self.send(Source::Script, action)
    }
}

/// `f` with the test investigation current and the test features beside the lab's; what the test features
/// record and do starts empty, whatever a test before it on this thread left.
fn with_features(f: impl FnOnce()) {
    LOG.with_borrow_mut(Vec::clear);
    SHOW.set(None);
    ON_DEMO.set(None);
    ON_SELECT.set(None);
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
        v.act(Change::SelectTab(X)).unwrap();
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
        v.act(preset).unwrap();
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

#[test]
fn selection_during_pause_still_obeys_the_playback_guard() {
    with_features(|| {
        let mut v = playing();
        SHOW.set(Some(vec![Change::SelectTab(Y)]));
        ON_SELECT.set(Some(Change::SetPanel(PanelMode::Knowledge)));
        v.act(Change::PauseTimeline).unwrap();
        assert!(!v.model.playing());
        assert_eq!(v.model.tab(), Y);
        assert_eq!(logged(), ["selected test-y"]);
        assert!(ON_SELECT.take().is_none());
        assert_ne!(v.model.shot().panel, PanelMode::Knowledge);
    });
}

#[test]
fn a_demo_finishes_opening_before_play() {
    with_features(|| {
        let mut v = TestViewer::new(model(None), None);
        SHOW.set(Some(vec![
            Change::SelectDemo(v.model.shot().demo),
            Change::TogglePlay,
        ]));
        v.act(Change::SelectTab(X)).unwrap();
        assert!(v.model.playing());
    });
}

#[test]
fn successive_selections_reach_each_tab_in_order() {
    with_features(|| {
        let mut v = TestViewer::new(model(None), None);
        SHOW.set(Some(vec![Change::SelectTab(Y), Change::SelectTab(X)]));
        v.act(Change::SelectTab(X)).unwrap();
        assert_eq!(
            logged(),
            ["selected test-y", "selected test-x", "selected test-x"]
        );
    });
}

#[test]
fn a_playing_timeline_shot_is_not_an_unsaved_experiment_edit() {
    with_test(|| {
        let t = timeline();
        let mut m = model(Some(TimelineFacts::of(&t)));
        let mut parts = Parts::new();
        parts.timeline = Some(t);
        parts.features = crate::feature::Features::for_tests(&[
            &crate::feature::experiments::ExperimentsFeature,
        ]);
        m.features = crate::feature::Models::new(&parts.features);
        parts
            .send(&mut m, Change::SelectTab(crate::feature::experiments::TAB))
            .unwrap();
        parts
            .send(
                &mut m,
                Change::SetTimelineCursor {
                    frame: 10,
                    mode: true,
                    playing: true,
                },
            )
            .unwrap();
        let mut shot = m.shot().clone();
        shot.set("exposure", 2.0);
        parts
            .send(&mut m, Change::ReplaceShot(Box::new(shot)))
            .unwrap();
        assert!(m.timeline_playing());
        assert!(m.features.unsaved(Some(m.shot())).is_some());
        parts.send(&mut m, Change::Home).unwrap();
        assert!(m.confirm().is_none());
        assert!(parts.effects.contains(&Effect::Exit(ViewerExit::Back)));
    });
}

#[test]
fn an_experiment_edit_holds_home_before_the_next_frame() {
    with_test(|| {
        let mut m = model(None);
        let mut parts = Parts::new();
        parts.features = crate::feature::Features::for_tests(&[
            &crate::feature::experiments::ExperimentsFeature,
        ]);
        m.features = crate::feature::Models::new(&parts.features);
        parts
            .send(&mut m, Change::SelectTab(crate::feature::experiments::TAB))
            .unwrap();
        parts
            .send(&mut m, Change::SetParam("exposure", 2.0))
            .unwrap();
        parts.send(&mut m, Change::Home).unwrap();
        assert!(m.confirm().is_some());
        assert!(!parts.effects.contains(&Effect::Exit(ViewerExit::Back)));
    });
}
