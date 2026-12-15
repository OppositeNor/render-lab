//! Where files are per platform: the lab's settings folder, the folder of running labs' endpoints, and a program
//! inside a conda-style environment.

use std::ffi::OsString;
use std::io;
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

/// This user's folder for running labs (their endpoints and discovery files), made private when missing:
/// `$XDG_RUNTIME_DIR/render-lab`; else on macOS `$TMPDIR/render-lab-<uid>` (a per-user temporary folder); else
/// `$XDG_CACHE_HOME/render-lab/run` or `~/.cache/render-lab/run`; on Windows `%LOCALAPPDATA%\render-lab\run`,
/// else `%USERPROFILE%\AppData\Local\render-lab\run`, else `<temporary folder>\render-lab\run`.
pub fn runtime_dir() -> io::Result<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let dir = if cfg!(windows) {
        var("LOCALAPPDATA")
            .or_else(|| var("USERPROFILE").map(|home| home.join("AppData").join("Local")))
            .or_else(|| {
                let temp = std::env::temp_dir();
                temp.is_absolute().then_some(temp)
            })
            .map(|dir| dir.join("render-lab").join("run"))
    } else if let Some(runtime) = var("XDG_RUNTIME_DIR") {
        Some(runtime.join("render-lab"))
    } else if cfg!(target_os = "macos") {
        var("TMPDIR").map(|tmp| tmp.join(format!("render-lab-{}", user_id())))
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|home| home.join(".cache")))
            .map(|cache| cache.join("render-lab").join("run"))
    };
    let dir = dir.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            if cfg!(windows) {
                "no folder for running labs (no LOCALAPPDATA, USERPROFILE, or TEMP)"
            } else {
                "no folder for running labs (no HOME)"
            },
        )
    })?;
    private_dir(&dir)?;
    Ok(dir)
}

/// Makes `dir` (and its parents) when missing, and checks that only this user can enter it: on Unix it must be
/// a real folder this user owns, and its mode becomes exactly 0700.
pub fn private_dir(dir: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let metadata = std::fs::symlink_metadata(dir)?;
        if !metadata.is_dir() || metadata.uid() != user_id() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("{} is not a folder of this user's", dir.display()),
            ));
        }
        if metadata.mode() & 0o777 != 0o700 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}

/// This process's effective user id (0 where there is none, on Windows).
fn user_id() -> u32 {
    #[cfg(unix)]
    {
        // SAFETY: `geteuid` takes nothing and cannot fail.
        unsafe { libc::geteuid() }
    }
    #[cfg(not(unix))]
    {
        0
    }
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

    #[test]
    fn the_runtime_folder_is_private() {
        let dir = runtime_dir().expect("a runtime folder");
        assert!(dir.is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "{} is {mode:o}", dir.display());
        }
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
