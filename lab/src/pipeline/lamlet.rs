//! Collections written in Lamlet: a `.lam` collection's static binding `collection` is the record a TOML collection
//! is (`resource` and `shader` lists), written out as that TOML (src/script/data.rs). It imports
//! `render_lab_imports`, which the lab writes from the package's optional imports: one binding per optional import,
//! its name in camel case (`godot_voxelgi` is `godotVoxelgi`), an `Option Imported` that is `some` while the package
//! is available and `none` otherwise, and `{key p "wgsl/x"}`, the full key of `p`'s key. So a collection names an
//! optional import's keys only where it has it.
//!
//! The cook evaluates it for every choice of the optional imports the checkout has (src/cook.rs `read_lamlet`; an id
//! names one resource in all of them) and builds what any lists, marked `conditional` in the built collection,
//! which also lists the `.lam` (linked into the built package) in `lamlet`; the built manifest's `cooked-without`
//! keeps the others unavailable. The loader evaluates the built `.lam` again with the packages it found (`select`):
//! a conditional resource mounts only when that evaluation lists it, and the `.lam`'s shaders are that evaluation's.

use super::{ShaderDeclaration, read_shader, valid_id};
use crate::packages::Dependency;
use crate::script;
use std::collections::BTreeSet;
use std::path::Path;

/// The name of the Lamlet package a collection imports its optional imports from.
pub const IMPORTS: &str = "render_lab_imports";

/// What a built `.lam` collection selects: its resources' full keys, and its shaders.
pub type Selection = (BTreeSet<String>, Vec<ShaderDeclaration>);

/// The binding a `.lam` collection defines.
const BINDING: &str = "collection";

/// Whether `path` is a Lamlet collection.
pub fn is_lamlet(path: &Path) -> bool {
    path.extension().is_some_and(|e| e == "lam")
}

/// The names a binding of `render_lab_imports` may not take: those a collection's `Import* std` brings in (Lamlet's
/// standard library's own top-level definitions), `std` and `K` (the packages), the collection's own binding, the
/// imports package's `Imported` and `key`, and Lamlet's literals `true` and `false`.
pub fn taken(name: &str) -> bool {
    static NAMES: std::sync::OnceLock<BTreeSet<String>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let file = lamlet::embed::SourceFile::new("<std>/std.lam", lamlet::package::STD_SOURCE);
        let document = lamlet::embed::Engine::new().check(file);
        let std = document.map(|d| d.bindings().into_iter().map(|b| b.name));
        let mut names: BTreeSet<String> = std
            .into_iter()
            .flatten()
            .filter(|n| !n.starts_with('_'))
            .collect();
        names.extend(["std", "K", BINDING, "Imported", "key", "true", "false"].map(String::from));
        names
    });
    names.contains(name)
}

/// A package's name in camel case: `godot_voxelgi` is `godotVoxelgi`.
pub fn camel(name: &str) -> String {
    let mut out = String::new();
    for (i, word) in name.split('_').enumerate() {
        let mut chars = word.chars();
        // Each word after the first starts with a capital.
        match (i, chars.next()) {
            (0, Some(c)) => out.push(c),
            (_, Some(c)) => out.extend(c.to_uppercase()),
            (_, None) => {}
        }
        out.extend(chars);
    }
    out
}

/// `render_lab_imports` for a package's optional imports, each `some` when available.
pub fn imports_package(optional: &[Dependency]) -> script::Package {
    let mut source = String::from(
        "The package's optional imports, each some while it is available (written by the lab).\n\n\
         $[Import* std]\n\n\
         $[# Imported [% {Struct {' {Field \"name\" String}}}]]\n\
         $[# {key p k} {++ {++ {.name p} \".\"} k}]\n",
    );
    for import in optional {
        let value = if import.available {
            format!("{{some {{. name \"{}\"}}}}", import.name)
        } else {
            "none".to_string()
        };
        source.push_str(&format!(
            "$[# {} [% {{: {value} {{Option Imported}}}}]]\n",
            camel(&import.name)
        ));
    }
    script::Package {
        name: IMPORTS.to_string(),
        file: format!("<{IMPORTS}>"),
        source,
    }
}

/// The TOML collection a `.lam` collection evaluates to with `optional`'s availability.
pub fn evaluate(path: &Path, name: &str, optional: &[Dependency]) -> Result<String, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("read: {e}"))?;
    script::data::toml_with(name, &text, BINDING, &[imports_package(optional)])
}

/// What a built package's `.lam` collection selects with the packages found: the full keys of its resources, and its
/// shaders (`resolve` turning their parts into full keys).
pub fn select(
    path: &Path,
    (package, name): (&str, &str),
    optional: &[Dependency],
    resolve: &dyn Fn(&str) -> Result<String, String>,
) -> Result<Selection, String> {
    let fail = |message: String| format!("resources: {name}: {message}");
    let text = evaluate(path, name, optional).map_err(&fail)?;
    let document = toml_edit::Document::parse(text).map_err(|e| fail(format!("parse: {e}")))?;
    let tables = |key: &str| {
        document
            .get(key)
            .and_then(|r| r.as_array_of_tables())
            .into_iter()
            .flatten()
    };
    let mut ids = BTreeSet::new();
    for table in tables("resource") {
        let id = table.get("id").and_then(|i| i.as_str()).unwrap_or_default();
        if !valid_id(id) {
            return Err(fail(format!("a resource's id `{id}` is not valid")));
        }
        ids.insert(format!("{package}.{id}"));
    }
    let shaders = tables("shader")
        .map(|table| read_shader(table, (package, name), resolve, &fail))
        .collect::<Result<_, _>>()?;
    Ok((ids, shaders))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn optional(name: &str, available: bool) -> Dependency {
        Dependency {
            name: name.into(),
            url: None,
            available,
        }
    }

    #[test]
    fn an_optional_import_is_some_only_while_available() {
        let dir = std::env::temp_dir().join(format!("render-lab-lamlet-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("resources.lam");
        std::fs::write(
            &path,
            "Resources.\n\n$[Import* std]\n$[Import* render_lab_imports]\n\n\
             $[# _own [% {' {. id \"text/en\" kind \"file\" source \"en.ftl\" license \"MIT\"}}]]\n\
             $[# {_cones v} {' {. id \"shader/cones\" parts {' \"wgsl/ao\" {key v \"wgsl/cone-trace\"}}}}]\n\
             $[# collection [% {. resource _own shader {caseOption otherPackage {^ {} {'}} _cones}}]]\n",
        )
        .unwrap();
        let with = evaluate(&path, "resources.lam", &[optional("other_package", true)]).unwrap();
        assert!(
            with.contains("parts = [\"wgsl/ao\", \"other_package.wgsl/cone-trace\"]"),
            "{with}"
        );
        let without =
            evaluate(&path, "resources.lam", &[optional("other_package", false)]).unwrap();
        assert!(!without.contains("[[shader]]"), "{without}");
        // Selected again, the shader's parts resolve; without it, only the resource is listed.
        let resolve = |r: &str| {
            Ok(if r.contains('.') {
                r.to_string()
            } else {
                format!("p.{r}")
            })
        };
        let (ids, shaders) = select(
            &path,
            ("p", "resources.lam"),
            &[optional("other_package", true)],
            &resolve,
        )
        .unwrap();
        assert_eq!(ids.into_iter().collect::<Vec<_>>(), ["p.text/en"]);
        assert_eq!(
            shaders[0].parts,
            ["p.wgsl/ao", "other_package.wgsl/cone-trace"]
        );
        let (_, shaders) = select(
            &path,
            ("p", "resources.lam"),
            &[optional("other_package", false)],
            &resolve,
        )
        .unwrap();
        assert!(shaders.is_empty());
        assert_eq!(camel("godot_voxelgi"), "godotVoxelgi");
    }
}
