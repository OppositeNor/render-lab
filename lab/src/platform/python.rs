//! Locate a system Python once, without importing site packages or the tool being inspected.

use super::process::Tree;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

pub struct Python {
    path: PathBuf,
    launcher: bool,
}

impl Python {
    pub fn command(&self) -> Command {
        let mut cmd = Command::new(&self.path);
        if self.launcher {
            cmd.arg("-3");
        }
        cmd.args(["-I", "-B", "-u", "-X", "utf8"]);
        cmd
    }

    fn compatible(&self) -> bool {
        // A distinct exit code keeps a stub that just exits successfully from passing the probe.
        let mut cmd = self.command();
        cmd.args([
            "-S",
            "-c",
            "import sys; sys.exit(73 if (3,10) <= sys.version_info < (4,) else 1)",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
        let Ok((mut child, tree)) = Tree::spawn(&mut cmd) else {
            return false;
        };
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.code() == Some(73),
                Ok(None) if start.elapsed() < Duration::from_secs(2) => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    tree.kill(&mut child);
                    return false;
                }
            }
        }
    }
}

pub fn system() -> Option<&'static Python> {
    static SYSTEM: OnceLock<Option<Python>> = OnceLock::new();
    SYSTEM.get_or_init(find).as_ref()
}

fn find() -> Option<Python> {
    if let Some(path) = std::env::var_os("RENDER_LAB_PYTHON") {
        let python = Python {
            path: path.into(),
            launcher: false,
        };
        return (python.path.is_absolute() && python.compatible()).then_some(python);
    }
    #[cfg(windows)]
    let names = ["py.exe", "python.exe", "python3.exe"];
    #[cfg(unix)]
    let names = ["python3", "python"];
    let path = std::env::var_os("PATH")?;
    for name in names {
        for dir in std::env::split_paths(&path).filter(|p| p.is_absolute()) {
            let path = dir.join(name);
            if path.is_file() {
                let python = Python {
                    path,
                    launcher: name == "py.exe",
                };
                if python.compatible() {
                    return Some(python);
                }
            }
        }
    }
    None
}
