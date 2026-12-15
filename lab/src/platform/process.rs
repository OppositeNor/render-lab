//! Child processes and what they start: a tree the lab can end as a whole (its own process group on Unix; on
//! Windows a kill-on-close job object the child joins while still suspended, so nothing it starts escapes), whether
//! a child has exited, and windowless children on Windows.

use std::io;
use std::process::{Child, Command};

#[cfg(unix)]
#[path = "process/unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "process/windows.rs"]
mod imp;

/// A child's process tree, ended by `kill`; on Windows dropping it ends what is left too (the job's kill-on-close).
pub struct Tree {
    imp: imp::Tree,
}

impl Tree {
    /// Starts `command` as the root of a tree of its own, without a console window (Windows). The command's own
    /// settings (arguments, pipes, environment) are kept.
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Tree)> {
        let (child, imp) = imp::Tree::spawn(command)?;
        Ok((child, Tree { imp }))
    }

    /// Ends `child` (the one `spawn` started) and everything it started, and reaps it; it returns once the tree's
    /// processes have exited (on Windows, waiting up to two seconds).
    /// Starts `command` like `spawn`, but on Unix in the lab's own process group, so a terminal's Ctrl+C ends it
    /// with the lab; `kill` then ends the child alone.
    pub fn spawn_foreground(command: &mut Command) -> io::Result<(Child, Tree)> {
        let (child, imp) = imp::Tree::spawn_foreground(command)?;
        Ok((child, Tree { imp }))
    }

    /// Starts `command` as an ordinary child, without a tree of its own (no job on Windows, the lab's process
    /// group on Unix): `kill` ends the child alone. A fallback for when `spawn_foreground` could not start it.
    pub fn spawn_untracked(command: &mut Command) -> io::Result<(Child, Tree)> {
        let (child, imp) = imp::Tree::spawn_untracked(command)?;
        Ok((child, Tree { imp }))
    }

    pub fn kill(&self, child: &mut Child) {
        self.imp.kill(child);
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Whether `child` has exited. On Unix it stays unreaped, so its pid, and its process group's id, stays its own
/// until `Tree::kill` has ended the group.
pub fn exited(child: &mut Child) -> io::Result<bool> {
    imp::exited(child)
}

/// Starts `command` without a console window of its own (Windows; nothing elsewhere).
pub fn no_console(command: &mut Command) {
    imp::no_console(command);
}

/// Whether process `pid` is running.
pub fn process_alive(pid: u32) -> bool {
    imp::process_alive(pid)
}

/// The program that opens a folder in the desktop's file manager.
pub fn folder_opener() -> &'static str {
    if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;
    use std::time::{Duration, Instant};

    /// A command that runs for a minute and prints nothing.
    fn a_minute() -> Command {
        let mut command = if cfg!(windows) {
            let mut c = Command::new(std::env::var_os("ComSpec").expect("ComSpec names cmd.exe"));
            c.args(["/c", "ping", "-n", "60", "127.0.0.1"]);
            c
        } else {
            let mut c = Command::new("sleep");
            c.arg("60");
            c
        };
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    #[test]
    fn this_process_is_alive_and_a_reaped_child_is_not() {
        assert!(process_alive(std::process::id()));
        let (mut child, tree) = Tree::spawn(&mut a_minute()).expect("a child");
        let pid = child.id();
        assert!(process_alive(pid));
        tree.kill(&mut child);
        assert!(!process_alive(pid));
    }

    #[test]
    fn a_killed_tree_has_exited() {
        let (mut child, tree) = Tree::spawn(&mut a_minute()).expect("a child");
        assert!(!exited(&mut child).unwrap());
        let started = Instant::now();
        tree.kill(&mut child);
        assert!(started.elapsed() < Duration::from_secs(5));
        assert!(child.try_wait().unwrap().is_some());
    }
}
