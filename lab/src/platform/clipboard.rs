//! Copy plain text through the desktop's clipboard utility. No pasted text enters a shell.

use super::process::Tree;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// A single literal argument for PowerShell on Windows and POSIX shells elsewhere.
pub fn quote(path: &str) -> String {
    let apostrophe = if cfg!(windows) {
        "''"
    } else {
        "'\\''"
    };
    format!("'{}'", path.replace('\'', apostrophe))
}

pub fn copy(text: &str) -> bool {
    #[cfg(windows)]
    let programs: &[&[&str]] = &[&[
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "[Console]::InputEncoding = [Text.Encoding]::UTF8; Set-Clipboard -Value ([Console]::In.ReadToEnd())",
    ]];
    #[cfg(target_os = "macos")]
    let programs: &[&[&str]] = &[&["pbcopy"]];
    #[cfg(all(unix, not(target_os = "macos")))]
    let programs: &[&[&str]] = &[
        &["wl-copy"],
        &["xclip", "-selection", "clipboard"],
        &["xsel", "--clipboard", "--input"],
    ];
    programs
        .iter()
        .any(|args| transfer(args, text, Duration::from_secs(2)))
}

/// The same deadline covers both a full stdin pipe and a utility that hangs after reading it.
fn transfer(args: &[&str], text: &str, timeout: Duration) -> bool {
    let mut command = Command::new(args[0]);
    command
        .args(&args[1..])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Ok((mut child, tree)) = Tree::spawn(&mut command) else {
        return false;
    };
    let start = Instant::now();
    let mut input = child.stdin.take().expect("piped clipboard input");
    let bytes = text.to_owned();
    let (sender, written) = mpsc::channel();
    let writer = std::thread::Builder::new().spawn(move || {
        let ok = input.write_all(bytes.as_bytes()).is_ok();
        drop(input);
        let _ = sender.send(ok);
    });
    if writer.is_ok() && written.recv_timeout(timeout.saturating_sub(start.elapsed())) == Ok(true) {
        while start.elapsed() < timeout {
            match child.try_wait() {
                // A successful utility may leave a clipboard owner running after it exits.
                Ok(Some(status)) => return status.success(),
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(_) => break,
            }
        }
    }
    tree.kill(&mut child);
    false
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn stalled_clipboard_utilities_time_out_then_fall_back() {
        let text = "x".repeat(2 * 1024 * 1024);
        for command in ["sleep 20", "cat >/dev/null; sleep 20"] {
            let start = Instant::now();
            assert!(!transfer(
                &["sh", "-c", command],
                &text,
                Duration::from_millis(150)
            ));
            assert!(start.elapsed() < Duration::from_secs(5));
        }
        assert!(transfer(&["cat"], &text, Duration::from_secs(5)));
    }
}
