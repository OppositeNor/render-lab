//! The session interface: `render-lab rpc` speaks newline-delimited JSON-RPC 2.0 over stdin/stdout (logs stay on
//! stderr) to one offscreen viewer kept alive between calls. A client can open a demonstration, set its values
//! and camera, step frames, read images and inspected resources, query the frame graph and GPU times, reload
//! edited content, and run experiments and self-tests as cancellable jobs.
//!
//! The protocol lives here; the viewer session it drives is `crate::viewer::session`. No new crate is needed:
//! JSON is `serde_json`, PNGs the `png` crate the lab already uses, and base64 a function of its own.
//!
//! The interface is generic: methods take package, investigation, demo, and value names as strings and read
//! what is installed at run time, so it names no particular package.

mod backend;
mod image;
mod jobs;
mod methods;
mod protocol;
mod server;

#[cfg(test)]
mod tests;

use backend::Lab;

/// How `render-lab rpc` starts.
pub struct Options {
    /// `--package`, the default for methods that let a package be left out (the jobs').
    pub default_package: Option<String>,
}

/// Runs the session on stdin/stdout until stdin closes.
pub fn run(options: Options) -> anyhow::Result<()> {
    server::serve(std::io::stdin(), std::io::stdout(), Lab::new(options))
}
