//! Where files are per platform: the lab's settings folder, and a program inside a conda-style environment.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The lab's settings folder: `$XDG_CONFIG_HOME/render-lab`, else `%APPDATA%\render-lab` on Windows, else
/// `~/.config/render-lab`; `None` when none of them is known.
pub fn config_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    let appdata = std::env::var_os("APPDATA");
    #[cfg(not(windows))]
    let appdata: Option<OsString> = None;
    config_dir_from(
        std::env::var_os("XDG_CONFIG_HOME"),
        appdata,
        std::env::var_os("HOME"),
    )
}

/// The settings folder from the environment's folders: an absolute `XDG_CONFIG_HOME` first, then an absolute
/// `APPDATA`, then `HOME`'s `.config`.
fn config_dir_from(
    xdg: Option<OsString>,
    appdata: Option<OsString>,
    home: Option<OsString>,
) -> Option<PathBuf> {
    let absolute = |dir: Option<OsString>| dir.map(PathBuf::from).filter(|p| p.is_absolute());
    absolute(xdg)
        .or_else(|| absolute(appdata))
        .or_else(|| home.map(|home| Path::new(&home).join(".config")))
        .map(|dir| dir.join("render-lab"))
}

/// `program` inside a conda-style environment: Windows keeps its binaries in `Library/bin` under their `.exe`
/// names, the other platforms in `bin`.
pub fn environment_binary(program: &str) -> PathBuf {
    if cfg!(windows) {
        Path::new("Library/bin").join(format!("{program}.exe"))
    } else {
        Path::new("bin").join(program)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_folder_follows_the_platform() {
        let root = std::env::current_dir().unwrap();
        let xdg = root.join("xdg");
        let appdata = root.join("appdata");
        let home = root.join("home");
        let in_folder = |base: &Path| base.join("render-lab");
        let path = |xdg: Option<&Path>, appdata: Option<&Path>, home: Option<&Path>| {
            config_dir_from(
                xdg.map(|p| p.as_os_str().to_owned()),
                appdata.map(|p| p.as_os_str().to_owned()),
                home.map(|p| p.as_os_str().to_owned()),
            )
        };
        assert_eq!(
            path(Some(&xdg), Some(&appdata), Some(&home)),
            Some(in_folder(&xdg))
        );
        // A relative folder is not used, so the next one is.
        assert_eq!(
            path(Some(Path::new("xdg")), Some(&appdata), Some(&home)),
            Some(in_folder(&appdata))
        );
        assert_eq!(
            path(None, Some(Path::new("appdata")), Some(&home)),
            Some(home.join(".config").join("render-lab"))
        );
        assert_eq!(
            path(None, Some(&appdata), Some(&home)),
            Some(in_folder(&appdata))
        );
        assert_eq!(
            path(None, None, Some(&home)),
            Some(home.join(".config").join("render-lab"))
        );
        assert_eq!(path(None, None, None), None);
    }

    /// The regression this fixes: on Windows the settings go to `%APPDATA%`, not to the `$HOME/.config` the lab
    /// looked for. Windows does not set `HOME`; a Git Bash shell does, so `APPDATA` must still win there.
    #[cfg(windows)]
    #[test]
    fn the_settings_folder_is_in_appdata_on_windows() {
        let Some(appdata) = std::env::var_os("APPDATA") else {
            return; // no roaming folder here: nothing to check
        };
        let xdg = std::env::var_os("XDG_CONFIG_HOME");
        if xdg.as_deref().is_some_and(|p| Path::new(p).is_absolute()) {
            return; // an absolute XDG folder wins; the helper test covers that case
        }
        assert_eq!(config_dir(), Some(Path::new(&appdata).join("render-lab")));
    }
}
