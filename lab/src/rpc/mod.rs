//! The session interface: `render-lab rpc` speaks newline-delimited JSON-RPC 2.0 over stdin/stdout (logs stay on
//! stderr) to one offscreen viewer kept alive between calls. A client can open a demonstration, set its values
//! and camera, step frames, read images and inspected resources, query the frame graph and GPU times, reload
//! edited content, and run experiments and self-tests as cancellable jobs.
//!
//! With `--listen` it also serves agents on the remote endpoint (`crate::remote`), one hub (`hub`) feeding the one
//! session; the desktop lab serves the same methods on its own window (a live `host`).
//!
//! The protocol lives here; the viewer session it drives is `crate::viewer::session`. No new crate is needed:
//! JSON is `serde_json`, PNGs the `png` crate the lab already uses, and base64 a function of its own.
//!
//! The interface is generic: methods take package, investigation, demo, and value names as strings and read
//! what is installed at run time, so it names no particular package.

pub(crate) mod agents;
pub(crate) mod animate;
pub(crate) mod backend;
pub mod host;
pub mod hub;
pub(crate) mod image;
mod jobs;
mod methods;
pub(crate) mod protocol;
mod server;

#[cfg(test)]
mod tests;

use backend::Lab;
use host::{HostKind, headless::Headless};

/// How `render-lab rpc` starts.
pub struct Options {
    /// `--package`, the default for methods that let a package be left out (the jobs').
    pub default_package: Option<String>,
    /// `--listen`: also serve agents on the remote endpoint (`crate::remote`), as the same session.
    pub listen: bool,
}

/// Runs the session on stdin/stdout until stdin closes; with `listen`, the remote endpoint's clients share it.
pub fn run(options: Options) -> anyhow::Result<()> {
    let lab = Lab::new(&options);
    let package = options.default_package.clone();
    server::serve(
        std::io::stdin(),
        std::io::stdout(),
        lab,
        Headless::new(),
        |sink| {
            if !options.listen {
                return Ok(None);
            }
            let service =
                crate::remote::Service::start(HostKind::Headless, package.as_deref(), sink)?;
            log::info!("rpc: listening on {}", service.endpoint());
            Ok(Some(service))
        },
    )
}
