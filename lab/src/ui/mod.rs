//! Frame composition with egui: header, the struct panel, 3D labels,
//! insets, captions or the viewer's source panel, source cards, diagrams
//! (src/diagram.rs), and the footer. Every text call goes through `Ink`, which records
//! the smallest size used so the recorder can prove nothing is below 24 px
//! at 1080p.

use crate::formula;
use crate::frame::{FrameContent, Statics};
use crate::i18n::{args, tr, tr_with};
use crate::investigation;
use crate::layout::{FieldKind, RustField};
use crate::palette::{self, field_colors};
use crate::rich_text;
use crate::shot::{DemoId, PanelMode, SceneType, ShotState, Timeline};
use crate::sources;
use egui::{
    Align2, Color32, CornerRadius, FontFamily, Painter, Pos2, Rect, Stroke, StrokeKind, Vec2, pos2,
    vec2,
};

use crate::text::mono_bold;
pub use crate::text::{
    CODE_PANEL_WIDTH, Ink, MIN_TEXT_PT, REFERENCE, bold, install_fonts, restyle,
};

pub use crate::config::ViewerLayout;

mod code;
mod dag_panel;
mod graph_panel;
mod help_card;
mod knowledge_panel;
pub mod layout;
mod panel;
mod resource_panel;
mod scene_window;
mod timeline_bar;
mod viewport;
mod window_frame;
pub mod windows;
pub use code::*;
pub(crate) use dag_panel::*;
pub use graph_panel::*;
pub use knowledge_panel::*;
pub use panel::*;
pub(crate) use resource_panel::*;
use scene_window::*;
pub use timeline_bar::*;
use viewport::*;
use window_frame::*;
mod parts;
use parts::*;

/// A recording's layout (`Layout::for_video`): the margin of its panel card and 2D page, and the bands its
/// tag (above) and its subtitles and watermark (below) keep over the viewport, in points.
pub const VIDEO_MARGIN: f32 = 24.0;
pub const VIDEO_TOP: f32 = 76.0;
pub const VIDEO_BOTTOM: f32 = 132.0;

/// The least a dragged panel, dock, and viewport keep, in points.
pub const MIN_PANEL: f32 = 320.0;
pub const MIN_DOCK: f32 = 150.0;
pub const MIN_VIEWPORT: Vec2 = vec2(480.0, 300.0);

/// What a window's title bar, edge, chevron, or the Windows menu does to it (`ViewerAction::Window`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WindowChange {
    /// Moved by this many points (a docked one floats from where it is).
    Move(Vec2),
    /// Its title bar let go: docked to this edge, or (`Dock::Float`) left floating.
    Drop(windows::Dock),
    /// Its edge or corner dragged to here (canvas points): a docked one's inner edge, a floating one's corner.
    Resize(Pos2),
    Collapse(bool),
    Open(bool),
    /// Back to its default place.
    Default,
}

/// Screen layout in logical points: a 1920 x 1080 canvas scaled uniformly to
/// the target, widened (or heightened) to fill other aspect ratios.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub scale: f32,
    pub canvas: Vec2,
    pub viewport: Rect,
    pub panel: Rect,
    pub content: Rect,
    pub captions: Rect,
    pub footer: Rect,
    /// The panel is drawn; when not, the viewport has its room (`for_panel`).
    pub panel_shown: bool,
    /// The interactive viewer's windows (src/ui/windows.rs), by `WindowId::index`; none in a recording.
    pub windows: [Option<windows::WindowFrame>; 3],
    /// The room the windows dock in, between the header and the footer.
    pub area: Rect,
    /// The places and the windows the viewer laid out (`with_windows`), for `for_panel`.
    pub windowed: Option<(ViewerLayout, windows::Shown)>,
    /// A recording's layout (`for_video`): the viewport to the frame's edges, the tag, the subtitles, and the
    /// watermark over it.
    pub video: bool,
    /// The scene's own size in pixels, when it does not follow the viewport's (`with_frame`).
    pub render: Option<[u32; 2]>,
}

impl Layout {
    pub fn new(width: u32, height: u32) -> Layout {
        Layout::with_ui_scale(width, height, 1.0)
    }

    /// The layout with everything drawn `ui_scale` times its size: the canvas
    /// grows by 1 / `ui_scale`, so text, panels, and labels shrink together.
    /// The recorder uses 1; the viewer may use less, for smaller text.
    pub fn with_ui_scale(width: u32, height: u32, ui_scale: f32) -> Layout {
        let (scale, canvas) = crate::text::canvas_for(width, height, ui_scale);
        let margin = 40.0;
        let content_top = 112.0;
        let content_bottom = canvas.y - 240.0;
        let panel_width = 590.0;
        let panel = Rect::from_min_max(
            pos2(canvas.x - margin - panel_width, content_top),
            pos2(canvas.x - margin, content_bottom),
        );
        let viewport = Rect::from_min_max(
            pos2(margin, content_top),
            pos2(panel.min.x - 24.0, content_bottom),
        );
        let content = Rect::from_min_max(viewport.min, panel.max);
        let captions = Rect::from_min_max(
            pos2(margin, canvas.y - 228.0),
            pos2(canvas.x - margin, canvas.y - 66.0),
        );
        let footer = Rect::from_min_max(
            pos2(margin, canvas.y - 58.0),
            pos2(canvas.x - margin, canvas.y - 8.0),
        );
        Layout {
            scale,
            canvas,
            viewport,
            panel,
            content,
            captions,
            footer,
            panel_shown: true,
            windows: [None; 3],
            area: content,
            windowed: None,
            video: false,
            render: None,
        }
    }

    /// A recording's layout: the viewport reaches the frame's edges (beside the panel, a card at the right
    /// edge, when the panel shows), and what the video says lies over it: a small tag at the top (the
    /// chapter and the beat), the caption as a one-line subtitle near the bottom, the engine's credit as a
    /// watermark in the lower left, and the progress as a thin line along the bottom edge.
    pub fn for_video(mut self) -> Layout {
        let c = self.canvas;
        self.video = true;
        self.panel = Rect::from_min_max(
            pos2(c.x - VIDEO_MARGIN - 590.0, VIDEO_MARGIN),
            pos2(c.x - VIDEO_MARGIN, c.y - VIDEO_MARGIN),
        );
        self.viewport = Rect::from_min_max(Pos2::ZERO, pos2(self.panel.min.x - VIDEO_MARGIN, c.y));
        // A 2D page: the frame between the tag and the subtitles.
        self.content = Rect::from_min_max(
            pos2(VIDEO_MARGIN, VIDEO_TOP),
            pos2(c.x - VIDEO_MARGIN, c.y - VIDEO_BOTTOM),
        );
        self.footer = Rect::from_min_max(pos2(0.0, c.y - 4.0), c.to_pos2());
        self.video_captions()
    }

    /// The subtitles' band: under the viewport's picture (the frame's, on a 2D page).
    fn video_captions(mut self) -> Layout {
        let c = self.canvas;
        let (left, right) = if self.panel_shown {
            (self.viewport.min.x, self.viewport.max.x)
        } else {
            (0.0, c.x)
        };
        self.captions = Rect::from_min_max(pos2(left, c.y - VIDEO_BOTTOM), pos2(right, c.y - 52.0));
        self
    }

    /// Where the viewport's own cards go (insets, the callout, the formula card): in a recording, clear of the
    /// tag above and the subtitles and the watermark below.
    pub fn safe(&self) -> Rect {
        if self.video {
            Rect::from_min_max(
                self.viewport.min + vec2(0.0, VIDEO_TOP - 16.0),
                self.viewport.max - vec2(0.0, VIDEO_BOTTOM - 8.0),
            )
        } else {
            self.viewport
        }
    }

    /// The interactive viewer's layout: its windows (src/ui/windows.rs) where the user left them, the
    /// viewport in what the docked ones leave, the panel the Panel window's body and the captions band the
    /// Controls window's. Without the Controls window (a playing timeline) the captions keep their band
    /// below, as in a recording.
    pub fn with_windows(self, user: &ViewerLayout, shown: windows::Shown) -> Layout {
        let bottom = if shown.controls {
            self.footer.min.y - 8.0
        } else {
            self.content.max.y
        };
        let area = Rect::from_min_max(self.content.min, pos2(self.content.max.x, bottom));
        self.place_windows(area, user, shown)
    }

    /// The windows placed in `area` (`with_windows`).
    fn place_windows(mut self, area: Rect, user: &ViewerLayout, shown: windows::Shown) -> Layout {
        use windows::WindowId;
        let (frames, viewport) = windows::arrange(area, &user.windows, shown);
        self.area = area;
        self.windows = frames;
        self.windowed = Some((*user, shown));
        self.viewport = viewport;
        let panel = frames[WindowId::Panel.index()];
        self.panel_shown = panel.is_some_and(|f| !f.collapsed);
        self.panel = panel.map_or(Rect::from_min_size(viewport.right_top(), Vec2::ZERO), |f| {
            f.body
        });
        // A 2D page takes the viewport and a panel docked beside it.
        self.content = match panel {
            Some(f) if f.dock == windows::Dock::Right && !f.collapsed => viewport.union(f.frame),
            _ => viewport,
        };
        if let Some(controls) = frames[WindowId::Controls.index()] {
            self.captions = controls.body;
        }
        self
    }

    /// The places of the viewer's windows, as the user left them (none in a recording).
    pub fn user_windows(&self) -> Option<&ViewerLayout> {
        self.windowed.as_ref().map(|(user, _)| user)
    }

    /// The viewer's window `id` as this layout draws it.
    pub fn window(&self, id: windows::WindowId) -> Option<windows::WindowFrame> {
        self.windows[id.index()]
    }

    /// A wider panel for pseudo-code listings; the viewport gives up the width.
    pub fn with_code_panel(self) -> Layout {
        self.with_panel_width(CODE_PANEL_WIDTH)
    }

    /// The panel `width` points wide (kept between `MIN_PANEL` and what leaves
    /// the viewport `MIN_VIEWPORT` wide); the viewport takes the rest.
    pub fn with_panel_width(mut self, width: f32) -> Layout {
        let most = (self.panel.max.x - self.content.min.x - 24.0 - MIN_VIEWPORT.x).max(MIN_PANEL);
        self.panel.min.x = self.panel.max.x - width.clamp(MIN_PANEL, most);
        self.viewport.max.x = self.panel.min.x - 24.0;
        if self.video {
            return self.video_captions();
        }
        self
    }

    /// The same layout with the 3D viewport widened over the panel's area
    /// when the struct panel is hidden, or has nothing to show.
    pub fn for_panel(mut self, panel_visible: bool) -> Layout {
        if let (false, Some((user, shown))) = (panel_visible, self.windowed) {
            return self.place_windows(
                self.area,
                &user,
                windows::Shown {
                    panel: false,
                    ..shown
                },
            );
        }
        if !panel_visible {
            self.viewport = if self.video {
                Rect::from_min_size(Pos2::ZERO, self.canvas)
            } else {
                self.content
            };
            self.panel_shown = false;
            if self.video {
                return self.video_captions();
            }
        }
        self
    }

    /// The 3D viewport in target pixels: x, y, width, height.
    pub fn viewport_px(&self) -> [u32; 4] {
        let x0 = (self.viewport.min.x * self.scale).round() as u32;
        let y0 = (self.viewport.min.y * self.scale).round() as u32;
        let x1 = (self.viewport.max.x * self.scale).round() as u32;
        let y1 = (self.viewport.max.y * self.scale).round() as u32;
        [x0, y0, (x1 - x0).max(1), (y1 - y0).max(1)]
    }

    /// The viewport cut into `n` views side by side, 24 points apart, each
    /// the same whole number of target pixels wide (so they share one set of
    /// viewport targets).
    pub fn split(&self, n: usize) -> Vec<Rect> {
        let v = self.viewport_px();
        let n = n.max(1) as u32;
        let gap = (24.0 * self.scale).round() as u32;
        let width = (v[2].saturating_sub(gap * (n - 1)) / n).max(1);
        let point = |px: u32| px as f32 / self.scale;
        (0..n)
            .map(|k| {
                let x = v[0] + k * (width + gap);
                Rect::from_min_max(
                    pos2(point(x), point(v[1])),
                    pos2(point(x + width), point(v[1] + v[3])),
                )
            })
            .collect()
    }

    pub fn viewport_size_px(&self) -> [u32; 2] {
        let v = self.viewport_px();
        [v[2], v[3]]
    }

    /// The scene rendered at `size` pixels whatever the viewport's size (src/shot/mod.rs `FrameSize`): the
    /// viewport becomes the largest rectangle of its shape centred in it, in whole target pixels, and the
    /// picture is scaled into it. Apply it last: the other layouts place the viewport anew.
    pub fn with_frame(mut self, size: [u32; 2]) -> Layout {
        let v = self.viewport_px();
        let fit = (v[2] as f32 / size[0] as f32).min(v[3] as f32 / size[1] as f32);
        let w = ((size[0] as f32 * fit).round() as u32).clamp(1, v[2]);
        let h = ((size[1] as f32 * fit).round() as u32).clamp(1, v[3]);
        let (x, y) = (v[0] + (v[2] - w) / 2, v[1] + (v[3] - h) / 2);
        let point = |px: u32| px as f32 / self.scale;
        self.viewport =
            Rect::from_min_max(pos2(point(x), point(y)), pos2(point(x + w), point(y + h)));
        self.render = Some(size);
        self
    }

    /// The scene's size in pixels: its own (`with_frame`), else the viewport's.
    pub fn render_size_px(&self) -> [u32; 2] {
        self.render.unwrap_or_else(|| self.viewport_size_px())
    }

    /// Target pixels per scene pixel: 1 unless the scene has a size of its own (`with_frame`).
    pub fn render_scale(&self) -> f32 {
        self.render
            .map_or(1.0, |r| self.viewport_size_px()[0] as f32 / r[0] as f32)
    }

    /// Canvas point of a scene pixel.
    pub fn viewport_pixel_to_canvas(&self, px: glam::Vec2) -> Pos2 {
        let v = self.viewport_px();
        let s = self.render_scale();
        pos2(
            (v[0] as f32 + px.x * s) / self.scale,
            (v[1] as f32 + px.y * s) / self.scale,
        )
    }

    /// The scene pixel at target pixel `at` (the inverse of `viewport_pixel_to_canvas`, before the canvas's scale).
    pub fn target_to_viewport_pixel(&self, at: glam::Vec2) -> glam::Vec2 {
        let v = self.viewport_px();
        (at - glam::Vec2::new(v[0] as f32, v[1] as f32)) / self.render_scale()
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct PlacedLabel {
    pub text: String,
    pub anchor: [f32; 2],
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct UiReport {
    pub min_text_pt: f32,
    pub labels: Vec<PlacedLabel>,
    pub label_overlaps: usize,
    pub labels_outside: usize,
    /// (field, displayed value lines) for the highlighted fields.
    pub panel_values: Vec<(String, Vec<String>)>,
    pub panel_struct: Option<String>,
    /// The pseudo-code listing drawn, and how many of its lines did not fit.
    pub panel_code: Option<String>,
    pub code_overflow: usize,
    /// The readout's formula: the scale it was drawn at (1 is full size), and
    /// how many readout rows and notes did not fit below it.
    pub formula_scale: Option<f32>,
    pub readout_overflow: usize,
    /// The insets drawn: where each is, where its picture is, and its name
    /// for clicks (`PictureInset::click`), in canvas points.
    #[serde(skip)]
    pub insets: Vec<InsetArea>,
}

#[derive(Clone, Debug)]
pub struct InsetArea {
    pub frame: Rect,
    pub picture: Rect,
    pub click: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ViewerAction {
    SelectDemo(DemoId),
    /// Play or pause; in a demonstration, play or stop its animation.
    TogglePlay,
    Step,
    /// Everything back to the demonstration's start, camera included.
    Reset,
    ToggleTimeline,
    SetParam(&'static str, f32),
    SetCamera(crate::camera::OrbitCamera),
    SetHighlight(Vec<String>),
    SetPanel(PanelMode),
    /// The dock's values back to the demonstration's defaults.
    ResetParameters,
    SelectTab(DockTab),
    /// Move the timeline to this share of its length.
    Seek(f32),
    /// Close the viewer and return to the homepage.
    Home,
    /// The narration's volume; `true` when the change is finished (src/volume.rs).
    SetNarration(crate::volume::Volume, bool),
    /// The timeline's and the narration's speed (one of `SPEEDS`).
    SetSpeed(f32),
    /// A window moved, docked, resized, collapsed, opened or closed (src/ui/windows.rs).
    Window(windows::WindowId, WindowChange),
    /// A window's drag ended: the layout is written to the settings.
    SaveLayout,
    /// The whole layout back to its defaults (and written).
    ResetLayout,
    /// Look through the free camera, or the main camera again (src/camera.rs `FreeCamera`).
    ToggleFreeCamera,
    /// Select an entity in the Scene window (src/entity.rs `Entity::id`), or nothing.
    Select(Option<String>),
    /// What the selected entity's gizmo does (src/gizmo.rs).
    SetGizmo(crate::gizmo::Mode),
    /// The question the viewer asked before an action that discards what a feature holds unsaved (`Confirm`)
    /// answered: true does the action, false drops it.
    Confirm(bool),
    /// Open or close the help card: what the viewer's context accepts (src/bindings.rs).
    ToggleHelp,
    /// A task's layout (src/ui/windows.rs `Preset`), or the user's own again (none).
    LayoutPreset(Option<windows::Preset>),
}

/// An action held until the user confirms it: it would discard what a feature holds unsaved
/// (`FeatureState::unsaved`), and the message asking whether to.
#[derive(Clone, Debug, PartialEq)]
pub struct Confirm {
    pub action: ViewerAction,
    pub message: String,
}

/// `confirm`'s question in place of the button that asked it: the message, Discard, and Cancel, read left to
/// right in a row laid out either way.
pub fn confirm_row(ui: &mut egui::Ui, confirm: &Confirm, actions: &mut Vec<ViewerAction>) {
    let mut items = [None, Some(true), Some(false)];
    if ui.layout().main_dir() == egui::Direction::RightToLeft {
        items.reverse();
    }
    for item in items {
        match item {
            None => {
                ui.label(egui::RichText::new(&confirm.message).color(crate::palette::accent()));
            }
            Some(yes) => {
                let label = if yes {
                    tr("ui-discard")
                } else {
                    tr("ui-cancel")
                };
                if ui.button(label).clicked() {
                    actions.push(ViewerAction::Confirm(yes));
                }
            }
        }
    }
}

/// The selected entity's gizmo, as the UI draws it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GizmoView {
    pub mode: crate::gizmo::Mode,
    /// The handle under the pointer, and the one being dragged.
    pub hover: Option<crate::gizmo::Handle>,
    pub active: Option<crate::gizmo::Handle>,
}

/// What the viewer's dock shows: a tab, by its feature's id (src/feature/).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockTab(pub &'static str);

impl Default for DockTab {
    /// The Parameters tab, which the viewer opens on.
    fn default() -> DockTab {
        crate::feature::parameters::TAB
    }
}

/// The knowledge graph's context (src/knowledge.rs): the chapters the
/// Prerequisites tab and the knowledge panel are about (none, or none the graph
/// declares: the whole investigation), and a topic to focus once (a snapshot's).
#[derive(Clone, Debug, Default)]
pub struct KnowledgeContext {
    pub chapters: Vec<u32>,
    pub focus: Option<String>,
}

/// One beat of the timeline, as the bar's hover preview names it.
#[derive(Clone, Debug)]
pub struct BarSection {
    /// Where the beat starts, as a share of the timeline.
    pub start: f32,
    pub chapter: u32,
    pub chapter_title: String,
    pub headline: String,
}

/// A paused timeline's diagram page in the viewer: its beat (the view is
/// set up afresh for another), and a first view (src/diagram.rs `Paused`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiagramPage {
    pub key: u64,
    pub preset: Option<(f32, Vec2)>,
}

pub struct ViewerChrome {
    pub playing: bool,
    pub timeline: Option<(u64, u64)>,
    pub timeline_mode: bool,
    /// Where each chapter starts, as a share of the timeline.
    pub chapters: Vec<f32>,
    /// Every beat, in order, for the bar's hover preview; and the timeline's rate.
    pub sections: Vec<BarSection>,
    pub fps: u32,
    /// Output: the preview shown under the pointer this frame, if any.
    pub hover: Option<String>,
    /// The caption on screen while the timeline plays.
    pub caption: Option<String>,
    /// The seconds the timeline just skipped (Left and Right), and the notice's opacity.
    pub skip: Option<(i64, f32)>,
    pub status: String,
    pub tab: DockTab,
    pub actions: Vec<ViewerAction>,
    /// True while the pointer is over an egui widget (input belongs to egui).
    pub ui_has_pointer: bool,
    /// Canvas rectangle of each dock slider, by parameter (for the autotest).
    pub widgets: Vec<(String, Rect)>,
    /// Messages over the viewer, above everything else (src/popup.rs).
    pub popups: crate::popup::Popups,
    /// The narration's volume, which the dock and the timeline bar set.
    pub narration: crate::volume::Volume,
    /// The timeline's speed, which the dock and the timeline bar set.
    pub speed: f32,
    /// Paused on a diagram beat: the diagram panel's zoom and pan.
    pub diagram: Option<DiagramPage>,
    /// The viewer's features (src/feature/), lent for the frame: the current tab's draws its dock and its
    /// panel, each its story panels and what it shows full screen.
    pub features: crate::feature::Features,
    /// The last live reload of the shaders: what it says, and whether it failed (src/resources.rs `reload_changed`).
    pub shader_reload: Option<(String, bool)>,
    /// The focused view's place, when several views are on screen (src/view.rs): drawn with a lit border.
    pub focus_rect: Option<Rect>,
    /// The entity selected in the Scene window (src/entity.rs `Entity::id`), and its gizmo.
    pub selected: Option<String>,
    pub gizmo: GizmoView,
    /// An action waiting for the user's answer (Home, the values reset), drawn where its button is.
    pub confirm: Option<Confirm>,
    /// The help card is open (src/ui/help_card.rs).
    pub help: bool,
    /// The task layout shown, if any (else the user's own).
    pub preset: Option<windows::Preset>,
}

impl ViewerChrome {
    /// The tab is a feature's that draws its own panel (`FeatureLayout::panel`): its layout.
    pub fn feature_panel(&self) -> Option<crate::feature::FeatureLayout> {
        self.features
            .feature(self.tab.0)
            .map(|f| f.layout())
            .filter(|l| l.panel)
    }
}

pub enum Chrome<'a> {
    Recording { timeline: &'a Timeline, frame: u64 },
    Viewer(&'a mut ViewerChrome),
}

pub struct UiInput<'a> {
    pub layout: Layout,
    pub state: &'a ShotState,
    /// The focused view's state when it is not the main view (src/view.rs): the dock's.
    pub focus: Option<&'a ShotState>,
    pub content: Option<&'a FrameContent>,
    pub statics: &'a Statics,
    /// The GPU textures an inset's picture can show (packages/render_lab/src/inset.rs).
    pub textures: &'a crate::utility::inset::Textures,
    pub scene_type: SceneType,
    /// The diagram a 2D scene shows (src/diagram.rs).
    pub diagram: Option<crate::diagram::BeatDiagram<'a>>,
    /// The math scene the canvas shows (src/math/): a 2D beat's, or the demonstration's in place of its scene.
    pub math: Option<&'a crate::math::Scene>,
    /// The frame graph scene's lit boxes' pictures (src/renderer/ captures them).
    pub diagram_pictures: &'a [crate::diagram::Picture],
    pub beat_sources: &'a [String],
    /// A 2D scene of the legal notices, not the sources card.
    pub notices: bool,
    /// A 2D scene of the works the story cites, not the sources card.
    pub references: bool,
    pub chapter_number: u32,
    pub fade: f32,
    pub stamp: Option<u64>,
    /// The views beside the main one (`Investigation::panes`), left to right:
    /// each drawn with its own border, title, and labels.
    pub panes: &'a [PaneView<'a>],
    /// The views stacked over the main one (src/view.rs), their labels drawn over it.
    pub overs: &'a [PaneView<'a>],
    /// The main view's title, when the scene area is split.
    pub title: Option<&'a str>,
    /// While the free camera is on (src/free_view.rs): where the main
    /// camera's own view is drawn, a corner of the viewport (`content` is
    /// then the free view's).
    pub main_view: Option<egui::Rect>,
    /// An experiment's comparison drawn with the live view (src/experiment.rs).
    pub compare: Option<CompareOverlay>,
    /// What the performance panel shows (`PanelMode::Performance`).
    pub performance: Option<&'a PerformanceView>,
    /// What the graph panel shows (`PanelMode::Graph`).
    pub graph: Option<&'a GraphView>,
}

/// A view beside the main one, as the UI draws it.
#[derive(Clone, Copy)]
pub struct PaneView<'a> {
    pub rect: Rect,
    pub content: &'a FrameContent,
    pub title: Option<&'a str>,
}

/// The frame's UI. `recording`: the features a recording's story panels are drawn by (src/feature/; the
/// viewer's are its chrome's).
pub fn draw(
    ctx: &egui::Context,
    input: &UiInput,
    mut chrome: Chrome,
    recording: &mut crate::feature::Features,
) -> UiReport {
    let painter = ctx.layer_painter(egui::LayerId::background());
    let ink = Ink::new(&painter);
    let l = &input.layout;
    let mut report = UiReport::default();

    draw_header(&ink, input, &mut chrome, ctx);
    let scene_beat = input.scene_type == SceneType::ThreeD;
    // A feature's tab may put its own panel in the panel's place (the Experiments tab its tools, the Quiz tab its
    // question); one that yields gives way to the panels that show the frame, when asked for.
    let frame_panel = input.state.panel.analysis();
    let feature_panel = scene_beat
        && matches!(&chrome, Chrome::Viewer(v) if v.feature_panel().is_some_and(|l| !(l.yields && frame_panel)) && !(v.timeline_mode && v.playing));
    match input.scene_type {
        SceneType::ThreeD if input.math.is_some() => {
            // A demonstration's math scene covers its 3D scene; the panel beside it stays.
            draw_math_view(&ink, l, l.viewport, input);
            if let Some(content) = input.content.filter(|_| !feature_panel) {
                draw_story_panel(
                    ctx,
                    &ink,
                    input,
                    content,
                    &mut chrome,
                    recording,
                    &mut report,
                );
            }
        }
        SceneType::ThreeD => {
            // A recording's picture reaches the frame's edges: no border.
            draw_view_frames(&ink, input, &chrome, &mut report);
            if let Some(content) = input.content {
                // A view stacked over the main one (src/view.rs) covers it: the main view's tags (its insets, its
                // callout, its labels) belong to it, so they are not drawn over the other view's picture.
                let covered = !input.overs.is_empty();
                // Insets and the callout first; labels then avoid them, and a recording's tag and subtitles.
                let obstacles = draw_main_tags(ctx, &ink, input, content, covered, &mut report);
                if !covered {
                    draw_labels(&ink, input, content, &obstacles, &mut report);
                }
                // The selected entity's gizmo (src/gizmo.rs), over the labels, under the windows.
                if let Chrome::Viewer(v) = &chrome {
                    draw_gizmo(&ink, input, content, v);
                }
                if !feature_panel {
                    draw_story_panel(
                        ctx,
                        &ink,
                        input,
                        content,
                        &mut chrome,
                        recording,
                        &mut report,
                    );
                }
            } else if let Some(key) = &input.state.callout {
                draw_callout(&ink, l, key, &[]);
            }
        }
        // A 2D scene: the beat's diagram, its sources card, the notices, or the references.
        SceneType::TwoD if input.math.is_some() => draw_math_view(&ink, l, l.content, input),
        SceneType::TwoD if input.diagram.is_none() && input.notices => {
            draw_notices_card(&ink, input)
        }
        SceneType::TwoD if input.diagram.is_none() && input.references => {
            draw_references_card(&ink, input)
        }
        SceneType::TwoD if input.diagram.is_none() => draw_source_card(&ink, input),
        SceneType::TwoD => {
            draw_diagram_beat(ctx, &ink, input, &mut chrome);
        }
    }
    if input.fade > 0.0 {
        let a = (input.fade.clamp(0.0, 1.0) * 255.0) as u8;
        let bg = palette::background();
        let faded = if l.video {
            Rect::from_min_size(Pos2::ZERO, l.canvas)
        } else {
            l.content.expand(4.0)
        };
        painter.rect_filled(
            faded,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), a),
        );
    }
    match &mut chrome {
        Chrome::Recording { timeline, frame } => {
            draw_video_tag(&ink, l, timeline, *frame);
            draw_captions(&ink, l, timeline, *frame);
            draw_video_foot(&ink, l, timeline, *frame);
        }
        Chrome::Viewer(viewer) => {
            draw_viewer_chrome(ctx, &ink, input, viewer, &mut report, feature_panel);
        }
    }
    if let Some(index) = input.stamp {
        draw_stamp(&painter, l, index);
    }
    report.min_text_pt = ink.min_size.get();
    report
}

#[cfg(test)]
mod tests;
