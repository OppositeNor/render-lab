//! The player process: one `ffplay` per sound (`src/audio.rs`), started in the foreground (`platform::process`): on
//! Unix in the lab's process group, so a terminal's Ctrl+C stops it with the lab; on Windows in a job, so a wrapper on
//! `PATH` (a package manager's shim starts the real `ffplay` as its own child) ends with the player.

use crate::platform::process::Tree;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Child, Command, Stdio};

/// A started player: its child and tree, ended when the player is dropped.
pub(super) struct Player {
    child: Child,
    tree: Tree,
}

impl Player {
    /// Starts `program` with `args`, silent: in the foreground's tree, else (a launch the tree could not start,
    /// which it has cleaned up) as an ordinary child.
    pub(super) fn spawn(program: &Path, args: &[OsString]) -> io::Result<Player> {
        let command = || {
            let mut command = Command::new(program);
            command
                .args(args)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            command
        };
        let (child, tree) = Tree::spawn_foreground(&mut command())
            .or_else(|_| Tree::spawn_untracked(&mut command()))?;
        Ok(Player { child, tree })
    }
}

impl Drop for Player {
    /// Ends the player and everything it started, and returns once they have exited.
    fn drop(&mut self) {
        self.tree.kill(&mut self.child);
    }
}
