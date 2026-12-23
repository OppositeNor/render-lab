//! What differs between operating systems, behind portable types: the settings and runtime folders, the local
//! clock, a file lock, a file's identity, child process trees, and the remote endpoint's local sockets and pipes.
//! The rest of the lab uses these and names no platform itself (no `cfg(unix)`, `cfg(windows)` or
//! `cfg(target_os)` outside this module).

pub(crate) mod clipboard;
pub mod dirs;
pub mod endpoint;
pub mod fs;
pub mod lock;
pub mod process;
pub(crate) mod python;
pub mod time;
