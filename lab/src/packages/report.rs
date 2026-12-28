//! The `packages --json` report, and the library handles it shows: what `render-lab rpc`'s `packages` method
//! returns and the command prints.

use crate::investigations;
use crate::packages::{Missing, Package, Status, Why};
use serde_json::{Value, json};

/// What opening a package's library gave: its handles and the C functions it resolved, or why it is not active
/// (what it waits for, or why it was refused).
pub type Loaded = Result<(Vec<String>, Vec<String>), String>;

/// A package's library: its file and what opening it gave, or None for a package without one that was not
/// expected in the installed list.
pub fn library(m: &Package) -> Option<(String, Loaded)> {
    let (name, _) = m.library.as_ref()?;
    let loaded = investigations::libraries()
        .iter()
        .find(|l| l.package == m.name)?;
    let handles = loaded.handles().map(|h| {
        // The C functions it resolved in its imports' libraries, each `package: symbol`.
        let resolved = h
            .resolved
            .iter()
            .filter(|(_, s)| !s.ends_with("_signature"));
        (
            h.names().map(String::from).collect(),
            resolved.map(|(p, s)| format!("{p}: {s}")).collect(),
        )
    });
    Some((
        crate::packages::library_path(m, name).display().to_string(),
        handles.ok_or_else(|| loaded.status.problem().unwrap_or_default()),
    ))
}

/// A mounted package's status, as its library's negotiation left it: active, with the dependencies it does without;
/// waiting for those it cannot; or refused. A package without a library is active, without its unavailable optional
/// imports (it would wait for an unavailable dependency).
pub fn status(m: &Package) -> Status<()> {
    let library = investigations::libraries()
        .iter()
        .find(|l| l.package == m.name);
    match library.map(|l| &l.status) {
        Some(Status::Active { unavailable, .. }) => Status::Active {
            opened: (),
            unavailable: unavailable.clone(),
        },
        Some(Status::Wait(missing)) => Status::Wait(missing.clone()),
        Some(Status::Refused(error)) => Status::Refused(error.clone()),
        None => Status::Active {
            opened: (),
            unavailable: m.unavailable().map(String::from).collect(),
        },
    }
}

/// The dependencies of a mounted package that are unavailable and that its library does without.
pub fn unavailable(m: &Package) -> Vec<String> {
    match status(m) {
        Status::Active { unavailable, .. } => unavailable,
        _ => Vec::new(),
    }
}

/// A waiting package's status fields, as JSON: `waiting`, and what it misses.
fn waiting_json(missing: &[Missing]) -> Value {
    json!({"status": "waiting", "missing": missing_json(missing)})
}

/// What a package misses, as JSON: each name, why, and a cycle's path.
fn missing_json(missing: &[Missing]) -> Vec<Value> {
    missing
        .iter()
        .map(|d| {
            let cycle = match &d.why {
                Why::Cycle(path) => Some(path),
                _ => None,
            };
            json!({"name": d.name, "why": d.word(), "cycle": cycle})
        })
        .collect()
}

/// Every installed package as JSON: metadata, imports, optional imports, exports, dependencies, library, demos, fields, and its
/// status: `active` with the dependencies its library does without (`unavailable`), `waiting` with what it misses,
/// or `refused` with the error (a package whose manifest did not read has only its name). A mounted package whose
/// library waits or was refused has that status, its content mounted.
pub fn json() -> Vec<Value> {
    let mounted = crate::resources::packages().iter().map(|m| {
        let (state, unusable) = match status(m) {
            Status::Active { unavailable, .. } => (
                json!({"status": "active", "unavailable": unavailable}),
                unavailable,
            ),
            Status::Wait(missing) => (waiting_json(&missing), names(&missing)),
            Status::Refused(error) => (json!({"status": "refused", "error": error}), Vec::new()),
        };
        package(m, state, &unusable)
    });
    let waiting = crate::resources::waiting()
        .iter()
        .map(|(m, missing)| package(m, waiting_json(missing), &names(missing)));
    let refused = crate::resources::refused().iter().map(
        |(name, error)| json!({"id": name, "name": name, "status": "refused", "error": error}),
    );
    mounted.chain(waiting).chain(refused).collect()
}

/// The names of what a waiting package misses.
fn names(missing: &[Missing]) -> Vec<String> {
    missing.iter().map(|m| m.name.clone()).collect()
}

/// One read package as JSON, with `status`'s fields added; a dependency or optional import is available unless its
/// manifest's scan or the package's library (`unusable`, its status's names) finds it is not.
fn package(m: &Package, status: Value, unusable: &[String]) -> Value {
    let available = |d: &crate::packages::Dependency| d.available && !unusable.contains(&d.name);
    let demos: Vec<Value> = m
        .demos
        .iter()
        .map(|d| {
            json!({"key": d.key, "title": d.title, "timeline": d.timeline, "audio": d.audio, "for": d.narrates})
        })
        .collect();
    let library = library(m).map(|(file, loaded)| match loaded {
        Ok((handles, imports)) => json!({"file": file, "handles": handles, "imports": imports}),
        Err(error) => json!({"file": file, "error": error}),
    });
    let fields: Vec<Value> = m
        .fields
        .iter()
        .map(|f| {
            json!({"key": f.key, "title": f.title, "summary": f.summary, "icon": f.icon, "order": f.order})
        })
        .collect();
    let dependencies: Vec<Value> = m
        .dependencies
        .iter()
        .map(|d| json!({"name": d.name, "url": d.url, "available": available(d)}))
        .collect();
    let optional: Vec<Value> = m
        .optional_imports
        .iter()
        .map(|d| json!({"name": d.name, "available": available(d)}))
        .collect();
    let tools = super::tools::report(m, status["status"] == "active");
    let mut out = json!({"tools": tools, "dependencies": dependencies, "id": m.name, "name": m.display_name, "author": m.author, "contact": m.contact, "license": m.license, "manifest": m.manifest, "import": {"required": m.imports, "optional": optional}, "export": m.exports, "library": library, "demos": demos, "fields": fields, "field": m.field});
    if let (Some(out), Value::Object(status)) = (out.as_object_mut(), status) {
        out.extend(status);
    }
    out
}
