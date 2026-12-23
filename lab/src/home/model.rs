//! The homepage's state. Pages read it and send edits to home_update.
use super::*;

pub(super) struct HomeModel {
    page: Page,
    /// The settings in use this session: the saved ones, then tried ones.
    applied: Config,
    settings: Settings,
    package: usize,
    python_available: Option<bool>,
    integration: usize,
    /// The field (of `investigations::fields()`), its engine, and the engine's feature, by index.
    field: usize,
    engine: usize,
    feature: usize,
    /// The part chosen when the feature is a series.
    part: usize,
    /// The chosen series is open: the Feature column lists its parts.
    open: bool,
    /// The timeline (edition) picked on the selection page, by index; until
    /// one is, the one in the language (`preferred_edition`).
    edition: Option<usize>,
    /// An error from the last viewer run, shown until the next choice.
    error: Option<String>,
    /// The photosensitivity warning is up: at start, and again when a saved
    /// setting changes the language, over the page until Continue.
    pse: bool,
    /// The chosen feature's knowledge graph is up, full screen (src/knowledge.rs).
    knowledge: bool,

    install: Option<(String, crate::install::Status)>,
}

impl HomeModel {
    pub(super) fn new(settings: Settings) -> Self {
        let saved = settings.saved.clone();
        Self {
            page: Page::Title,
            applied: saved,
            settings,
            package: 0,
            python_available: None,
            integration: 0,
            field: 0,
            engine: 0,
            feature: 0,
            part: 0,
            open: false,
            edition: None,
            error: None,
            pse: true,
            knowledge: false,
            install: None,
        }
    }

    pub(super) fn settings(&self) -> &Settings {
        &self.settings
    }

    pub(super) fn applied(&self) -> &Config {
        &self.applied
    }

    pub(super) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(super) fn install(&self) -> Option<&(String, crate::install::Status)> {
        self.install.as_ref()
    }

    pub(super) fn page(&self) -> Page {
        self.page
    }

    pub(super) fn integration(&self) -> usize {
        self.integration
    }

    pub(super) fn python_available(&self) -> Option<bool> {
        self.python_available
    }

    pub(super) fn package(&self) -> usize {
        self.package
    }

    pub(super) fn engine(&self) -> usize {
        self.engine
    }

    pub(super) fn feature(&self) -> usize {
        self.feature
    }

    pub(super) fn part(&self) -> usize {
        self.part
    }

    pub(super) fn open(&self) -> bool {
        self.open
    }

    pub(super) fn edition(&self) -> Option<usize> {
        self.edition
    }

    pub(super) fn pse(&self) -> bool {
        self.pse
    }

    pub(super) fn knowledge(&self) -> bool {
        self.knowledge
    }
    /// The chosen field.
    pub(super) fn field(&self) -> investigations::Field {
        let fields = investigations::fields();
        fields[self.field.min(fields.len() - 1)]
    }

    /// The chosen field's engines.
    pub(super) fn engines(&self) -> Vec<&'static investigation::Engine> {
        investigations::engines(self.field())
    }

    /// The chosen engine's Feature column, in the chosen field: its investigations, a series in place of its parts
    /// (where the first of them would be).
    pub(super) fn features(&self) -> Vec<Feature> {
        let field = self.field();
        let engines = self.engines();
        let engine = engines[self.engine.min(engines.len() - 1)].id;
        let mut features: Vec<Feature> = Vec::new();
        for i in investigations::all()
            .iter()
            .copied()
            .filter(|i| i.engine().id == engine && investigations::field_of(*i).is(field))
        {
            match i.package().and_then(crate::resources::part_of) {
                Some((series, _)) => {
                    if !features
                        .iter()
                        .any(|f| matches!(f, Feature::Series(s) if std::ptr::eq(*s, series)))
                    {
                        features.push(Feature::Series(series));
                    }
                }
                None => features.push(Feature::One(i)),
            }
        }
        features
    }

    pub(super) fn selected(&self) -> &'static dyn Investigation {
        let features = self.features();
        match features[self.feature.min(features.len() - 1)] {
            Feature::One(i) => i,
            Feature::Series(series) => {
                let parts = parts_of(series);
                parts[self.part.min(parts.len() - 1)]
            }
        }
    }

    /// Select `investigation` on the selection page (its field, engine, and feature; its series opened).
    fn select(&mut self, investigation: &'static dyn Investigation) {
        let field = investigations::field_of(investigation);
        self.field = investigations::fields()
            .iter()
            .position(|f| f.is(field))
            .unwrap_or(0);
        self.engine = self
            .engines()
            .iter()
            .position(|e| e.id == investigation.engine().id)
            .unwrap_or(0);
        let path = investigation.path();
        let features = self.features();
        let (feature, part) = features
            .iter()
            .enumerate()
            .find_map(|(n, f)| match f {
                Feature::One(i) => (i.path() == path).then_some((n, 0)),
                Feature::Series(s) => parts_of(s)
                    .iter()
                    .position(|p| p.path() == path)
                    .map(|k| (n, k)),
            })
            .unwrap_or((0, 0));
        (self.feature, self.part) = (feature, part);
        self.open = matches!(features.get(feature), Some(Feature::Series(_)));
        self.edition = None;
    }

    /// The selection page of field `n` (of `investigations::fields()`), its first engine and feature chosen, unless
    /// it is the field chosen already.
    fn open_field(&mut self, n: usize) {
        if n != self.field {
            self.field = n;
            (self.engine, self.feature, self.part, self.open) = (0, 0, 0, false);
            self.edition = None;
        }
        self.page = Page::Select;
    }

    /// Esc: tried settings are put back; the Config page discards its edits
    /// and, like the fields page, returns to the title; the selection page
    /// closes an open series, else returns to the fields. False on the title.
    fn back(&mut self, effects: &mut Vec<HomeEffect>) -> bool {
        // The full-screen knowledge graph closes first.
        if self.knowledge {
            self.knowledge = false;
            return true;
        }
        match self.page {
            Page::Title => false,
            Page::Config if self.settings.trial.is_some() => {
                self.restore_settings(effects);
                true
            }
            Page::Config => {
                self.discard_settings();
                true
            }
            Page::Fields | Page::Packages => {
                self.page = Page::Title;
                true
            }
            Page::Select if self.open => {
                self.open = false;
                true
            }
            Page::Select => {
                self.page = Page::Fields;
                true
            }
        }
    }

    /// Discard: forget the edits and leave the page.
    fn discard_settings(&mut self) {
        self.settings.pending = self.settings.saved.clone();
        self.settings.message = None;
        self.settings.flash = None;
        self.page = Page::Title;
    }

    /// The layout the viewer was left with (it wrote the file as each drag ended).
    fn keep_layout(&mut self, layout: crate::config::ViewerLayout) {
        self.applied.layout = layout;
        self.settings.saved.layout = layout;
        self.settings.pending.layout = layout;
    }

    fn keep_narration(&mut self, narration: Volume, effects: &mut Vec<HomeEffect>) {
        if narration == self.applied.narration {
            return;
        }
        self.applied.narration = narration;
        self.settings.saved.narration = narration;
        self.settings.pending.narration = narration;

        if self.settings.path.is_some() {
            effects.push(HomeEffect::WriteNarration);
        }
    }
}

/// Only the render settings are provisional. A mixed edit keeps the
/// interface and audio settings even when the trial times out.
impl HomeModel {
    fn apply_settings(&mut self, time: f32, effects: &mut Vec<HomeEffect>) {
        let pending = self.settings.pending.clone();
        self.settings.message = None;
        self.pse |= pending.language != self.applied.language;
        effects.push(HomeEffect::Interface(pending.theme != self.applied.theme));
        if pending.music != self.applied.music {
            effects.push(HomeEffect::Music(pending.music));
        }
        let kept = pending.with_render_of(&self.settings.saved);
        if kept != self.settings.saved {
            effects.push(HomeEffect::Save(Box::new(kept)));
        }
        if pending.differs_in(&self.applied, Category::Render) {
            self.settings.trial = Some(Trial {
                started: time,
                before: pending.with_render_of(&self.applied),
            });
        }
        self.applied = pending;
    }

    fn restore_settings(&mut self, effects: &mut Vec<HomeEffect>) {
        if let Some(trial) = self.settings.trial.take() {
            effects.push(HomeEffect::Restored);
            self.applied = self.applied.with_render_of(&trial.before);
            self.settings.pending = self.settings.saved.clone();
        }
    }
}

/// Both the window and offscreen drivers send every change through here.
pub(super) fn home_update(m: &mut HomeModel, msg: HomeMsg) -> Vec<HomeEffect> {
    use HomeMsg::*;
    let mut effects = Vec::new();
    match msg {
        GoTo(page) => {
            m.page = page;
            if page == Page::Packages && m.python_available.is_none() {
                effects.push(HomeEffect::CheckPython);
            }
        }
        PythonAvailable(available) => m.python_available = Some(available),
        Back => {
            if !m.back(&mut effects) {
                effects.push(HomeEffect::Navigate(Navigate::user(Choice::Quit)));
            }
        }
        PickField(i) => m.open_field(i),
        PickPackage(i) => (m.package, m.integration) = (i, 0),
        PickIntegration(i) => m.integration = i,
        CopyIntegration(text) => effects.push(HomeEffect::CopyIntegration(text)),
        PickEngine(i) => {
            m.engine = i;
            (m.feature, m.part, m.open, m.edition) = (0, 0, false, None);
        }
        PickFeature(i) => {
            if m.feature != i {
                m.part = 0;
            }
            m.feature = i;
            m.open = matches!(m.features().get(i), Some(Feature::Series(_)));
            m.edition = None;
        }
        Select(investigation) => m.select(investigation),
        CloseSeries => m.open = false,
        Edition(i) => m.edition = Some(i),
        Knowledge(show) => m.knowledge = show,
        Warning(show) => m.pse = show,
        Config(flash) => {
            m.page = Page::Config;
            m.settings.category = Category::Interface;
            m.settings.flash = flash;
            effects.push(HomeEffect::ListThemes);
        }
        Themes(themes, errors) => (m.settings.themes, m.settings.theme_errors) = (themes, errors),
        SetSetting(category, pending) => {
            m.settings.category = category;
            m.settings.pending = *pending;
        }
        Defaults => {
            m.settings.pending = crate::config::Config::default();
            m.settings.message = Some(tr("home-defaults_shown").into());
        }
        ApplySettings(time) => m.apply_settings(time, &mut effects),
        KeepTrial => {
            if m.settings.trial.take().is_some() {
                effects.push(HomeEffect::Save(Box::new(m.settings.pending.clone())));
            }
        }
        RevertTrial => m.restore_settings(&mut effects),
        Saved(config, message) => {
            m.settings.saved = *config;
            m.settings.message = Some(message);
        }
        Message(message) => m.settings.message = Some(message),
        Install(status) => m.install = status,
        ConfirmInstall => effects.push(HomeEffect::ConfirmInstall),
        Click => effects.push(HomeEffect::Click),
        Choose(choice) => {
            m.error = None;
            effects.push(HomeEffect::Navigate(Navigate::user(choice)));
        }
        Open(request) => effects.push(HomeEffect::Navigate(Navigate {
            source: request.source,
            choice: Choice::Explore {
                investigation: request.investigation,
            },
            demo: Some(request.demo),
        })),
        Returned(volume, layout) => {
            m.keep_narration(volume, &mut effects);
            m.keep_layout(*layout);
        }
        ViewerError(error) => m.error = Some(error),
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::values::tests::test_investigation;

    fn model() -> HomeModel {
        HomeModel::new(Settings {
            path: None,
            saved: Config::default(),
            pending: Config::default(),
            trial: None,
            message: None,
            flash: None,
            category: Category::Interface,
            themes: Vec::new(),
            theme_errors: Vec::new(),
        })
    }

    #[test]
    fn packages_show_a_pending_probe_and_keep_its_result() {
        let mut m = model();
        let open = || HomeMsg::GoTo(Page::Packages);
        assert!(matches!(
            home_update(&mut m, open()).as_slice(),
            [HomeEffect::CheckPython]
        ));
        assert_eq!(m.python_available(), None);
        home_update(&mut m, HomeMsg::Back);
        home_update(&mut m, HomeMsg::PythonAvailable(false));
        assert!(home_update(&mut m, open()).is_empty());
        assert_eq!(m.python_available(), Some(false));
    }

    #[test]
    fn back_from_each_page() {
        let mut m = model();
        for (from, to) in [
            (Page::Select, Page::Fields),
            (Page::Fields, Page::Title),
            (Page::Packages, Page::Title),
            (Page::Config, Page::Title),
        ] {
            home_update(&mut m, HomeMsg::GoTo(from));
            assert!(home_update(&mut m, HomeMsg::Back).is_empty());
            assert_eq!(m.page(), to);
        }
        assert!(matches!(
            home_update(&mut m, HomeMsg::Back).as_slice(),
            [HomeEffect::Navigate(Navigate {
                choice: Choice::Quit,
                ..
            })]
        ));
        home_update(&mut m, HomeMsg::GoTo(Page::Select));
        home_update(&mut m, HomeMsg::Knowledge(true));
        home_update(&mut m, HomeMsg::Back);
        assert!(!m.knowledge());
        assert_eq!(m.page(), Page::Select);
    }

    #[test]
    fn reverting_a_trial_keeps_the_audio_edit() {
        for revert in [HomeMsg::Back, HomeMsg::RevertTrial] {
            let mut m = model();
            home_update(&mut m, HomeMsg::GoTo(Page::Config));
            let volume = Volume::new(17);
            let pending = Config {
                fullscreen: true,
                music: volume,
                ..Config::default()
            };
            home_update(
                &mut m,
                HomeMsg::SetSetting(Category::Render, Box::new(pending)),
            );
            let effects = home_update(&mut m, HomeMsg::ApplySettings(12.));
            assert!(m.applied().fullscreen);
            assert_eq!(m.settings().trial.as_ref().unwrap().started, 12.);
            assert!(
                effects
                    .iter()
                    .any(|e| matches!(e,HomeEffect::Music(v) if *v==volume))
            );
            for effect in effects {
                if let HomeEffect::Save(config) = effect {
                    assert!(!config.fullscreen);
                    home_update(&mut m, HomeMsg::Saved(config, String::new()));
                }
            }
            let narration = Volume::new(31);
            home_update(&mut m, HomeMsg::Returned(narration, Box::default()));
            assert!(matches!(
                home_update(&mut m, revert).as_slice(),
                [HomeEffect::Restored]
            ));
            assert_eq!(m.page(), Page::Config);
            assert!(m.settings().trial.is_none());
            assert!(!m.applied().fullscreen);
            assert_eq!(m.applied().music, volume);
            assert_eq!(m.applied().narration, narration);
            assert_eq!(m.applied(), &m.settings().pending);
            assert_eq!(m.applied(), &m.settings().saved);
        }
    }

    #[test]
    fn explore_navigates_to_the_investigation() {
        let investigation = test_investigation();
        let effects = home_update(
            &mut model(),
            HomeMsg::Choose(Choice::Explore { investigation }),
        );
        let [HomeEffect::Navigate(to)] = effects.as_slice() else {
            panic!("expected navigation")
        };
        assert_eq!(to.source, Source::User);
        assert_eq!(to.demo, None);
        assert!(
            matches!(to.choice,Choice::Explore {investigation:i} if i.path()==investigation.path())
        );
    }

    #[test]
    fn an_agent_can_open_a_demo_without_discarding_config() {
        let mut m = model();
        home_update(&mut m, HomeMsg::GoTo(Page::Config));
        let pending = Config {
            fullscreen: true,
            ..Config::default()
        };
        home_update(
            &mut m,
            HomeMsg::SetSetting(Category::Render, Box::new(pending)),
        );
        let source = Source::Agent(Some("guide".into()));
        let investigation = test_investigation();
        let demo = investigation.demos()[0];
        let effects = home_update(
            &mut m,
            HomeMsg::Open(AgentOpen {
                source: source.clone(),
                investigation,
                demo,
            }),
        );
        let [HomeEffect::Navigate(to)] = effects.as_slice() else {
            panic!("expected navigation")
        };
        assert_eq!(to.source, source);
        assert_eq!(to.demo, Some(demo));
        assert!(
            matches!(to.choice,Choice::Explore {investigation:i} if i.path()==investigation.path())
        );
        assert_eq!(m.page(), Page::Config);
        assert!(m.settings().pending.fullscreen);
        assert!(!m.applied().fullscreen);
    }
}
