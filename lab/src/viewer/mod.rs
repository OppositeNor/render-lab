//! Interactive viewer. It renders through the same Renderer and RGBA target
//! as the recorder, then blits the target to the window.
//!
//! Controls: left-drag orbit (on a clickable inset: pick, and keep picking
//! under the cursor while dragging), Shift-drag or middle-drag pan, wheel zoom, click pick;
//! the right button held flies (WASD along the view, Q and E down and up the world's Y, Shift faster, the wheel
//! its speed),
//! 1–9, 0, −, = the investigation's demonstrations in order, Space
//! play/pause, Right or . step (on a timeline, Left and Right skip 10 s
//! back and forward), R reset, T switch between the timeline and
//! the free demonstrations (with a timeline), F the camera to the Scene window's selection, F11 a screenshot, Esc or the
//! header's Home button back to the homepage. The dock's sliders
//! (`controls.rs`) edit the demonstration's parameters.
//!
//! The homepage opens the viewer on the demonstrations, or on a timeline,
//! paused at its start or at a chosen chapter. Either way the camera first
//! moves into the shot, one of three intros at random (`animation::Intro`);
//! touching the camera stops it there. Playing runs it in real time (times the speed the dock and the bar set,
//! 0.25x to 4x, the narration's pitch kept) with the narration (FFplay) and
//! captions; the footer's bar seeks. Pausing hands the current shot to the
//! user: the camera, the dock's sliders, and picking work on a copy of the
//! timeline's state, and playing again returns to the timeline where it
//! paused. The narration's volume is set in the dock and at the bar's end,
//! playing or not; a playing narration restarts where it is to take it.
//!
//! `viewer-autotest --report REPORT` sends the investigation's scripted
//! changes through the viewer's update and writes a JSON report.
//!
//! The viewer runs on an event loop it is given (`run_on`), so the homepage
//! can open it and get the window back when it closes.

use crate::animation::Intro;
use crate::camera::Projector;
use crate::gpu::{self, Gpu};
use crate::investigation;
use crate::loading::{self, Loading};
use crate::record::beat_fade;
use crate::renderer::{FrameRequest, Renderer};
use crate::shot::{DemoId, SceneType, ShotState, Timeline};
use crate::ui::{Chrome, DockTab, ViewerChrome};
use crate::view::ViewId;
use crate::volume::Volume;
use anyhow::Result;
use glam::Vec2;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, StartCause, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand;
use winit::window::{Window, WindowId};

mod control;
mod effect;
mod feature_context;
#[cfg(test)]
pub(crate) use effect::NoScenes;
pub(crate) use effect::Scenes;
pub use feature_context::ViewContext;
mod model;
mod msg;
mod runtime;
pub(crate) use control::rpc::Controller;
pub(crate) use control::script;
pub use control::script::Event;
pub use runtime::Runtime;
pub(crate) use runtime::Viewer;
pub use view::query;
mod snapshot;
mod view;
use control::clock::ClockController;
use control::input::InputController;
use control::watcher::ShaderWatcher;
use effect::Effect;
use view::frame::*;

pub use model::Model;
pub(crate) use model::{Edit, refuse_while_playing};
pub use msg::{CameraTarget, Change, GestureId};
pub(crate) use msg::{Moved, Msg, Refusal, Source};
pub use snapshot::*;
use view::window::{Presented, WindowView};

/// How far Left and Right skip on a timeline, and how long the viewport says so.
const SKIP_SECONDS: i64 = 10;
const SKIP_NOTICE: std::time::Duration = std::time::Duration::from_millis(900);

/// The next demonstration instance: one per viewer or demonstration opened, so an animation ends when its own is
/// replaced or opened again.
static NEXT_DEMO_INSTANCE: AtomicU64 = AtomicU64::new(1);

pub struct ViewerOptions {
    pub timeline: Option<PathBuf>,
    /// The narration track played with the timeline.
    pub audio: Option<PathBuf>,
    pub manifest_dir: PathBuf,
    /// Size of the viewer's text and panels relative to the video's.
    pub ui_scale: f32,
    pub autotest: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub locale: Option<crate::i18n::Locale>,
    /// Open the timeline at this frame (a chapter chosen on the homepage).
    pub start_frame: u64,
    /// Open borderless fullscreen (the Config page's setting).
    pub fullscreen: bool,
    /// The narration's volume (the Config page's setting); the dock changes it.
    pub narration: Volume,
    /// Opened on this tab by a homepage button: the Experiment button's (the changed values kept from one
    /// demonstration to the next, src/experiment.rs), or a feature's (src/feature/), set up once the scene is.
    pub tab: Option<DockTab>,
    /// Opened on this demonstration (an agent's `open`, src/remote/live.rs); None: the investigation's first.
    pub demo: Option<crate::shot::DemoId>,
    /// The layout's dragged sizes (the settings'), and the settings file a
    /// drag writes them to (None: kept for this run only).
    pub layout: crate::config::ViewerLayout,
    pub settings: Option<PathBuf>,
}

use crate::popup::{self, Popup, Popups};
use crate::window::fullscreen_mode;

/// How the viewer was left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewerExit {
    /// Esc: back to the homepage.
    Back,
    /// The window was closed (or the autotest finished).
    Closed,
}

/// A scripted test of the viewer, driven once per redraw (`viewer-autotest`).
pub trait ViewerTest {
    /// Changes to apply after this redraw, in order. Return an empty list to wait.
    fn tick(&mut self, model: &Model) -> Vec<Change>;
    /// Receive window events between redraws.
    fn on_event(&mut self, _event: &Event) {}
    /// End the test after the current tick's changes have run.
    fn done(&self) -> bool;
    /// Write the JSON report; true if every check passed.
    fn finish(&self) -> Result<bool>;
    fn report(&self) -> &std::path::Path;
}

pub struct Surface {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    blit: wgpu::RenderPipeline,
    blit_group: wgpu::BindGroup,
}

/// The window while its scene loads (src/loading.rs): the surface, and
/// the device the loading page draws with.
struct Pending {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    gpu: Gpu,
    loading: Loading,
    screen: loading::Screen,
}

/// Open the viewer in its own event loop (`render-lab view`).
pub fn run(options: ViewerOptions) -> Result<()> {
    // The viewer is made before the event loop, so an autotest the investigation lacks fails without a window.
    let app = Viewer::new(options)?;
    let mut event_loop = EventLoop::new()?;
    Runtime::default()
        .run_window(&mut event_loop, app)
        .map(|_| ())
}
