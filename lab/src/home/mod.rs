//! The homepage: the window `render-lab` opens without a command, styled like
//! a game's title screen. Behind it, the current investigation's scene renders
//! full-screen under frosted glass (src/frost.rs).
//!
//! - While the scene behind it loads, the window shows the loading page
//!   (src/loading.rs); the title page follows.
//! - The title page: "Render Lab", Play, Config, Packages, and Quit, the language (a
//!   globe) in the top-right corner, which opens the Config page at the
//!   Language option, and the copyright, license, and version in the
//!   bottom-left corner. A photosensitivity warning covers it at start, and
//!   again after a saved setting changes the language, until Continue.
//! - The Config page edits the settings file (src/config.rs), a tab per
//!   category: the interface (the language of the homepage, and of the
//!   narrated edition it offers first, and the theme, src/theme.rs), the
//!   render settings (full screen), and the audio (the volumes of the music
//!   and the narration). Save and Apply applies and writes the interface's
//!   and the audio's at once; a change to the render settings is tried for
//!   ten seconds behind a popup: Apply keeps it and writes the file;
//!   Restore, or letting the time run out, puts the previous one back.
//!   Nothing is written before Save and Apply, except the narration's volume
//!   as the viewer's dock leaves it.
//! - Play opens the fields page: a folder per field of study the packages
//!   declare (src/packages/fields.rs), each with its icon and name. A folder
//!   opens the selection page of its field: its engines, the chosen engine's
//!   features (a series is a folder of its parts), and the chosen feature's
//!   narrated timeline (from the start or from a chapter) and
//!   demonstrations. Esc or Back closes an open series, then returns to the
//!   fields, then to the title.
//! - Packages lists every package (src/home/packages_page.rs): what it holds, and
//!   whether it is active, waits (and for what), or was refused; a missing
//!   narration package can be downloaded there.
//!
//! F11 saves a screenshot of the window, here and in the viewer
//! (build/screenshots). Opening a timeline or the demonstrations runs the viewer on the same event
//! loop; Esc in the viewer comes back to the selection page, and closing a
//! window quits. The page is drawn by `Home::draw`, which the window and the
//! offscreen `--snapshot` and `--autotest` modes share, so the page can be
//! checked without opening a window.

use crate::audio::AudioPlayer;
use crate::config::{Category, Config};
use crate::egui_pass::{PagePainter, PageTarget};
use crate::frost::Frost;
use crate::gpu::{self, FRAME_FORMAT, Gpu};
use crate::i18n::{self, Locale, args, tr, tr_with};
use crate::investigation::{self, Investigation, TimelineInfo};
use crate::investigations;
use crate::loading::{self, Loading, Progress};
use crate::palette;
use crate::popup::{self, Popup, Popups};
use crate::readback::{copy_to_readback, read_rgba, readback_buffer};
use crate::renderer::Renderer;
use crate::resources;
use crate::text::{self as ui, canvas_for};
use crate::theme;
use crate::viewer::{self, ViewerExit, ViewerOptions};
use crate::volume::{self, Volume};
use crate::window::fullscreen_mode;
use anyhow::{Context, Result};
use egui::{
    Align2, Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2, pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::window::{Window, WindowId};

mod app;
mod autotest;
mod config_page;
mod fields_page;
mod model;
mod narration;
mod runtime;
use model::{HomeModel, home_update};
use viewer::Source;
mod packages_page;
mod pages;
mod painter;
mod select_page;
mod snapshot;
mod widgets;
pub use app::*;
pub use autotest::*;
use painter::*;
pub use snapshot::*;
use widgets::*;

/// The bottom-left line of the title page.
fn credits() -> String {
    format!(
        "© 2026 OppositeNor, Render Lab Contributors · {} · v{}",
        tr("home-mit_license"),
        env!("CARGO_PKG_VERSION")
    )
}

pub struct HomeOptions {
    pub manifest_dir: PathBuf,
    pub width: u32,
    pub height: u32,
    /// Size of the text and panels relative to the video's (as in the viewer).
    pub ui_scale: f32,
    /// The settings file (`Config::default_path`); None keeps settings for the session only.
    pub config_path: Option<PathBuf>,
    /// `--remote`: remote control on or off this run, over the settings' `remote`.
    pub remote: Option<bool>,
    /// `--window`: in a window, or headless (src/home/app.rs).
    pub window: crate::window::WindowMode,
}

/// How long tried render settings stay before they are put back unless kept.
const TRIAL_SECONDS: f32 = 10.0;

/// How long the Language option stays outlined after the title's globe opened the page.
const FLASH_SECONDS: f32 = 2.5;

/// Render settings being tried: what to put back, and since when (page seconds).
#[derive(Clone, Debug)]
struct Trial {
    started: f32,
    /// The session's settings before the tried ones were applied.
    before: Config,
}

/// The Config page's state.
struct Settings {
    path: Option<PathBuf>,
    /// What the file holds (the defaults when there is none).
    saved: Config,
    /// What the page shows and edits.
    pending: Config,
    trial: Option<Trial>,
    /// The last outcome (kept, restored, or an error), shown on the page.
    message: Option<String>,
    /// When the title's globe opened the page (page seconds): the Language
    /// option is outlined for a moment.
    flash: Option<f32>,
    /// The tab shown.
    category: Category,
    /// The themes offered (read when the page opens), and why a file was left out.
    themes: Vec<theme::Entry>,
    theme_errors: Vec<String>,
}

/// Which page the homepage shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Title,
    Fields,
    Select,
    Config,
    Packages,
}

impl Page {
    pub fn parse(name: &str) -> Result<Page> {
        match name {
            "title" => Ok(Page::Title),
            "fields" => Ok(Page::Fields),
            "select" => Ok(Page::Select),
            "config" => Ok(Page::Config),
            "packages" => Ok(Page::Packages),
            _ => anyhow::bail!(
                "unknown homepage page `{name}` (title, fields, select, config, or packages)"
            ),
        }
    }
}

/// What the homepage opens.
#[derive(Clone, Copy)]
pub enum Choice {
    /// Play a narrated timeline, from `start_frame`.
    Watch {
        investigation: &'static dyn Investigation,
        timeline: &'static TimelineInfo,
        start_frame: u64,
    },
    /// The free demonstrations.
    Explore {
        investigation: &'static dyn Investigation,
    },
    /// The demonstrations on a feature's tab (src/feature/), as its homepage button opens them.
    Feature {
        investigation: &'static dyn Investigation,
        feature: &'static dyn crate::feature::Feature,
    },
    /// Start the lab again, for a package installed since it started (narration.rs).
    Restart,
    Quit,
}

impl Choice {
    /// For reports: `watch engine/feature timeline @ 1234`, `explore engine/feature`, `quit`.
    pub fn describe(&self) -> String {
        match self {
            Choice::Watch {
                investigation,
                timeline,
                start_frame,
            } => format!(
                "watch {} {} @ {start_frame}",
                investigation.path(),
                timeline.id
            ),
            Choice::Explore { investigation } => format!("explore {}", investigation.path()),
            Choice::Feature {
                investigation,
                feature,
            } => format!("{} {}", feature.id(), investigation.path()),
            Choice::Restart => "restart".into(),
            Choice::Quit => "quit".into(),
        }
    }
}

/// What the homepage shows of a timeline, read from its JSON.
struct TimelineSummary {
    title: String,
    fps: u32,
    total_frames: u64,
    chapters: Vec<Chapter>,
    narrated: bool,
    locale: Locale,
}

impl TimelineSummary {
    fn load(manifest_dir: &Path, info: &TimelineInfo) -> Result<TimelineSummary> {
        let path = manifest_dir.join(&info.path);
        let text =
            std::fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
        let json: serde_json::Value =
            serde_json::from_str(&text).with_context(|| format!("parse {}", path.display()))?;
        let chapters = json["chapters"]
            .as_array()
            .map(|cs| {
                cs.iter()
                    .map(|c| {
                        (
                            c["number"].as_u64().unwrap_or(0) as u32,
                            c["title"].as_str().unwrap_or("").to_string(),
                            c["startFrame"].as_u64().unwrap_or(0),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(TimelineSummary {
            title: json["title"].as_str().unwrap_or(&info.title).to_string(),
            fps: json["fps"].as_u64().unwrap_or(30).max(1) as u32,
            total_frames: json["totalFrames"].as_u64().unwrap_or(0),
            chapters,
            narrated: manifest_dir.join(&info.narration).is_file(),
            locale: serde_json::from_value(json["locale"].clone()).unwrap_or_default(),
        })
    }

    fn clock(&self, frame: u64) -> String {
        let s = frame / self.fps as u64;
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A chapter as a timeline lists it: its number, its title (on the
/// selection page, its clock and title), and its first frame.
type Chapter = (u32, String, u64);

/// A timeline as the selection page lists it.
struct TimelineRow {
    info: &'static TimelineInfo,
    /// Title, length, chapters (number, "clock  title", first frame), and
    /// whether the narration is built; or why the timeline cannot be read.
    summary: Result<(String, String, Vec<Chapter>, bool), String>,
    /// Its language, once it has been read.
    locale: Option<Locale>,
}

/// The edition a feature offers first: the first in `language`, else the
/// first in English, else the first.
fn preferred_edition(rows: &[TimelineRow], language: Locale) -> usize {
    let first = |locale: Locale| rows.iter().position(|r| r.locale == Some(locale));
    first(language).or_else(|| first(Locale::EN)).unwrap_or(0)
}

/// An entry of the selection page's Feature column: an investigation, or a
/// series standing for its parts (src/packages.rs, `Series`).
#[derive(Clone, Copy)]
enum Feature {
    One(&'static dyn Investigation),
    Series(&'static crate::packages::Series),
}

/// A series' parts that are installed, in order.
fn parts_of(series: &crate::packages::Series) -> Vec<&'static dyn Investigation> {
    series
        .parts
        .iter()
        .filter_map(|p| {
            investigations::all()
                .iter()
                .copied()
                .find(|i| i.package() == Some(p.as_str()))
        })
        .collect()
}

/// The homepage runtime. Timeline files and download workers outlive a single draw.
pub struct Home {
    manifest_dir: PathBuf,
    model: HomeModel,
    view: HomeView,
    timelines: Vec<Option<Vec<Result<TimelineSummary, String>>>>,
    worker: Option<crate::install::Install>,
    python_probe: Option<runtime::Task>,
    clipboard_transfer: Option<runtime::Task>,
}

struct HomeView {
    /// The icons drawn so far (the title's globe, the fields'), by resource key, once loaded (None if one could not
    /// be).
    icons: Vec<(&'static str, Option<egui::TextureHandle>)>,
    /// Canvas rectangle of every control, by name (for the autotest).
    widgets: Vec<(String, Rect)>,
    /// The smallest text size drawn (points at the 1080p reference).
    min_text: f32,
    /// Whether a control was clicked since the window last played a click.
    clicked: bool,
    clipboard: Option<String>,
    /// Messages over the page (src/popup.rs), such as where a screenshot went.
    popups: Popups,
    music: Option<Volume>,
}

impl Home {
    pub fn new(manifest_dir: PathBuf, config_path: Option<PathBuf>) -> Home {
        // A file that cannot be read leaves the defaults, remote control off (it may have been turned off there),
        // and the Config page says why.
        let (saved, message) = match config_path.as_deref().map(Config::load).transpose() {
            Ok(config) => (config.unwrap_or_default(), None),
            Err(e) => (
                Config {
                    remote: false,
                    ..Config::default()
                },
                Some(format!("{e:#}")),
            ),
        };
        let (themes, theme_errors) = theme::list();
        let settings = Settings {
            path: config_path,
            saved: saved.clone(),
            pending: saved.clone(),
            trial: None,
            message,
            flash: None,
            category: Category::Interface,
            themes,
            theme_errors,
        };
        i18n::set(saved.language);
        crate::pseudocode::set_style(saved.listing_style);
        let message = theme::apply(&saved.theme).err().map(|e| format!("{e:#}"));
        let mut home = Home {
            manifest_dir,
            model: HomeModel::new(settings),
            timelines: investigations::all().iter().map(|_| None).collect(),
            worker: None,
            python_probe: None,
            clipboard_transfer: None,
            view: HomeView {
                icons: Vec::new(),
                widgets: Vec::new(),
                min_text: f32::INFINITY,
                clicked: false,
                clipboard: None,
                music: None,
                popups: Popups::default(),
            },
        };
        if let Some(error) = message {
            home.send(HomeMsg::Message(error));
        }
        // Start on the investigation chosen on the command line.
        let current = investigation::current().path();
        if let Some(chosen) = investigations::find(&current) {
            home.send(HomeMsg::Select(chosen));
        }
        home
    }

    fn timeline_rows(&mut self, chosen: &'static dyn Investigation) -> Vec<TimelineRow> {
        let index = investigations::all()
            .iter()
            .position(|i| i.path() == chosen.path())
            .unwrap_or(0);
        let dir = self.manifest_dir.clone();
        let loaded = self.timelines[index].get_or_insert_with(|| {
            chosen
                .timelines()
                .iter()
                .map(|info| TimelineSummary::load(&dir, info).map_err(|e| format!("{e:#}")))
                .collect()
        });
        chosen
            .timelines()
            .iter()
            .zip(loaded.iter())
            .map(|(info, s)| TimelineRow {
                info,
                locale: s.as_ref().ok().map(|s| s.locale),
                summary: s
                    .as_ref()
                    .map(|s| {
                        (
                            s.title.clone(),
                            s.clock(s.total_frames),
                            s.chapters
                                .iter()
                                .map(|(n, title, f)| (*n, format!("{}  {title}", s.clock(*f)), *f))
                                .collect(),
                            s.narrated,
                        )
                    })
                    .map_err(|e| e.clone()),
            })
            .collect()
    }

    /// The texture of the icon resource `key` (a PNG), loaded on first use; None if it cannot be read, which is
    /// logged once.
    fn icon(&mut self, ctx: &egui::Context, key: &'static str) -> Option<egui::TextureId> {
        if let Some((_, texture)) = self.view.icons.iter().find(|(k, _)| *k == key) {
            return texture.as_ref().map(egui::TextureHandle::id);
        }
        let image = resources::find(key)
            .ok_or_else(|| anyhow::anyhow!("no resource `{key}`"))
            .map(|r| r.path())
            .and_then(|path| {
                std::fs::File::open(&path)
                    .with_context(|| format!("open {}", path.display()))
                    .and_then(|f| crate::record::decode_png(std::io::BufReader::new(f)))
            });
        let texture = match image {
            Ok(image) => Some(ctx.load_texture(key, image, egui::TextureOptions::LINEAR)),
            Err(e) => {
                eprintln!("the icon `{key}` did not load: {e:#}");
                None
            }
        };
        let id = texture.as_ref().map(egui::TextureHandle::id);
        self.view.icons.push((key, texture));
        id
    }
}

/// The desktop RPC controller sends this to Home when a viewer must open.
pub(crate) struct AgentOpen {
    pub source: Source,
    pub investigation: &'static dyn Investigation,
    pub demo: crate::shot::DemoId,
}

struct Navigate {
    source: Source,
    choice: Choice,
    demo: Option<crate::shot::DemoId>,
}

enum HomeMsg {
    GoTo(Page),
    Back,
    PickField(usize),
    PickPackage(usize),
    PythonAvailable(bool),
    PickIntegration(usize),
    CopyIntegration(String),
    PickEngine(usize),
    PickFeature(usize),
    Select(&'static dyn Investigation),
    CloseSeries,
    Edition(usize),
    Knowledge(bool),
    Warning(bool),
    Config(Option<f32>),
    Themes(Vec<theme::Entry>, Vec<String>),
    SetSetting(Category, Box<Config>),
    Defaults,
    ApplySettings(f32),
    KeepTrial,
    RevertTrial,
    Saved(Box<Config>, String),
    Message(String),
    Install(Option<(String, crate::install::Status)>),
    ConfirmInstall,
    Click,
    Choose(Choice),
    Open(AgentOpen),
    Returned(Volume, Box<crate::config::ViewerLayout>),
    ViewerError(String),
}

enum HomeEffect {
    CheckPython,
    CopyIntegration(String),
    ListThemes,
    Interface(bool),
    Save(Box<Config>),
    WriteNarration,
    Restored,
    ConfirmInstall,
    Click,
    Music(Volume),
    Navigate(Navigate),
}

impl HomeView {
    fn take_click(&mut self) -> bool {
        std::mem::take(&mut self.clicked)
    }
    fn widgets(&self) -> &[(String, Rect)] {
        &self.widgets
    }
}
