//! The `packages --json` report, and the library handles it shows: what `render-lab rpc`'s `packages` method
//! returns and the command prints.

use crate::investigations;
use crate::packages::Package;
use serde_json::{Value, json};

/// What opening a package's library gave: its handles, or why it could not be loaded.
pub type Loaded = Result<(Vec<String>, Vec<String>), String>;

/// A package's library: its file and what opening it gave, or None for a package without one that was not
/// expected in the installed list.
pub fn library(m: &Package) -> Option<(String, Loaded)> {
    let (name, _) = m.library.as_ref()?;
    let loaded = investigations::libraries()
        .iter()
        .find(|l| l.package == m.name)?;
    Some((
        crate::packages::library_path(m, name).display().to_string(),
        loaded
            .loaded
            .as_ref()
            .map(|h| {
                // The C functions it resolved in its imports' libraries, each `package: symbol`.
                let resolved = h
                    .resolved
                    .iter()
                    .filter(|(_, s)| !s.ends_with("_signature"));
                (
                    h.names().map(String::from).collect(),
                    resolved.map(|(p, s)| format!("{p}: {s}")).collect(),
                )
            })
            .map_err(Clone::clone),
    ))
}

/// Every installed package as JSON: metadata, imports, exports, library, demos, fields.
pub fn json() -> Vec<Value> {
    crate::resources::packages()
        .iter()
        .map(|m| {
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
            json!({"name": m.name, "author": m.author, "contact": m.contact, "license": m.license, "manifest": m.manifest, "import": m.imports, "export": m.exports, "library": library, "demos": demos, "fields": fields, "field": m.field})
        })
        .collect()
}
