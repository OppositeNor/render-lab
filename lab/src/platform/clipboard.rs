//! Copy plain text through the desktop's clipboard utility. No pasted text enters a shell.

use std::io::Write;
use std::process::{Command, Stdio};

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
    programs.iter().any(|args| {
        let mut command = Command::new(args[0]);
        command
            .args(&args[1..])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        super::process::no_console(&mut command);
        let Ok(mut child) = command.spawn() else {
            return false;
        };
        let written = child
            .stdin
            .take()
            .is_some_and(|mut input| input.write_all(text.as_bytes()).is_ok());
        child.wait().is_ok_and(|status| status.success()) && written
    })
}
