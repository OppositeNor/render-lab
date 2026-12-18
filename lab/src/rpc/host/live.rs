//! The live host: the desktop lab's window, which the user started and is watching. Each poll
//! (`crate::remote::live`) lends it the viewer's `App`, or nothing on the homepage. What the window does on its
//! own clock is answered later: `step` waits for the frames it draws, a `read` of the frame or a view for the next
//! frame drawn with a readback, and `open` for the navigation and the scene's loading. An `open` that a later one
//! replaced, or whose demonstration the window left for another, is refused rather than left waiting. A read of an
//! inspected resource draws its two renders inside the poll, never presented.

use super::{Host, HostKind, OpenRequest, ReadRequest, Target, open_json, read_json};
use crate::investigation::Investigation;
use crate::rpc::backend::session_error;
use crate::rpc::hub::{Pending, Reply};
use crate::rpc::protocol::{RpcError, code};
use crate::shot::DemoId;
use crate::viewer::App;
use crate::viewer::session::{self, Image, OpenInfo, SessionError};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Where the homepage's loop is to go next: a demonstration of an investigation, opened by an agent.
#[derive(Clone, Copy)]
pub struct Navigate {
    pub investigation: &'static dyn Investigation,
    pub demo: DemoId,
}

/// How many frames a loaded viewer may show another demonstration than an `open` asked for before the `open` is
/// refused: the user went elsewhere.
const MOVED_ON_AFTER: u64 = 30;

/// A demonstration an `open` waits for: the viewer's frame count when it was asked (None: in a viewer still to
/// come), whether the viewer it was asked in has closed since, whether a later `open` replaced it, and why the
/// viewer it waited for could not be opened.
struct Wanted {
    investigation: &'static dyn Investigation,
    demo: DemoId,
    asked: Option<u64>,
    left: bool,
    replaced: bool,
    failed: Option<String>,
}

/// When a `read`, `step`, or `wait` was asked: the viewer's frame count, the demonstration instance on screen
/// (`App::demo_instance`), and whether that viewer has closed since. Its answer comes from frames of that instance
/// only: another viewer or demonstration makes it `moved-on`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asked {
    frame: u64,
    instance: u64,
    left: bool,
}

impl Asked {
    fn now(app: &App) -> Asked {
        Asked {
            frame: app.presented(),
            instance: app.demo_instance(),
            left: false,
        }
    }

    /// Whether the window has moved on from what was asked: its viewer closed, or `app` shows another instance.
    fn gone(&self, app: Option<&App>) -> bool {
        self.left || app.is_some_and(|app| app.demo_instance() != self.instance)
    }
}

/// Frames a `step` or `wait` waits for: when it was asked, how many, and the answer.
struct Step {
    asked: Asked,
    frames: u64,
    result: Value,
}

/// A frame read back after a redraw, and the viewer's frame count after it.
struct Drawn {
    rgba: Vec<u8>,
    size: [u32; 2],
    frame: u64,
}

/// What the live host keeps between polls: the calls waiting for the window, and the readback buffer.
#[derive(Default)]
pub struct LiveState {
    next: u64,
    reads: BTreeMap<u64, (ReadRequest, Asked)>,
    opens: BTreeMap<u64, Wanted>,
    steps: BTreeMap<u64, Step>,
    /// Where the homepage is to go, and the `open` that asked.
    navigate: Option<(u64, Navigate)>,
    buffer: Option<(wgpu::Buffer, [u32; 2])>,
    drawn: Option<Drawn>,
}

impl LiveState {
    fn token(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    /// Where the homepage is to go, once (an agent's `open`).
    pub fn take_navigation(&mut self) -> Option<Navigate> {
        self.navigate.take().map(|(_, navigate)| navigate)
    }

    /// The buffer the next redraw of `app` reads its frame back into, when a read waits for one.
    pub fn readback(&mut self, app: &App) -> Option<&wgpu::Buffer> {
        if self.reads.is_empty() {
            return None;
        }
        let renderer = app.renderer.as_ref()?;
        let size = [renderer.width, renderer.height];
        // A buffer of the frame's size, made again when the window is resized.
        if self.buffer.as_ref().is_none_or(|(_, made)| *made != size) {
            let buffer = crate::readback::readback_buffer(&renderer.gpu.device, size[0], size[1]);
            self.buffer = Some((buffer, size));
        }
        self.buffer.as_ref().map(|(buffer, _)| buffer)
    }

    /// After a redraw of `app` that read the frame back: its pixels, for the reads waiting.
    pub fn drawn(&mut self, app: &App) {
        let (Some((buffer, size)), Some(renderer)) = (self.buffer.as_ref(), app.renderer.as_ref())
        else {
            return;
        };
        let rgba =
            crate::readback::read_rgba(&renderer.gpu.device, &renderer.gpu.queue, buffer, *size);
        self.drawn = Some(Drawn {
            rgba,
            size: *size,
            frame: app.presented(),
        });
    }

    /// The viewer closed: the reads and frame waits asked in it are answered `moved-on` (the next viewer's frames
    /// show another subject). When it `failed` to open, the `open`s waiting for it are refused with why.
    pub fn left_viewer(&mut self, failed: Option<&str>) {
        for (_, asked) in self.reads.values_mut() {
            asked.left = true;
        }
        for step in self.steps.values_mut() {
            step.asked.left = true;
        }
        for wanted in self.opens.values_mut() {
            wanted.asked = None;
            wanted.left = true;
            wanted.failed = failed.map(str::to_owned);
        }
        self.drawn = None;
        self.buffer = None;
    }
}

/// The window as one poll lends it: the viewer's `App`, or none on the homepage.
pub struct Live<'a> {
    pub app: Option<&'a mut App>,
    pub state: &'a mut LiveState,
}

/// Whether `a` and `b` are the same investigation.
fn same(a: &'static dyn Investigation, b: &'static dyn Investigation) -> bool {
    crate::investigations::package_of(a) == crate::investigations::package_of(b)
        && a.path() == b.path()
}

/// The demonstration `key` of `investigation` (its first when None).
fn demo_of(
    investigation: &'static dyn Investigation,
    key: Option<&str>,
) -> Result<DemoId, SessionError> {
    let demos = investigation.demos();
    match key {
        Some(key) => demos
            .iter()
            .find(|d| d.key() == key)
            .copied()
            .ok_or_else(|| SessionError::UnknownDemo {
                demo: key.to_string(),
                known: demos.iter().map(|d| d.key()).collect(),
            }),
        None => demos.first().copied().ok_or_else(|| {
            SessionError::Load(format!("{} has no demonstrations", investigation.title()))
        }),
    }
}

/// What `open` answers once `wanted` is on screen in `app`: the headless answer, with the window's size, and the
/// parameters a window does not take.
fn opened(app: &App, wanted: &Wanted) -> Value {
    let investigation = wanted.investigation;
    let size = app.target_size();
    let mut answer = open_json(&OpenInfo {
        package: crate::investigations::package_of(investigation),
        path: investigation.path(),
        title: investigation.title(),
        engine: investigation.engine().name,
        demo: wanted.demo.key(),
        demo_title: investigation.demo_title(wanted.demo),
        scene: investigation.demo_scene(wanted.demo).key(),
        width: size[0],
        height: size[1],
        ui_scale: app.ui_scale(),
        frame: app.presented(),
        instance: app.demo_instance(),
    });
    answer["window"] = json!(size);
    answer["ignored"] = json!(["width", "height", "uiScale"]);
    answer
}

/// Why an `open` stopped waiting: `why`.
fn moved_on(why: &str) -> RpcError {
    RpcError::app(
        code::APP_UNAVAILABLE,
        "moved-on",
        format!("the demonstration was not opened: {why}"),
        Value::Null,
    )
}

/// Why a `read`, `step`, or `wait` (`what`) stopped waiting: the window moved on before it drew the frames.
fn subject_gone(what: &str) -> RpcError {
    RpcError::app(
        code::APP_UNAVAILABLE,
        "moved-on",
        format!(
            "the {what} was not answered: the window left the demonstration it was asked on (another viewer or \
             demonstration) before drawing its frames"
        ),
        Value::Null,
    )
}

/// The part of `drawn` (a frame of `app`) that `target` names.
fn crop(app: &App, drawn: &Drawn, target: &Target) -> Result<Image, SessionError> {
    match target {
        Target::Viewport => session::crop_view(app, &drawn.rgba, drawn.size, None),
        Target::View(name) => session::crop_view(app, &drawn.rgba, drawn.size, Some(name)),
        Target::Frame | Target::Inspect { .. } | Target::Resource(_) | Target::Image(_) => {
            Ok(Image {
                rgba: drawn.rgba.clone(),
                size: drawn.size,
                rect: None,
                frame: drawn.size,
            })
        }
    }
}

impl Live<'_> {
    /// The viewer, once its scene has loaded.
    fn loaded(&mut self) -> Result<&mut App, SessionError> {
        match self.app.as_deref_mut() {
            Some(app) if !app.is_loading() => Ok(app),
            _ => Err(SessionError::NotOpen),
        }
    }

    /// The answer of the `open` that `token` names, once its demonstration is on screen; refused once a later
    /// `open` replaced it, or once the viewer it waits in has shown another demonstration for a while.
    fn complete_open(&mut self, token: u64) -> Option<Result<Value, RpcError>> {
        let wanted = self.state.opens.get(&token)?;
        if wanted.replaced {
            self.state.opens.remove(&token);
            return Some(Err(moved_on("a later `open` replaced it")));
        }
        if let Some(why) = &wanted.failed {
            let error = RpcError::app(
                code::APP_LOAD_FAILED,
                "load-failed",
                format!("the viewer could not be opened: {why}"),
                Value::Null,
            );
            self.state.opens.remove(&token);
            return Some(Err(error));
        }
        let Some(app) = self.app.as_deref() else {
            // An `open` the homepage is still navigating to keeps waiting; one whose viewer went away (the user
            // left it, or left the new one during its intro) is refused.
            let navigating = self
                .state
                .navigate
                .as_ref()
                .is_some_and(|(asked, _)| *asked == token);
            if navigating {
                return None;
            }
            self.state.opens.remove(&token);
            return Some(Err(moved_on(
                "the window was left before the demonstration opened",
            )));
        };
        // A viewer that is leaving (for this `open`'s navigation, or another) is not the one it opens.
        if app.is_loading() || app.leaving {
            return None;
        }
        let matches = same(crate::investigation::current(), wanted.investigation)
            && app.model().shot().demo == wanted.demo;
        // The viewer it was asked in counts from `asked`; one opened after the old one closed, from zero.
        let since = wanted.asked.or(wanted.left.then_some(0));
        if !matches {
            let gone = since.is_some_and(|since| app.presented() > since + MOVED_ON_AFTER);
            if gone {
                self.state.opens.remove(&token);
                return Some(Err(moved_on(
                    "the window shows another demonstration (the user went elsewhere)",
                )));
            }
            return None;
        }
        // The camera's glide into the shot ends first, so the frames an agent reads next are of the shot.
        if app.presented() <= wanted.asked.unwrap_or(0) || app.intro_playing() {
            return None;
        }
        let answer = opened(app, wanted);
        self.state.opens.remove(&token);
        Some(Ok(answer))
    }

    /// The answer of the `step` or `wait` that `token` names, once the viewer has drawn its frames.
    fn complete_step(&mut self, token: u64) -> Option<Result<Value, RpcError>> {
        let step = self.state.steps.get(&token)?;
        if step.asked.gone(self.app.as_deref()) {
            self.state.steps.remove(&token);
            return Some(Err(subject_gone("step or wait")));
        }
        let app = self.app.as_deref()?;
        let frame = app.presented();
        if app.is_loading() || frame < step.asked.frame + step.frames {
            return None;
        }
        let mut result = step.result.clone();
        result["frame"] = Value::from(frame);
        self.state.steps.remove(&token);
        Some(Ok(result))
    }

    /// The answer of the `read` that `token` names, once a frame has been read back after it was asked.
    fn complete_read(&mut self, token: u64) -> Option<Result<Value, RpcError>> {
        let (request, asked) = self.state.reads.get(&token)?;
        if asked.gone(self.app.as_deref()) {
            self.state.reads.remove(&token);
            if self.state.reads.is_empty() {
                self.state.drawn = None;
            }
            return Some(Err(subject_gone("read")));
        }
        let app = self.app.as_deref()?;
        let drawn = self
            .state
            .drawn
            .as_ref()
            .filter(|d| d.frame > asked.frame)?;
        let answer = crop(app, drawn, &request.target)
            .map_err(session_error)
            .and_then(|image| read_json(request, &image, drawn.frame));
        self.state.reads.remove(&token);
        // The pixels are kept only while a read waits for them.
        if self.state.reads.is_empty() {
            self.state.drawn = None;
        }
        Some(answer)
    }
}

impl Host for Live<'_> {
    fn kind(&self) -> HostKind {
        HostKind::Live
    }

    fn unavailable(&self, method: &str) -> Option<&'static str> {
        match method {
            "experiment" | "selftest" => Some("would start a second GPU process beside the window"),
            "reload" => Some(
                "is the window's own: it reloads edited shaders as it watches the checkout, and other content when a demonstration is opened again",
            ),
            _ => None,
        }
    }

    fn investigation(&self) -> Option<&'static dyn Investigation> {
        self.app.as_ref().map(|_| crate::investigation::current())
    }

    fn package(&self) -> Option<&'static str> {
        self.investigation().map(crate::investigations::package_of)
    }

    fn frame_count(&self) -> u64 {
        self.app.as_ref().map_or(0, |app| app.presented())
    }

    fn app(&mut self) -> Result<&mut App, SessionError> {
        self.loaded()
    }

    fn open(&mut self, request: OpenRequest) -> Result<Reply, RpcError> {
        let investigation = request.investigation;
        let demo = demo_of(investigation, request.demo.as_deref()).map_err(session_error)?;
        let token = self.state.token();
        // Only the latest `open` is followed: the ones still waiting are refused on the next poll.
        for earlier in self.state.opens.values_mut() {
            earlier.replaced = true;
        }
        // The same investigation's viewer selects the demonstration, unless it is leaving for an earlier `open`'s;
        // any other goes through the homepage, this `open` now its destination.
        let navigating = self.state.navigate.is_some();
        let asked = match self.app.as_deref_mut() {
            Some(app)
                if !app.is_loading()
                    && !app.leaving
                    && !navigating
                    && same(crate::investigation::current(), investigation) =>
            {
                // The open's caller is not at hand here.
                app.select_demo(crate::viewer::Source::Agent(None), demo);
                Some(app.presented())
            }
            app => {
                if let Some(app) = app {
                    app.leave();
                }
                self.state.navigate = Some((
                    token,
                    Navigate {
                        investigation,
                        demo,
                    },
                ));
                None
            }
        };
        let left = self.app.is_none();
        self.state.opens.insert(
            token,
            Wanted {
                investigation,
                demo,
                asked,
                left,
                replaced: false,
                failed: None,
            },
        );
        Ok(Reply::Later(Pending::Host { token }))
    }

    fn step(&mut self, frames: u32) -> Result<Reply, RpcError> {
        self.wait_frames(frames, json!({"rendered": frames}))
    }

    fn wait_frames(&mut self, frames: u32, result: Value) -> Result<Reply, RpcError> {
        let asked = Asked::now(self.loaded().map_err(session_error)?);
        let token = self.state.token();
        let frames = u64::from(frames);
        self.state.steps.insert(
            token,
            Step {
                asked,
                frames,
                result,
            },
        );
        Ok(Reply::Later(Pending::Host { token }))
    }

    fn read(&mut self, request: ReadRequest) -> Result<Reply, RpcError> {
        let app = self.loaded().map_err(session_error)?;
        // What is not the frame is read now: an inspector's two renders inside the poll, or an image.
        let investigation = crate::investigation::current();
        let now = match &request.target {
            Target::Inspect { node, resource } => Some(session::inspect_image(
                app,
                None,
                investigation,
                node,
                resource,
            )),
            Target::Resource(resource) => Some(
                session::last_writer(investigation, resource).and_then(|node| {
                    session::inspect_image(app, None, investigation, &node, resource)
                }),
            ),
            Target::Image(key) => Some(session::published_image(app, investigation, key)),
            Target::Frame | Target::Viewport | Target::View(_) => None,
        };
        if let Some(image) = now {
            let image = image.map_err(session_error)?;
            return read_json(&request, &image, app.presented()).map(Reply::Now);
        }
        // A view's name is checked now, against the frame drawn last; its pixels come with the next one.
        if let Target::View(name) = &request.target {
            session::check_view(app, name).map_err(session_error)?;
        }
        let asked = Asked::now(app);
        let token = self.state.token();
        self.state.reads.insert(token, (request, asked));
        Ok(Reply::Later(Pending::Host { token }))
    }

    fn reload(&mut self) -> Result<Reply, RpcError> {
        // `unavailable` refuses it before it gets here.
        Err(RpcError::app(
            code::APP_UNAVAILABLE,
            "unavailable",
            "`reload` is not available on the window",
            Value::Null,
        ))
    }

    fn complete(&mut self, token: u64) -> Option<Result<Value, RpcError>> {
        if self.state.reads.contains_key(&token) {
            return self.complete_read(token);
        }
        if self.state.steps.contains_key(&token) {
            return self.complete_step(token);
        }
        self.complete_open(token)
    }

    fn forget(&mut self, token: u64) {
        self.state.reads.remove(&token);
        self.state.steps.remove(&token);
        self.state.opens.remove(&token);
        // An agent that left takes its navigation with it, if the homepage has not followed it yet.
        if self
            .state
            .navigate
            .as_ref()
            .is_some_and(|(asked, _)| *asked == token)
        {
            self.state.navigate = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rpc::image::Format;

    fn read(target: &str) -> ReadRequest {
        ReadRequest {
            name: target.into(),
            target: Target::parse(target).unwrap(),
            format: Format::Png,
            max_side: None,
        }
    }

    #[test]
    fn on_the_homepage_what_needs_a_viewer_is_not_open() {
        let mut state = LiveState::default();
        let mut host = Live {
            app: None,
            state: &mut state,
        };
        assert!(host.investigation().is_none());
        assert_eq!(host.frame_count(), 0);
        for answer in [host.step(1), host.read(read("frame"))] {
            let error = answer.err().expect("refused");
            assert_eq!(error.code, code::APP_NOT_OPEN);
        }
        assert!(host.complete(1).is_none());
        assert!(host.state.take_navigation().is_none());
    }

    #[test]
    fn the_window_refuses_a_second_gpu_process_and_reload() {
        let mut state = LiveState::default();
        let host = Live {
            app: None,
            state: &mut state,
        };
        for method in ["experiment", "selftest", "reload"] {
            assert!(host.unavailable(method).is_some(), "{method}");
        }
        for method in ["open", "step", "read", "values.set", "graph"] {
            assert!(host.unavailable(method).is_none(), "{method}");
        }
    }

    #[test]
    fn leaving_the_viewer_answers_its_waiting_reads_and_steps_moved_on() {
        let mut state = LiveState::default();
        let asked = Asked {
            frame: 900,
            instance: 7,
            left: false,
        };
        let token = state.token();
        state.reads.insert(token, (read("frame"), asked));
        state.drawn = Some(Drawn {
            rgba: vec![0; 4],
            size: [1, 1],
            frame: 901,
        });
        let step = state.token();
        state.steps.insert(
            step,
            Step {
                asked,
                frames: 2,
                result: json!({}),
            },
        );
        let forgotten = state.token();
        state.reads.insert(forgotten, (read("frame"), asked));
        state.left_viewer(None);
        assert!(state.drawn.is_none());
        let mut host = Live {
            app: None,
            state: &mut state,
        };
        // A forgotten call is gone; the others are answered at once, on the homepage too.
        host.forget(forgotten);
        let kind = |answer: Option<Result<Value, RpcError>>| {
            answer
                .and_then(Result::err)
                .and_then(|e| e.data)
                .map(|data| data["kind"].clone())
        };
        assert_eq!(kind(host.complete(token)), Some(json!("moved-on")));
        assert_eq!(kind(host.complete(step)), Some(json!("moved-on")));
        assert!(host.state.reads.is_empty());
        assert!(host.state.steps.is_empty());
    }

    #[test]
    fn an_open_left_behind_by_the_window_is_refused_but_navigation_still_waits() {
        let mut state = LiveState::default();
        let mut host = Live {
            app: None,
            state: &mut state,
        };
        let investigation = crate::values::tests::test_investigation();
        let demo = investigation.demos()[0];
        let token = host.state.token();
        host.state.opens.insert(
            token,
            Wanted {
                investigation,
                demo,
                asked: None,
                left: true,
                replaced: false,
                failed: None,
            },
        );
        // The homepage has not taken the navigation yet: the open keeps waiting for the viewer.
        host.state.navigate = Some((
            token,
            Navigate {
                investigation,
                demo,
            },
        ));
        assert!(host.complete(token).is_none());
        // The viewer opened and the user left it (or left the new one during its intro): the open is refused.
        host.state.take_navigation();
        let error = host
            .complete(token)
            .expect("an answer")
            .expect_err("refused");
        assert_eq!(
            error
                .data
                .as_ref()
                .and_then(|d| d.get("kind"))
                .and_then(Value::as_str),
            Some("moved-on")
        );
    }
}
