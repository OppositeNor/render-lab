//! The headless host: `render-lab rpc`'s offscreen viewer (`crate::viewer::session`), made on the first `open`.
//! Every call is answered at once: `step` draws its frames before it answers, and `read` reads what they drew.

use super::{Host, HostKind, OpenRequest, ReadRequest, Target, open_json, read_json, reload_json};
use crate::investigation::Investigation;
use crate::rpc::backend::session_error;
use crate::rpc::hub::Reply;
use crate::rpc::protocol::{RpcError, code};
use crate::viewer::App;
use crate::viewer::session::{Session, SessionError};
use serde_json::{Value, json};

/// The offscreen session.
#[derive(Default)]
pub struct Headless {
    session: Session,
}

impl Headless {
    pub fn new() -> Headless {
        Headless::default()
    }
}

impl Host for Headless {
    fn kind(&self) -> HostKind {
        HostKind::Headless
    }

    fn unavailable(&self, _method: &str) -> Option<&'static str> {
        None
    }

    fn investigation(&self) -> Option<&'static dyn Investigation> {
        self.session.investigation()
    }

    fn package(&self) -> Option<&'static str> {
        self.session.package()
    }

    fn frame_count(&self) -> u64 {
        self.session.frame_count()
    }

    fn app(&mut self) -> Result<&mut App, SessionError> {
        self.session.app_mut()
    }

    fn open(&mut self, request: OpenRequest) -> Result<Reply, RpcError> {
        let info = self
            .session
            .open(
                request.investigation,
                request.demo.as_deref(),
                request.width,
                request.height,
                request.ui_scale,
            )
            .map_err(session_error)?;
        Ok(Reply::Now(open_json(&info)))
    }

    fn step(&mut self, frames: u32) -> Result<Reply, RpcError> {
        let frame = self.session.step(frames).map_err(session_error)?;
        Ok(Reply::Now(json!({"frame": frame, "rendered": frames})))
    }

    fn wait_frames(&mut self, _frames: u32, _result: Value) -> Result<Reply, RpcError> {
        Err(RpcError::app(
            code::APP_UNAVAILABLE,
            "unavailable",
            "a headless session draws frames only on `step`; wait for them with `step`",
            Value::Null,
        ))
    }

    fn read(&mut self, request: ReadRequest) -> Result<Reply, RpcError> {
        let image = match &request.target {
            Target::Frame => self.session.read_frame(),
            Target::Viewport => self.session.read_view(None),
            Target::View(name) => self.session.read_view(Some(name)),
            Target::Inspect { node, resource } => self.session.read_resource(node, resource),
            Target::Resource(resource) => self.session.read_last(resource),
            Target::Image(key) => self.session.read_image(key),
        }
        .map_err(session_error)?;
        read_json(&request, &image, self.session.frame_count()).map(Reply::Now)
    }

    fn reload(&mut self) -> Result<Reply, RpcError> {
        let report = self.session.reload().map_err(session_error)?;
        Ok(Reply::Now(reload_json(report)))
    }

    fn shutdown(&mut self) {
        self.session.shutdown();
    }
}
