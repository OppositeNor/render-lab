//! Package tools are separate processes. Only an explicit CLI invocation starts package code.

use super::Package;
use crate::platform::{process::Tree, python};
use anyhow::{Context, Result, bail};
use std::ffi::OsString;
use std::path::Path;

const MISSING: &str = "Python 3.10+ unavailable. Install Python 3 on PATH or set RENDER_LAB_PYTHON to its absolute executable path.";

pub fn file(key: &str) -> String {
    format!("tools/{key}.py")
}

fn script(dir: &Path, key: &str) -> Result<std::path::PathBuf, String> {
    let path = file(key);
    let target = dir.join(&path);
    if !target.is_file() || target.is_symlink() || dir.join("tools").is_symlink() {
        return Err(format!(
            "expected a regular file inside the package at {path}"
        ));
    }
    let root = dir.canonicalize().map_err(|e| e.to_string())?;
    let resolved = target.canonicalize().map_err(|e| e.to_string())?;
    if !resolved.starts_with(root) {
        return Err(format!("{path} is outside the package"));
    }
    Ok(resolved)
}

pub fn validate(dir: &Path, keys: &[String], key: &str, runtime: &str) -> Result<(), String> {
    if runtime != "python3" {
        return Err(format!(
            "tool `{key}`: unsupported runtime `{runtime}` (expected python3)"
        ));
    }
    if !super::valid_name(key) || keys.iter().any(|k| k == key) {
        return Err(format!(
            "tool `{key}`: expected a unique key of lower-case words joined by _"
        ));
    }
    script(dir, key).map(|_| ())
}

pub fn problem(active: bool) -> Option<&'static str> {
    if !active {
        Some("package inactive")
    } else if python::system().is_none() {
        Some(MISSING)
    } else {
        None
    }
}

pub fn report(package: &Package, active: bool) -> Vec<serde_json::Value> {
    package.tools.iter().map(|key| {
        let reason = problem(active);
        serde_json::json!({"id": format!("{}.{key}",package.name), "key": key, "runtime":"python3",
            "available": reason.is_none(), "reason":reason})
    }).collect()
}

fn installed() -> impl Iterator<Item = (&'static Package, &'static String)> {
    crate::resources::packages()
        .iter()
        .flat_map(|p| p.tools.iter().map(move |key| (p, key)))
}

pub fn list(json: bool) -> Result<()> {
    let tools: Vec<_> = crate::resources::packages()
        .iter()
        .filter(|p| !p.tools.is_empty())
        .flat_map(|p| report(p, super::status(p).active().is_some()))
        .collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&tools)?);
    } else {
        for tool in tools {
            println!(
                "{}  python3  {}",
                tool["id"].as_str().unwrap(),
                tool["reason"].as_str().unwrap_or("available")
            );
        }
    }
    Ok(())
}

pub fn run(name: &str, args: Vec<OsString>) -> Result<()> {
    let mut matches =
        installed().filter(|(p, k)| name == k.as_str() || name == format!("{}.{k}", p.name));
    let Some((package, key)) = matches.next() else {
        bail!("unknown tool {name}. See render-lab tools and render-lab packages");
    };
    if matches.next().is_some() {
        bail!("ambiguous tool {name}. Use package.{key} from render-lab tools");
    }
    if let Some(reason) = super::status(package).problem() {
        bail!("{}.{key}: {reason}", package.name);
    }
    let python = python::system().context(MISSING)?;
    let mut cmd = python.command();
    cmd.arg(script(&package.dir, key).map_err(anyhow::Error::msg)?)
        .args(args)
        .env("RENDER_LAB_BIN", std::env::current_exe()?)
        .env("RENDER_LAB_ROOT", crate::resources::root())
        .env("RENDER_LAB_PACKAGE_DIR", package.dir.canonicalize()?)
        .env("RENDER_LAB_VERSION", env!("CARGO_PKG_VERSION"));
    let (mut child, _tree) = Tree::spawn_foreground(&mut cmd).context("launch Python tool")?;
    let status = child.wait()?;
    if !status.success() {
        std::process::exit(status.code().unwrap_or(1));
    }
    Ok(())
}
