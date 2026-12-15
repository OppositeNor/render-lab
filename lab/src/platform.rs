//! What differs between operating systems, behind portable types: the settings folder, the local clock, a file
//! lock, a file's identity, and child process trees. The rest of the lab uses these and names no
//! platform itself (no `cfg(unix)`, `cfg(windows)` or `cfg(target_os)` outside this module).

pub mod dirs;
pub mod fs;
pub mod lock;
pub mod process;
pub mod time;
