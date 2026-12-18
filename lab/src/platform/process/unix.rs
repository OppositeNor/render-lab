//! Unix process trees: the child leads a process group of its own, and the group is killed; a foreground child
//! stays in the lab's group, so the terminal's Ctrl+C reaches it too, and is ended alone.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

/// Whether the child leads a group of its own (`spawn`) or stays in the lab's (`spawn_foreground`).
pub struct Tree {
    group: bool,
}

impl Tree {
    pub fn spawn(command: &mut Command) -> io::Result<(Child, Tree)> {
        command.process_group(0);
        Ok((command.spawn()?, Tree { group: true }))
    }

    pub fn spawn_foreground(command: &mut Command) -> io::Result<(Child, Tree)> {
        Ok((command.spawn()?, Tree { group: false }))
    }

    pub fn spawn_untracked(command: &mut Command) -> io::Result<(Child, Tree)> {
        Tree::spawn_foreground(command)
    }

    pub fn kill(&self, child: &Child) {
        // A child in the lab's group is ended alone, by the caller's `Child::kill`.
        if !self.group {
            return;
        }
        // SAFETY: `killpg` takes no pointers; the group's id is the child's pid, which stays its own while the
        // child is unreaped.
        let _ = unsafe { libc::killpg(child.id() as i32, libc::SIGKILL) };
    }
}

pub fn exited(child: &mut Child) -> io::Result<bool> {
    // SAFETY: a zeroed siginfo_t is valid; waitid fills it, and leaves si_pid 0 while the child still runs.
    unsafe {
        let mut info: libc::siginfo_t = std::mem::zeroed();
        let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        if libc::waitid(libc::P_PID, child.id() as libc::id_t, &mut info, flags) != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(info.si_pid() != 0)
    }
}

pub fn no_console(_command: &mut Command) {}

pub fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 checks that the process exists without sending anything.
    let sent = unsafe { libc::kill(pid, 0) };
    // Another user's process exists too: the signal is refused, not missing.
    sent == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}
