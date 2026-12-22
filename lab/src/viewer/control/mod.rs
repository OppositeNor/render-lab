//! The viewer's controllers: what turns the user's events and the time into messages for `update`
//! (src/viewer/msg.rs), and the shader watcher.

pub(crate) mod clock;
pub(crate) mod input;
pub(crate) mod rpc;
pub(crate) mod script;
pub(crate) mod watcher;

mod dispatch;
