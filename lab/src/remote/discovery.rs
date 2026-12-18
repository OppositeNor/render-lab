//! Discovery files: each lab that listens writes `<runtime dir>/<pid>.json` (written to a temporary file, then
//! renamed), saying where its endpoint is and what it is, so a client finds the labs running for this user.

use crate::platform::endpoint::EndpointName;
use crate::platform::process::process_alive;
use crate::rpc::host::HostKind;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// One lab's discovery file.
#[derive(Clone, Debug, PartialEq)]
pub struct Discovered {
    pub pid: u32,
    /// The endpoint, as `platform::endpoint::connect` takes it.
    pub endpoint: String,
    /// `live` or `headless`.
    pub host: String,
    pub version: String,
    pub protocol: String,
    /// The lab's root (its checkout, or its release folder).
    pub root: String,
    /// When it started, in seconds since 1970 (UTC).
    pub started: i64,
    /// The package a headless lab was started with (`--package`).
    pub package: Option<String>,
}

impl Discovered {
    /// This lab's entry.
    pub fn now(
        pid: u32,
        endpoint: &EndpointName,
        host: HostKind,
        package: Option<&str>,
    ) -> Discovered {
        Discovered {
            pid,
            endpoint: endpoint.to_string(),
            host: host.name().into(),
            version: env!("CARGO_PKG_VERSION").into(),
            protocol: "jsonrpc-2.0".into(),
            root: crate::resources::root().display().to_string(),
            started: crate::platform::time::unix_now(),
            package: package.map(String::from),
        }
    }

    pub fn json(&self) -> Value {
        let mut value = json!({
            "pid": self.pid,
            "endpoint": self.endpoint,
            "host": self.host,
            "version": self.version,
            "protocol": self.protocol,
            "root": self.root,
            "started": self.started,
        });
        if let Some(package) = &self.package {
            value["package"] = json!(package);
        }
        value
    }

    /// An entry from its file's JSON; `None` when it is not one.
    pub fn parse(value: &Value) -> Option<Discovered> {
        let text = |key: &str| value.get(key)?.as_str().map(String::from);
        Some(Discovered {
            pid: u32::try_from(value.get("pid")?.as_u64()?).ok()?,
            endpoint: text("endpoint")?,
            host: text("host")?,
            version: text("version")?,
            protocol: text("protocol")?,
            root: text("root")?,
            started: value.get("started")?.as_i64()?,
            package: text("package"),
        })
    }
}

/// The file of process `pid`.
fn path_of(dir: &Path, pid: u32) -> PathBuf {
    dir.join(format!("{pid}.json"))
}

/// Writes `entry`'s file into `dir` (the runtime folder); returns its path.
pub fn write_in(dir: &Path, entry: &Discovered) -> std::io::Result<PathBuf> {
    let path = path_of(dir, entry.pid);
    let partial = dir.join(format!("{}.json.partial", entry.pid));
    std::fs::write(&partial, format!("{:#}\n", entry.json()))?;
    if let Err(e) = std::fs::rename(&partial, &path) {
        // A failed rename (the old file held open on Windows) must not leave the partial behind.
        let _ = std::fs::remove_file(&partial);
        return Err(e);
    }
    Ok(path)
}

/// The labs running for this user, by pid.
pub fn discover() -> Vec<Discovered> {
    match crate::platform::dirs::runtime_dir() {
        Ok(dir) => read_in(&dir, process_alive),
        Err(_) => Vec::new(),
    }
}

/// Removes the files of labs that have ended.
pub fn clean_dead() {
    if let Ok(dir) = crate::platform::dirs::runtime_dir() {
        clean_in(&dir, process_alive);
    }
}

/// The entries in `dir` whose process `alive` says runs.
fn read_in(dir: &Path, alive: impl Fn(u32) -> bool) -> Vec<Discovered> {
    let mut found: Vec<Discovered> = entries(dir)
        .into_iter()
        .filter_map(|(_, entry)| entry)
        .filter(|entry| alive(entry.pid))
        .collect();
    found.sort_by_key(|entry| entry.pid);
    found
}

/// Removes the files in `dir` of processes `alive` says have ended, and files that are not entries.
fn clean_in(dir: &Path, alive: impl Fn(u32) -> bool) {
    for (path, entry) in entries(dir) {
        if entry.is_none_or(|entry| !alive(entry.pid)) {
            let _ = std::fs::remove_file(path);
        }
    }
    for item in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        // A lab that crashed between writing its partial file and renaming it leaves one behind.
        let path = item.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".json.partial") else {
            continue;
        };
        let pid = stem.parse::<u32>().ok();
        if pid.is_none_or(|pid| !alive(pid)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Every `<pid>.json` in `dir`, parsed where it is an entry of that pid.
fn entries(dir: &Path) -> Vec<(PathBuf, Option<Discovered>)> {
    let mut out = Vec::new();
    for item in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = item.path();
        let Some(pid) = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".json"))
            .and_then(|n| n.parse::<u32>().ok())
        else {
            continue;
        };
        let entry = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| Discovered::parse(&value))
            .filter(|entry| entry.pid == pid);
        out.push((path, entry));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "render-lab-discovery-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn entry(pid: u32) -> Discovered {
        Discovered::now(
            pid,
            &EndpointName::parse(&format!("/run/x/{pid}.sock")),
            HostKind::Headless,
            Some("godot_ssr"),
        )
    }

    #[test]
    fn an_entry_reads_back_as_written() {
        let dir = folder("round-trip");
        let written = entry(41);
        let path = write_in(&dir, &written).unwrap();
        assert_eq!(path, dir.join("41.json"));
        assert_eq!(read_in(&dir, |_| true), vec![written]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_ended_labs_file_is_skipped_and_cleaned() {
        let dir = folder("dead");
        write_in(&dir, &entry(41)).unwrap();
        write_in(&dir, &entry(42)).unwrap();
        std::fs::write(dir.join("43.json"), "not json").unwrap();
        let alive = |pid: u32| pid == 42;
        let found: Vec<u32> = read_in(&dir, alive).iter().map(|e| e.pid).collect();
        assert_eq!(found, vec![42]);
        clean_in(&dir, alive);
        assert!(!dir.join("41.json").exists());
        assert!(!dir.join("43.json").exists());
        assert!(dir.join("42.json").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dead_labs_partial_file_is_cleaned_and_a_live_one_kept() {
        let dir = folder("partial");
        std::fs::write(dir.join("41.json.partial"), "partial").unwrap();
        std::fs::write(dir.join("42.json.partial"), "partial").unwrap();
        clean_in(&dir, |pid| pid == 42);
        assert!(!dir.join("41.json.partial").exists());
        assert!(dir.join("42.json.partial").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failed_write_leaves_no_partial_file() {
        let dir = folder("failed-write");
        std::fs::create_dir(dir.join("41.json")).unwrap();
        assert!(write_in(&dir, &entry(41)).is_err());
        assert!(!dir.join("41.json.partial").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
