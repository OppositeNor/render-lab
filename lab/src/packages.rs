//! Packages: the folders the lab's content comes in. Every package is a
//! directory with a `manifest.toml`. The loader reads the built packages, in
//! `packages/` beside the binary (src/resources.rs); a source checkout's
//! `packages/` holds their sources, which the build makes them from
//! (src/cook.rs). A manifest has:
//!
//! - `name`: the directory's name, lower-case words joined by `_`
//!   (`render_lab`);
//! - `author`, `license`, and, if given, `contact`;
//! - `import`: the packages it names resources of;
//! - `export`: its keys other packages may name;
//! - `library` and `negotiate`, if it has code: the name of its library (a
//!   cdylib, `lib<library>.so`: in a built package's `lib/`, else where the
//!   Cargo build puts it, beside the binary) and the symbol of its
//!   negotiation function (src/plugin.rs), which hands the lab its method
//!   handles (its investigations);
//! - `cooked-from`, in a built package: the source package it was built from;
//! - `requires`, if given: what the lab must offer for its investigations to run (`"ray-tracing"`: hardware
//!   ray queries, src/gpu.rs); where it does not, they are listed as unavailable, with the reason
//!   (src/investigations.rs `unavailable`);
//! - `credit-text`, if given: a key of its text tables, a short line of the
//!   copyright and license of what it holds, shown after the engine's version
//!   at the top right of its frames (`{year}` in it is the current year);
//! - `description-text`, if given: a key of its text tables, a line on what it holds, shown on the homepage's
//!   Packages page (without one, a series package shows its first series' summary, and a narration package a line
//!   of the lab's);
//! - `[[notice]]` tables, the legal notices of what it holds (an engine's
//!   copyright, license, and trademarks), shown wherever its content is (the
//!   homepage's selection page, the end of its videos, beside a video's file):
//!   each a `notice-text`, a key of its text tables, and, if it has terms of
//!   its own, its `license`, a file of the package that is built with it;
//! - `[[provides]]` tables, each of a `type`:
//!   - `"resource"`: a collection, the file at `path` (relative to the
//!     manifest), of `[[resource]]` and `[[shader]]` tables (the format is in
//!     src/pipeline);
//!   - `"demo"`: a narrated timeline the viewer plays: its `key`, `title`,
//!     `edition` (its name on the homepage's picker), the resources of its
//!     `timeline` and `audio`, and, if given, `for`: the imported package whose
//!     investigations it narrates (a narration package's; without it, its own);
//!   - `"series"`: investigations told as the parts of one story (`Series`);
//!   - `"field"`: a field of study, a folder of the homepage (src/packages/fields.rs);
//! - `[[dependency]]` tables, packages it can use when they are installed: each a `name` and, if given, a `url`
//!   where it is published (`https`, `{version}` the lab's version; an investigation's narration package,
//!   `<name>_narration`, is one, which the homepage offers to download when it is missing: src/install.rs). A dependency orders nothing and gives no
//!   access to its keys (an import does both); it is available when it is installed and its manifest reads. A
//!   package's library decides in its negotiation which unavailable ones it can do without (src/plugin.rs,
//!   `optional`); a package without one waits until all are available;
//! - `optional-import`, if given: packages it uses when they are installed. An installed one orders the package
//!   as an import does; it is available when it is active, and then the package's content may name its exported
//!   keys (from a Lamlet collection, which has it as `some`: src/pipeline/lamlet.rs) and its library resolve its
//!   C functions (`negotiate!`'s `optional imports`). Unavailable, it is a missing name of the negotiation: the
//!   package loads without a library or one that names it `optional`, and waits otherwise;
//! - `field`, if given: the field its investigations are in, `<package>.<key>` of a field a package declares
//!   (an import's, which exports the key, or its own); without it they are in the homepage's Other folder.
//!
//! A package's keys are its own (`font/dejavu-sans`); everywhere else a
//! resource is named by its full key, `<package>.<key>`
//! (`render_lab.font/dejavu-sans`). In a package's content, a reference
//! without a `.` is to one of its own keys, and `<package>.<key>` is to a key
//! that an imported package exports. The lab's code names full keys.
//!
//! `scan` reads the manifests and decides each package's status
//! (src/packages/dependencies.rs): a package whose manifest does not read is
//! refused, one that misses an import (not installed, waiting, refused, or in
//! a cycle) waits, and the rest are active, ordered so that each comes after
//! the packages it imports. The resource registry (src/resources.rs) reads
//! the active packages' collections in that order, and `load_all` opens
//! their libraries in that order when the lab first needs its
//! investigations (src/investigations.rs): each library gets the handles of
//! its imports' libraries (src/plugin/abi.rs), and one whose import was
//! refused is refused too.

use crate::plugin::abi::{RlPackage, RlStr};
use crate::plugin::{self, Handles, NegotiateFn, Negotiated};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};

mod dependencies;
mod fields;
mod report;
pub use dependencies::{Missing, Scan, Why, scan, scan_beside};
pub use fields::Field;
pub use report::{
    Loaded as LibraryLoaded, json as report_json, library as library_report, status, unavailable,
};

/// A legal notice of a package (`[[notice]]`): its text, a key of the
/// package's text tables, and the file of its terms, relative to the package.
#[derive(Clone)]
pub struct Notice {
    pub text: String,
    pub license: Option<String>,
}

/// A narrated timeline a package provides, with its references resolved to full keys.
pub struct Demo {
    pub key: String,
    pub title: String,
    pub timeline: String,
    pub audio: String,
    /// The package whose investigations it narrates (`for`, one it imports); None: its own.
    pub narrates: Option<String>,
}

/// A series a package provides (`type = "series"`): investigations told one
/// after another as the parts of one story, each part an imported package
/// (its investigation and its narrated timelines), in order.
pub struct Series {
    pub key: String,
    /// Its title and summary by language (`en`, `zh-CN`, ...).
    pub title: BTreeMap<String, String>,
    pub summary: BTreeMap<String, String>,
    /// The packages of its parts, in the order they are told.
    pub parts: Vec<String>,
}

impl Series {
    /// Its title in `language`, else in English.
    pub fn title_in(&self, language: &str) -> &str {
        self.title
            .get(language)
            .or_else(|| self.title.get("en"))
            .map_or("", String::as_str)
    }

    /// Its summary in `language`, else in English.
    pub fn summary_in(&self, language: &str) -> &str {
        self.summary
            .get(language)
            .or_else(|| self.summary.get("en"))
            .map_or("", String::as_str)
    }
}

/// A package another can use when it is installed (`[[dependency]]`).
#[derive(Clone)]
pub struct Dependency {
    pub name: String,
    /// Where it is published (`{version}` the lab's version).
    pub url: Option<String>,
    /// Whether it is installed and its manifest reads (decided by `scan`).
    pub available: bool,
}

pub struct Package {
    pub name: String,
    pub author: String,
    pub contact: Option<String>,
    pub license: String,
    /// Its directory.
    pub dir: PathBuf,
    /// Its manifest, from the lab's root, for messages.
    pub manifest: String,
    pub imports: Vec<String>,
    /// Its own keys, without its name.
    pub exports: Vec<String>,
    /// A built package's source package.
    pub cooked_from: Option<String>,
    /// Its library and the symbol of its negotiation function.
    pub library: Option<(String, String)>,
    /// Its collections, in the order the manifest lists them.
    pub collections: Vec<PathBuf>,
    pub demos: Vec<Demo>,
    pub series: Vec<Series>,
    /// The fields of study it declares, and the one its investigations are in (`field`, a full key once scanned).
    pub fields: Vec<Field>,
    pub field: Option<String>,
    /// Its legal notices, in the order the manifest lists them.
    pub notices: Vec<Notice>,
    /// Its copyright and license line (`credit-text`), a text key.
    pub credit: Option<String>,
    /// A line on what it holds (`description-text`), a text key.
    pub description: Option<String>,
    /// What its investigations need of the lab (`requires`, of `REQUIREMENTS`).
    pub requires: Vec<String>,
    /// The packages it can use when they are installed, in the manifest's order.
    pub dependencies: Vec<Dependency>,
    /// The packages it imports when they are installed (`optional-import`; no url).
    pub optional_imports: Vec<Dependency>,
    /// A built package that waited when it was cooked (`waits-on`, src/cook.rs): what it missed then. It waits
    /// until it is cooked again, whatever is installed now.
    pub waits_on: Vec<String>,
    /// A built package's optional imports it was cooked without (`cooked-without`, src/cook.rs): unavailable to it
    /// until it is cooked again, as its Lamlet collections' resources for them were not built.
    pub cooked_without: Vec<String>,
}

/// What a package may require: hardware ray tracing (src/gpu.rs `ray_tracing`).
pub const REQUIREMENTS: &[&str] = &["ray-tracing"];

impl Package {
    /// The packages it comes after when they are installed: its imports, then the optional imports its build can
    /// use (not those it was cooked without).
    pub fn orders(&self) -> impl Iterator<Item = &String> + Clone {
        let usable = self
            .optional_imports
            .iter()
            .map(|o| &o.name)
            .filter(|name| !self.cooked_without.contains(name));
        self.imports.iter().chain(usable)
    }

    /// Its unavailable dependencies and optional imports, by name: what its negotiation is told is missing.
    pub fn unavailable(&self) -> impl Iterator<Item = &str> {
        self.dependencies
            .iter()
            .chain(&self.optional_imports)
            .filter(|d| !d.available)
            .map(|d| d.name.as_str())
    }

    /// Why its investigations cannot run here, or None when the lab offers all it requires.
    pub fn unmet(&self) -> Option<&'static str> {
        self.requires
            .iter()
            .any(|r| r == "ray-tracing")
            .then_some(())
            .filter(|_| !crate::gpu::ray_tracing_supported())
            .map(|_| "needs hardware ray tracing (Vulkan ray queries), which this GPU or driver does not offer")
    }
}

const FIELDS: &[&str] = &[
    "name",
    "author",
    "contact",
    "license",
    "import",
    "export",
    "library",
    "negotiate",
    "cooked-from",
    "provides",
    "notice",
    "credit-text",
    "description-text",
    "requires",
    "field",
    "dependency",
    "optional-import",
    "waits-on",
    "cooked-without",
];

/// A package's name: lower-case words joined by `_`.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('_').all(|w| {
            !w.is_empty()
                && w.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// A demonstration's key: letters, digits, `-` and `_` (`video-zh-CN`).
fn valid_demo_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// A field of strings by language (`title = { en = "…", zh-CN = "…" }`), English required.
fn by_language(
    table: &toml_edit::Table,
    field: &str,
    fail: &dyn Fn(String) -> String,
) -> Result<BTreeMap<String, String>, String> {
    let wrong = || {
        fail(format!(
            "`{field}` is a table of strings by language, with `en` (`{field} = {{ en = \"…\", zh-CN = \"…\" }}`)"
        ))
    };
    let item = table.get(field).ok_or_else(wrong)?;
    let entries = item
        .as_inline_table()
        .map(|t| {
            t.iter()
                .map(|(k, v)| (k.to_string(), v.as_str().map(String::from)))
                .collect::<Vec<_>>()
        })
        .or_else(|| {
            item.as_table().map(|t| {
                t.iter()
                    .map(|(k, v)| (k.to_string(), v.as_str().map(String::from)))
                    .collect()
            })
        })
        .ok_or_else(wrong)?;
    let mut out = BTreeMap::new();
    for (language, text) in entries {
        out.insert(language, text.filter(|t| !t.is_empty()).ok_or_else(wrong)?);
    }
    if !out.contains_key("en") {
        return Err(wrong());
    }
    Ok(out)
}

/// One table's string field, or an error naming it.
fn string(
    table: &toml_edit::Table,
    field: &str,
    fail: &dyn Fn(String) -> String,
) -> Result<Option<String>, String> {
    match table.get(field) {
        None => Ok(None),
        Some(item) => item
            .as_str()
            .filter(|s| !s.is_empty())
            .map(|s| Some(s.to_string()))
            .ok_or_else(|| fail(format!("`{field}` is a string"))),
    }
}

/// `strings` of an optional field: empty when it is left out.
fn strings_or_empty(
    table: &toml_edit::Table,
    field: &str,
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<String>, String> {
    match table.contains_key(field) {
        true => strings(table, field, fail),
        false => Ok(Vec::new()),
    }
}

fn strings(
    table: &toml_edit::Table,
    field: &str,
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<String>, String> {
    let list = table
        .get(field)
        .ok_or_else(|| fail(format!("`{field}` is missing (a list, which may be empty)")))?;
    let list = list
        .as_array()
        .ok_or_else(|| fail(format!("`{field}` is a list of strings")))?;
    list.iter()
        .map(|v| {
            v.as_str()
                .map(String::from)
                .ok_or_else(|| fail(format!("`{field}` is a list of strings")))
        })
        .collect()
}

/// Reads one manifest. Demo references stay as written until `scan` resolves them.
fn read(root: &Path, dir: &Path) -> Result<(Package, Vec<(String, String)>), String> {
    let path = dir.join("manifest.toml");
    let manifest = relative(root, &path);
    let fail = |message: String| format!("packages: {manifest}: {message}");
    let text = fs::read_to_string(&path).map_err(|e| fail(format!("read: {e}")))?;
    let document = toml_edit::Document::parse(text).map_err(|e| fail(format!("parse: {e}")))?;
    let table = document.as_table();
    if let Some((key, _)) = table.iter().find(|(key, _)| !FIELDS.contains(key)) {
        return Err(fail(format!(
            "unknown key `{key}` (a manifest has {})",
            FIELDS.join(", ")
        )));
    }
    let required = |field: &str| {
        string(table, field, &fail)?.ok_or_else(|| fail(format!("`{field}` is missing")))
    };
    let name = required("name")?;
    if !valid_name(&name) {
        return Err(fail(format!(
            "`{name}`: a package's name is lower-case words joined by `_`"
        )));
    }
    if dir.file_name().and_then(|n| n.to_str()) != Some(name.as_str()) {
        return Err(fail(format!(
            "the package `{name}` is in a directory of another name"
        )));
    }
    let library = match (
        string(table, "library", &fail)?,
        string(table, "negotiate", &fail)?,
    ) {
        (Some(library), Some(negotiate)) => Some((library, negotiate)),
        (None, None) => None,
        _ => {
            return Err(fail(
                "a package with code names both its `library` and its `negotiate` symbol".into(),
            ));
        }
    };
    let imports = strings(table, "import", &fail)?;
    let exports = strings(table, "export", &fail)?;
    let Provided {
        collections,
        demos,
        series,
        fields,
        references,
    } = read_provides(table, dir, &imports, &fail)?;
    let notices = read_notices(table, dir, &fail)?;
    let credit = string(table, "credit-text", &fail)?;
    let description = string(table, "description-text", &fail)?;
    let field = string(table, "field", &fail)?;
    // What it requires: optional, each one the lab knows.
    let requires = strings_or_empty(table, "requires", &fail)?;
    if let Some(r) = requires
        .iter()
        .find(|r| !REQUIREMENTS.contains(&r.as_str()))
    {
        return Err(fail(format!(
            "`requires` names `{r}`; the lab knows {}",
            REQUIREMENTS.join(", ")
        )));
    }
    let dependencies = read_dependencies(table, (&name, &imports), &fail)?;
    let optional_imports = read_optional_imports(table, (&name, &imports, &dependencies), &fail)?;
    let waits_on = strings_or_empty(table, "waits-on", &fail)?;
    let cooked_without = strings_or_empty(table, "cooked-without", &fail)?;
    let package = Package {
        author: required("author")?,
        contact: string(table, "contact", &fail)?,
        license: required("license")?,
        cooked_from: string(table, "cooked-from", &fail)?,
        name,
        dir: dir.to_path_buf(),
        manifest,
        imports,
        exports,
        library,
        collections,
        demos,
        series,
        fields,
        field,
        notices,
        credit,
        description,
        requires,
        dependencies,
        optional_imports,
        waits_on,
        cooked_without,
    };
    Ok((package, references))
}

/// Checks that the package in `dir` is a narration package of `narrated` and no more, before it is installed
/// (src/install.rs): named `<narrated>_narration`, with no code, importing only `narrated`, providing demos `for`
/// it and their files, each inside the package: no shaders, no overrides, nothing exported.
pub fn check_narration(dir: &Path, narrated: &str) -> Result<(), String> {
    let (package, _) = read(dir.parent().unwrap_or(dir), dir)?;
    let fail = |m: String| Err(format!("packages: {}: {m}", package.manifest));
    if package.name != format!("{narrated}_narration") {
        return fail(format!(
            "`{}` is not `{narrated}`'s narration package",
            package.name
        ));
    }
    if package.library.is_some() {
        return fail("a narration package has no code (`library`)".into());
    }
    if package.imports != [narrated] || !package.exports.is_empty() {
        return fail(format!(
            "a narration package imports only `{narrated}` and exports nothing"
        ));
    }
    let narrates = |d: &Demo| d.narrates.as_deref() == Some(narrated);
    if package.demos.is_empty() || !package.demos.iter().all(narrates) {
        return fail(format!(
            "a narration package's demos are each `for = \"{narrated}\"`"
        ));
    }
    let provides_more = !(package.series.is_empty()
        && package.fields.is_empty()
        && package.requires.is_empty()
        && package.dependencies.is_empty()
        && package.optional_imports.is_empty());
    if provides_more {
        return fail("a narration package provides only demos and their files".into());
    }
    for collection in &package.collections {
        check_narration_collection(dir, collection).or_else(fail)?;
    }
    Ok(())
}

/// A narration package's collection: inside it, of `file` resources inside it, overriding nothing, and no shaders.
fn check_narration_collection(dir: &Path, collection: &Path) -> Result<(), String> {
    let inside = |p: &Path| {
        p.strip_prefix(dir)
            .ok()
            .and_then(|r| r.to_str())
            .is_some_and(|r| crate::archive::safe_path(&r.replace('\\', "/")).is_ok())
    };
    if !inside(collection) {
        return Err(format!("{} is outside the package", collection.display()));
    }
    let text = fs::read_to_string(collection).map_err(|e| e.to_string())?;
    let document = toml_edit::Document::parse(text).map_err(|e| e.to_string())?;
    if document.contains_key("shader") {
        return Err("a narration package has no shaders".into());
    }
    let resources = document
        .get("resource")
        .and_then(|r| r.as_array_of_tables());
    for resource in resources.into_iter().flatten() {
        let file = resource.get("file").and_then(|f| f.as_str()).unwrap_or("");
        let plain = resource.get("kind").and_then(|k| k.as_str()) == Some("file")
            && !resource.contains_key("override")
            && crate::archive::safe_path(file).is_ok();
        if !plain {
            return Err(format!(
                "`{file}`: a narration package's resources are files inside it, overriding nothing"
            ));
        }
    }
    Ok(())
}

/// What a manifest provides: its resource collections, demos, series, and fields, and each demo's timeline and
/// audio as written.
struct Provided {
    collections: Vec<PathBuf>,
    demos: Vec<Demo>,
    series: Vec<Series>,
    fields: Vec<Field>,
    references: Vec<(String, String)>,
}

/// A manifest's `[[provides]]`: its resource collections, demos, and series, and each demo's timeline and audio
/// as written (resolved once every package is read).
fn read_provides(
    table: &toml_edit::Table,
    dir: &Path,
    imports: &[String],
    fail: &dyn Fn(String) -> String,
) -> Result<Provided, String> {
    let mut collections = Vec::new();
    let mut demos = Vec::new();
    let mut series = Vec::new();
    let mut fields = Vec::new();
    let mut references = Vec::new();
    let provides = match table.get("provides") {
        None => Vec::new(),
        Some(item) => item
            .as_array_of_tables()
            .ok_or_else(|| fail("`provides` is a list of `[[provides]]` tables".into()))?
            .iter()
            .collect(),
    };
    for entry in provides {
        let kind = string(entry, "type", fail)?.ok_or_else(|| {
            fail(
                "a `[[provides]]` needs `type`, \"resource\", \"demo\", \"series\", or \"field\""
                    .into(),
            )
        })?;
        let allowed: &[&str] = match kind.as_str() {
            "resource" => &["type", "path"],
            "demo" => &[
                "type", "key", "title", "edition", "timeline", "audio", "for",
            ],
            "series" => &["type", "key", "title", "summary", "parts"],
            "field" => fields::FIELD_KEYS,
            other => {
                return Err(fail(format!(
                    "unknown type `{other}` (a package provides \"resource\", \"demo\", \"series\", or \"field\")"
                )));
            }
        };
        if let Some((key, _)) = entry.iter().find(|(key, _)| !allowed.contains(key)) {
            return Err(fail(format!(
                "a {kind} has no field `{key}` (it has {})",
                allowed.join(", ")
            )));
        }
        let field = |name: &str| {
            string(entry, name, fail)?
                .ok_or_else(|| fail(format!("a {kind} needs `{name}`, a string")))
        };
        if kind == "resource" {
            let file = field("path")?;
            let target = dir.join(&file);
            // Names only, so the path is the collection's one place in the package (no `/`, `.`, or `..` first).
            let mut plain = Path::new(&file).components();
            if !plain.all(|c| matches!(c, std::path::Component::Normal(_))) || !target.is_file() {
                return Err(fail(format!(
                    "resource `{file}`: no such file (a path inside the package, without `.` or `..`)"
                )));
            }
            collections.push(target);
        } else if kind == "series" {
            series.push(read_series(entry, (imports, &series), fail)?);
        } else if kind == "field" {
            fields.push(fields::read_field(entry, &fields, fail)?);
        } else {
            let key = field("key")?;
            if !valid_demo_key(&key) || demos.iter().any(|d: &Demo| d.key == key) {
                return Err(fail(format!(
                    "demo `{key}`: a key is letters, digits, `-` and `_`, unique in its package"
                )));
            }
            let narrates = string(entry, "for", fail)?;
            if let Some(target) = narrates.as_ref().filter(|t| !imports.contains(t)) {
                return Err(fail(format!(
                    "demo `{key}`: `for` names `{target}`, which is not one of its imports"
                )));
            }
            references.push((field("timeline")?, field("audio")?));
            demos.push(Demo {
                key,
                title: field("title")?,
                timeline: String::new(),
                audio: String::new(),
                narrates,
            });
        }
    }
    Ok(Provided {
        collections,
        demos,
        series,
        fields,
        references,
    })
}

/// A `[[provides]]` series: its key (unique among `series`), its title and summary by language, and its parts,
/// each a package `imports` lists, once.
fn read_series(
    entry: &toml_edit::Table,
    (imports, series): (&[String], &[Series]),
    fail: &dyn Fn(String) -> String,
) -> Result<Series, String> {
    let field = |name: &str| {
        string(entry, name, fail)?.ok_or_else(|| fail(format!("a series needs `{name}`, a string")))
    };
    let key = field("key")?;
    if !valid_demo_key(&key) || series.iter().any(|s| s.key == key) {
        return Err(fail(format!(
            "series `{key}`: a key is letters, digits, `-` and `_`, unique in its package"
        )));
    }
    let parts = strings(entry, "parts", fail)?;
    if parts.is_empty() {
        return Err(fail(format!(
            "series `{key}`: `parts` lists its parts' packages, in order"
        )));
    }
    for (i, part) in parts.iter().enumerate() {
        if !imports.contains(part) || parts[..i].contains(part) {
            return Err(fail(format!(
                "series `{key}`: part `{part}` is a package `import` lists, once"
            )));
        }
    }
    Ok(Series {
        key,
        title: by_language(entry, "title", fail)?,
        summary: by_language(entry, "summary", fail)?,
        parts,
    })
}

/// Checks a package a manifest lists as a `kind` (dependency, optional import): a package's name, not the
/// manifest's own `name`, and not `repeated`.
fn check_listed(
    kind: &str,
    listed: &str,
    (name, repeated): (&str, bool),
    fail: &dyn Fn(String) -> String,
) -> Result<(), String> {
    if !valid_name(listed) || listed == name || repeated {
        return Err(fail(format!(
            "{kind} `{listed}`: a package's name, once, not its own"
        )));
    }
    Ok(())
}

/// A manifest's `[[dependency]]`s: each a package's name, once, neither the package itself nor one it imports,
/// and, if given, an `https` address.
fn read_dependencies(
    table: &toml_edit::Table,
    (name, imports): (&str, &[String]),
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<Dependency>, String> {
    let listed = match table.get("dependency") {
        None => Vec::new(),
        Some(item) => item
            .as_array_of_tables()
            .ok_or_else(|| fail("`dependency` is a list of `[[dependency]]` tables".into()))?
            .iter()
            .collect(),
    };
    let mut dependencies: Vec<Dependency> = Vec::new();
    for entry in listed {
        if let Some((key, _)) = entry.iter().find(|(key, _)| !["name", "url"].contains(key)) {
            return Err(fail(format!(
                "a dependency has no field `{key}` (it has name, url)"
            )));
        }
        let dependency = string(entry, "name", fail)?
            .ok_or_else(|| fail("a `[[dependency]]` needs `name`, a package's name".into()))?;
        let repeated = dependencies.iter().any(|d| d.name == dependency);
        check_listed("dependency", &dependency, (name, repeated), fail)?;
        if imports.contains(&dependency) {
            return Err(fail(format!(
                "dependency `{dependency}` is also an import (an import is required)"
            )));
        }
        let url = string(entry, "url", fail)?;
        if let Some(url) = url.as_ref().filter(|u| !u.starts_with("https://")) {
            return Err(fail(format!(
                "dependency `{dependency}`: `url` `{url}` is not an https address"
            )));
        }
        dependencies.push(Dependency {
            name: dependency,
            url,
            available: false,
        });
    }
    Ok(dependencies)
}

/// A manifest's `optional-import`: each a package's name, once, neither the package itself nor one it imports or
/// depends on.
fn read_optional_imports(
    table: &toml_edit::Table,
    (name, imports, dependencies): (&str, &[String], &[Dependency]),
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<Dependency>, String> {
    let listed = strings_or_empty(table, "optional-import", fail)?;
    for (i, optional) in listed.iter().enumerate() {
        let repeated = listed[..i].contains(optional);
        check_listed("optional import", optional, (name, repeated), fail)?;
        let depends = dependencies.iter().any(|d| &d.name == optional);
        if imports.contains(optional) || depends {
            return Err(fail(format!(
                "optional import `{optional}` is also an import or a dependency"
            )));
        }
        // Each is a binding of a Lamlet collection's `render_lab_imports` (an identifier that starts with a lowercase
        // letter), beside its function `key`.
        let binding = crate::pipeline::lamlet::camel(optional);
        let clash = listed[..i]
            .iter()
            .any(|other| crate::pipeline::lamlet::camel(other) == binding);
        if !binding.starts_with(|c: char| c.is_ascii_lowercase()) || binding == "key" || clash {
            return Err(fail(format!(
                "optional import `{optional}`: its Lamlet binding `{binding}` starts with a digit or is taken (by `key` or another optional import)"
            )));
        }
    }
    Ok(listed
        .into_iter()
        .map(|name| Dependency {
            name,
            url: None,
            available: false,
        })
        .collect())
}

/// A manifest's `[[notice]]`s: each its text key and its license's file (inside the package).
fn read_notices(
    table: &toml_edit::Table,
    dir: &Path,
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<Notice>, String> {
    let mut notices = Vec::new();
    let listed = match table.get("notice") {
        None => Vec::new(),
        Some(item) => item
            .as_array_of_tables()
            .ok_or_else(|| fail("`notice` is a list of `[[notice]]` tables".into()))?
            .iter()
            .collect(),
    };
    for entry in listed {
        if let Some((key, _)) = entry
            .iter()
            .find(|(key, _)| !["notice-text", "license"].contains(key))
        {
            return Err(fail(format!(
                "a notice has no field `{key}` (it has notice-text, license)"
            )));
        }
        let text = string(entry, "notice-text", fail)?
            .ok_or_else(|| fail("a `[[notice]]` needs `notice-text`, a text key".into()))?;
        let license = string(entry, "license", fail)?;
        if let Some(file) = &license
            && (Path::new(file).is_absolute() || file.contains("..") || !dir.join(file).is_file())
        {
            return Err(fail(format!(
                "notice license `{file}`: no such file (a path inside the package)"
            )));
        }
        notices.push(Notice { text, license });
    }
    Ok(notices)
}

/// The directory of the running binary (for a test, of the binary it tests),
/// where the Cargo build puts the packages' libraries.
pub fn bin_dir() -> PathBuf {
    let exe = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    binaries_dir(&exe)
}

/// The binaries' directory (`target/<profile>/`) for a binary in `exe`: a
/// test runs from `build/<package>/<hash>/out/` below it (Cargo's layout),
/// any other binary from it.
fn binaries_dir(exe: &Path) -> PathBuf {
    let named =
        |dir: Option<&Path>, name: &str| dir.and_then(Path::file_name).is_some_and(|n| n == name);
    let mut up = exe.ancestors();
    if named(Some(exe), "out") && named(up.nth(3), "build") {
        return up.next().unwrap_or(exe).to_path_buf();
    }
    exe.to_path_buf()
}

/// Where `package`'s library `name` is: in its `lib/` (a built package),
/// else beside the binary (where the Cargo build puts it).
pub fn library_path(package: &Package, name: &str) -> PathBuf {
    let file = libloading::library_filename(name);
    let own = package.dir.join("lib").join(&file);
    if own.is_file() {
        own
    } else {
        bin_dir().join(file)
    }
}

/// What opening a package's library gave (src/plugin.rs): the opened library and the missing dependencies it does
/// without; the dependencies it waits for (or the import that waits); or why it was refused.
pub enum Status<T> {
    Active { opened: T, unavailable: Vec<String> },
    Wait(Vec<Missing>),
    Refused(String),
}

impl<T> Status<T> {
    /// The opened library, when it is active.
    pub fn active(&self) -> Option<&T> {
        match self {
            Status::Active { opened, .. } => Some(opened),
            _ => None,
        }
    }

    /// Why it is not active, in English: what it waits for, or why it was refused.
    pub fn problem(&self) -> Option<String> {
        match self {
            Status::Active { .. } => None,
            Status::Wait(missing) => Some(format!("waits: {}", Missing::describe_all(missing))),
            Status::Refused(error) => Some(error.clone()),
        }
    }
}

/// Opens the libraries of `packages` (in their order, imports first) with
/// `open`, each given the opened libraries of its imports and available
/// optional imports (those that have one), and its optional imports whose
/// library waits or was refused (unavailable to it). A package whose imported
/// library was refused is refused too, with the reason down the chain, and
/// one whose imported library waits waits on it.
pub fn load_all<'a, T>(
    packages: &'a [Package],
    mut open: impl FnMut(&'a Package, &[(&'a str, &T)], &[&'a str]) -> Status<T>,
) -> Vec<(&'a Package, Status<T>)> {
    let mut loaded: Vec<(&'a Package, Status<T>)> = Vec::new();
    for package in packages.iter().filter(|p| p.library.is_some()) {
        let result = {
            let mut imports: Vec<(&'a str, &T)> = Vec::new();
            let mut blocked = None;
            for name in &package.imports {
                // An import without a library has no handle to give.
                let Some((import, result)) = loaded.iter().find(|(p, _)| &p.name == name) else {
                    continue;
                };
                match result {
                    Status::Active { opened, .. } => imports.push((import.name.as_str(), opened)),
                    Status::Wait(_) => {
                        blocked = Some(Status::Wait(vec![Missing {
                            name: name.clone(),
                            why: Why::Waiting,
                        }]));
                        break;
                    }
                    Status::Refused(e) => {
                        blocked = Some(Status::Refused(format!(
                            "packages: {}: imports `{name}`, whose library was not loaded: {e}",
                            package.manifest
                        )));
                        break;
                    }
                }
            }
            // An available optional import's library is handed when it is active, and is unavailable otherwise.
            let mut dropped: Vec<&'a str> = Vec::new();
            for optional in package.optional_imports.iter().filter(|o| o.available) {
                let found = loaded.iter().find(|(p, _)| p.name == optional.name);
                match found {
                    Some((import, Status::Active { opened, .. })) => {
                        imports.push((import.name.as_str(), opened))
                    }
                    Some(_) => dropped.push(optional.name.as_str()),
                    None => {}
                }
            }
            match blocked {
                Some(status) => status,
                None => open(package, &imports, &dropped),
            }
        };
        loaded.push((package, result));
    }
    loaded
}

/// What an importer's handle of another package's library points to: that
/// library, and the symbols the importer found in it.
struct Lookup<'a> {
    package: &'a str,
    library: &'static libloading::Library,
    found: RefCell<Vec<String>>,
}

/// `RlPackage::symbol`: `name`'s address in a `Lookup`'s library, or null.
unsafe extern "C" fn lookup(library: *const c_void, name: RlStr) -> *const c_void {
    // SAFETY: `load` passes its `Lookup`s, alive for the negotiation, and the library's UTF-8 name.
    let (lookup, name) = unsafe { (&*(library as *const Lookup), name.as_str()) };
    let Some(name) = name else {
        return std::ptr::null();
    };
    // SAFETY: an address only; the importer checks its signature before it uses it.
    match unsafe { lookup.library.get::<*const c_void>(name.as_bytes()) } {
        Ok(symbol) => {
            lookup.found.borrow_mut().push(name.to_string());
            *symbol
        }
        Err(_) => std::ptr::null(),
    }
}

/// Opens `package`'s library and negotiates with it, handing it the
/// libraries of its `imports` and the names of its unavailable dependencies
/// and optional imports (`dropped`: those whose library is not active), in
/// the manifest's order: the handles it registers, the dependencies it waits
/// for, or why it cannot be used. An active library stays loaded for the rest
/// of the run (its handles are `'static`); any other is closed.
pub fn load(package: &Package, imports: &[(&str, &Handles)], dropped: &[&str]) -> Status<Handles> {
    // In the manifest's order: the dependencies, then the optional imports, each unavailable or dropped.
    let unavailable: Vec<&str> = package
        .dependencies
        .iter()
        .chain(&package.optional_imports)
        .filter(|d| !d.available || dropped.contains(&d.name.as_str()))
        .map(|d| d.name.as_str())
        .collect();
    let Some((name, symbol)) = &package.library else {
        return Status::Active {
            opened: Handles::default(),
            unavailable: unavailable.iter().map(|u| u.to_string()).collect(),
        };
    };
    let path = library_path(package, name);
    let fail = |message: String| {
        Status::Refused(format!(
            "packages: {}: library {}: {message}",
            package.manifest,
            path.display()
        ))
    };
    if !path.is_file() {
        return fail("not built (`cargo build --release` builds the repository's packages, and the next launch puts them in their built packages; a local package's Cargo.toml says how to build it)".into());
    }
    // SAFETY: a package's library is Render Lab code that links this lab; its
    // initialisers do nothing else.
    let library = match unsafe { libloading::Library::new(&path) } {
        Ok(library) => library,
        Err(e) => return fail(format!("{e} (rebuild it against this lab)")),
    };
    // SAFETY: the manifest names the function's symbol; its type is the negotiation's.
    let negotiate: NegotiateFn = match unsafe { library.get::<NegotiateFn>(symbol.as_bytes()) } {
        Ok(f) => *f,
        Err(e) => return fail(format!("no negotiation function `{symbol}`: {e}")),
    };
    let lookups: Vec<Lookup> = imports
        .iter()
        .filter_map(|(package, handles)| {
            Some(Lookup {
                package,
                library: handles.library?,
                found: RefCell::default(),
            })
        })
        .collect();
    let handed: Vec<RlPackage> = lookups
        .iter()
        .map(|l| RlPackage {
            name: RlStr::borrowed(l.package),
            library: l as *const Lookup as *const c_void,
            symbol: lookup,
        })
        .collect();
    // SAFETY: as above; the handles point to `lookups`, alive for the call.
    let answer = unsafe { plugin::negotiate(negotiate, &handed, &unavailable) };
    let (mut handles, unavailable) = match answer {
        Ok(Negotiated::Active(handles, unavailable)) => (handles, unavailable),
        Ok(Negotiated::Wait(names)) => {
            let missing = names.into_iter().map(|name| Missing {
                name,
                why: Why::Required,
            });
            return Status::Wait(missing.collect());
        }
        Err(e) => return fail(format!("negotiation `{symbol}`: {e}")),
    };
    // Only an active library stays loaded: its handles are `'static`.
    handles.library = Some(&*Box::leak(Box::new(library)));
    handles.resolved = lookups
        .into_iter()
        .flat_map(|l| {
            let package = l.package.to_string();
            l.found
                .take()
                .into_iter()
                .map(move |s| (package.clone(), s))
        })
        .collect();
    Status::Active {
        opened: handles,
        unavailable,
    }
}

/// The full key a reference in `package`'s content names: its own key, or a
/// key an imported package (one of `imported`) exports. An optional import's
/// keys are named only from a Lamlet collection (`resolve_optional`).
pub fn resolve(package: &Package, imported: &[Package], reference: &str) -> Result<String, String> {
    resolve_in(package, imported, reference, None)
}

/// `resolve`, also naming a key of an available optional import: a Lamlet collection's references (the collection
/// reader keeps a TOML collection's to `resolve`'s, src/pipeline/mod.rs).
pub fn resolve_optional(
    package: &Package,
    imported: &[Package],
    reference: &str,
) -> Result<String, String> {
    resolve_in(
        package,
        imported,
        reference,
        Some(&package.optional_imports),
    )
}

/// `resolve_optional` with the optional imports' availability `optional` (one choice a Lamlet collection is
/// evaluated with) in place of the package's.
pub fn resolve_with(
    package: &Package,
    optional: &[Dependency],
    imported: &[Package],
    reference: &str,
) -> Result<String, String> {
    resolve_in(package, imported, reference, Some(optional))
}

/// `resolve`; with `optional`, also naming the keys of those of its optional imports that are available.
fn resolve_in(
    package: &Package,
    imported: &[Package],
    reference: &str,
    optional: Option<&[Dependency]>,
) -> Result<String, String> {
    let Some((name, key)) = reference.split_once('.') else {
        return Ok(format!("{}.{reference}", package.name));
    };
    if name == package.name {
        return Ok(reference.to_string());
    }
    let listed = package.optional_imports.iter().any(|o| o.name == name);
    if !package.imports.iter().any(|i| i == name) {
        // An optional import's keys are named only while it is available.
        let availability = optional.and_then(|o| o.iter().find(|o| o.name == name));
        match (listed, optional.is_some()) {
            (false, _) => {
                return Err(format!(
                    "`{reference}` names the package `{name}`, which `import` does not list"
                ));
            }
            (true, false) => {
                return Err(format!(
                    "`{reference}` names the optional import `{name}`: only a Lamlet collection names its keys"
                ));
            }
            (true, true) if !availability.is_some_and(|o| o.available) => {
                return Err(format!(
                    "`{reference}` names the optional import `{name}`, which is not available (name it only where a Lamlet collection has it as `some`)"
                ));
            }
            (true, true) => {}
        }
    }
    let other = imported
        .iter()
        .find(|m| m.name == name)
        .ok_or_else(|| format!("`{reference}`: no package `{name}`"))?;
    if !other.exports.iter().any(|e| e == key) {
        return Err(format!(
            "`{reference}`: the package `{name}` does not export `{key}` ({})",
            other.manifest
        ));
    }
    Ok(reference.to_string())
}

#[cfg(all(test, unix))]
mod library_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// A packages directory of `(name, manifest)` under the system's temporary directory.
    pub(super) fn directory(test: &str, packages: &[(&str, &str)]) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("render-lab-packages-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (name, manifest) in packages {
            fs::create_dir_all(dir.join(name)).unwrap();
            fs::write(dir.join(name).join("manifest.toml"), manifest).unwrap();
        }
        dir
    }

    /// The error of the one package `scan` refused in `dir`.
    pub(super) fn refusal(dir: &Path) -> String {
        let scan = scan(dir, dir).unwrap();
        assert_eq!(scan.refused.len(), 1, "{:?}", scan.refused);
        scan.refused[0].1.clone()
    }

    pub(super) fn manifest(name: &str, import: &str, export: &str) -> String {
        format!(
            "name = \"{name}\"\nauthor = \"a\"\nlicense = \"MIT\"\nimport = [{import}]\nexport = [{export}]\n"
        )
    }

    #[test]
    fn imports_come_first() {
        let dir = directory(
            "order",
            &[
                ("a", &manifest("a", "\"b\"", "")),
                ("b", &manifest("b", "", "\"x/y\"")),
            ],
        );
        let packages = scan(&dir, &dir).unwrap().active;
        assert_eq!(
            packages.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert_eq!(resolve(&packages[1], &packages, "b.x/y").unwrap(), "b.x/y");
        assert_eq!(
            resolve(&packages[1], &packages, "own/key").unwrap(),
            "a.own/key"
        );
        assert!(
            resolve(&packages[1], &packages, "b.hidden")
                .unwrap_err()
                .contains("does not export")
        );
        assert!(
            resolve(&packages[0], &packages, "a.key")
                .unwrap_err()
                .contains("does not list")
        );
    }

    #[test]
    fn a_refused_import_refuses_its_importers() {
        let library = "library = \"x\"\nnegotiate = \"x_negotiate\"\n";
        let dir = directory(
            "load-order",
            &[
                ("a", &(manifest("a", "\"b\", \"c\"", "") + library)),
                ("b", &(manifest("b", "\"d\"", "") + library)),
                ("c", &manifest("c", "", "")),
                ("d", &(manifest("d", "", "") + library)),
                ("e", &(manifest("e", "\"c\"", "") + library)),
            ],
        );
        let packages = scan(&dir, &dir).unwrap().active;
        // `d` fails to open; every library is opened after its imports', with theirs.
        let mut opened = Vec::new();
        let loaded = load_all(&packages, |p, imports: &[(&str, &String)], _| {
            opened.push(p.name.clone());
            if p.name == "d" {
                return Status::Refused("d: broken".into());
            }
            let names: Vec<&str> = imports.iter().map(|(n, _)| *n).collect();
            Status::Active {
                opened: format!("{}({})", p.name, names.join(",")),
                unavailable: Vec::new(),
            }
        });
        assert_eq!(opened, ["d", "e"]);
        let result = |name: &str| {
            let status = &loaded.iter().find(|(p, _)| p.name == name).unwrap().1;
            status
                .active()
                .cloned()
                .ok_or_else(|| status.problem().unwrap())
        };
        assert_eq!(result("e").unwrap(), "e()");
        let b = result("b").unwrap_err();
        assert!(b.contains("imports `d`, whose library was not loaded: d: broken"));
        let a = result("a").unwrap_err();
        assert!(a.contains("imports `b`, whose library was not loaded") && a.contains("d: broken"));
        assert!(!loaded.iter().any(|(p, _)| p.name == "c"));
        // A library that waits makes its importers wait on it, unopened.
        let loaded = load_all(&packages, |p, _: &[(&str, &())], _| {
            if p.name == "d" {
                return Status::Wait(Vec::new());
            }
            Status::Active {
                opened: (),
                unavailable: Vec::new(),
            }
        });
        let b = &loaded.iter().find(|(p, _)| p.name == "b").unwrap().1;
        assert!(matches!(b, Status::Wait(m) if m[0].name == "d" && m[0].why == Why::Waiting));
    }

    #[test]
    fn an_optional_import_is_handed_only_while_its_library_is_active() {
        let library = "library = \"x\"\nnegotiate = \"x_negotiate\"\n";
        let optional = "optional-import = [\"b\", \"c\", \"z\"]\n";
        let dir = directory(
            "optional-load",
            &[
                ("a", &(manifest("a", "", "") + optional + library)),
                ("b", &(manifest("b", "", "") + library)),
                ("c", &(manifest("c", "", "") + library)),
            ],
        );
        let packages = scan(&dir, &dir).unwrap().active;
        // `b`'s library is refused: `a` loads, `c` handed and `b` dropped (`z` is not installed, so neither).
        let mut seen = Vec::new();
        let loaded = load_all(&packages, |p, imports: &[(&str, &())], dropped| {
            if p.name == "b" {
                return Status::Refused("b: broken".into());
            }
            if p.name == "a" {
                let names: Vec<&str> = imports.iter().map(|(n, _)| *n).collect();
                seen.push((names, dropped.to_vec()));
            }
            Status::Active {
                opened: (),
                unavailable: Vec::new(),
            }
        });
        assert_eq!(seen, [(vec!["c"], vec!["b"])]);
        let a = &loaded.iter().find(|(p, _)| p.name == "a").unwrap();
        assert!(a.1.active().is_some());
        assert_eq!(a.0.unavailable().collect::<Vec<_>>(), ["z"]);
    }

    #[test]
    fn series_lists_imported_parts() {
        let series = "[[provides]]\ntype = \"series\"\nkey = \"s\"\ntitle = { en = \"S\", zh-CN = \"甲\" }\nsummary = { en = \"Two parts.\" }\nparts = [\"b\", \"c\"]\n";
        let a = manifest("a", "\"b\", \"c\"", "") + series;
        let dir = directory(
            "series",
            &[
                ("a", &a),
                ("b", &manifest("b", "", "")),
                ("c", &manifest("c", "", "")),
            ],
        );
        let packages = scan(&dir, &dir).unwrap().active;
        let s = &packages.iter().find(|p| p.name == "a").unwrap().series[0];
        assert_eq!(s.parts, ["b", "c"]);
        assert_eq!(
            (s.title_in("zh-CN"), s.title_in("fr"), s.summary_in("zh-CN")),
            ("甲", "S", "Two parts.")
        );
        let unimported = manifest("a", "\"b\"", "") + series;
        let dir = directory(
            "series-unimported",
            &[
                ("a", &unimported),
                ("b", &manifest("b", "", "")),
                ("c", &manifest("c", "", "")),
            ],
        );
        assert!(refusal(&dir).contains("part `c`"));
    }

    #[test]
    fn a_demo_narrates_an_imported_package() {
        let demo = "[[provides]]\ntype = \"demo\"\nkey = \"video\"\ntitle = \"V\"\ntimeline = \"timeline/en\"\naudio = \"narration/en\"\nfor = \"b\"\n";
        let narration = manifest("b_narration", "\"b\"", "") + demo;
        let dir = directory(
            "narrates",
            &[("b_narration", &narration), ("b", &manifest("b", "", ""))],
        );
        let packages = scan(&dir, &dir).unwrap().active;
        let d = &packages
            .iter()
            .find(|p| p.name == "b_narration")
            .unwrap()
            .demos[0];
        assert_eq!(
            (d.narrates.as_deref(), d.timeline.as_str()),
            (Some("b"), "b_narration.timeline/en")
        );
        let unimported = manifest("b_narration", "", "") + demo;
        let dir = directory(
            "narrates-unimported",
            &[("b_narration", &unimported), ("b", &manifest("b", "", ""))],
        );
        assert!(refusal(&dir).contains("`for` names `b`"));
    }

    #[test]
    fn only_a_plain_narration_package_is_installed() {
        let demo = "[[provides]]\ntype = \"resource\"\npath = \"resources.toml\"\n\n[[provides]]\ntype = \"demo\"\nkey = \"video\"\ntitle = \"V\"\ntimeline = \"timeline/en\"\naudio = \"narration/en\"\nfor = \"b\"\n";
        let file = "[[resource]]\nid = \"timeline/en\"\nkind = \"file\"\nfile = \"build/t.json\"\nlicense = \"MIT\"\n";
        let check = |test: &str, manifest: String, resources: &str| {
            let dir = directory(test, &[("b_narration", &manifest)]);
            fs::write(dir.join("b_narration/resources.toml"), resources).unwrap();
            check_narration(&dir.join("b_narration"), "b")
        };
        let plain = manifest("b_narration", "\"b\"", "") + demo;
        assert_eq!(check("plain", plain.clone(), file), Ok(()));
        let code = plain.replace(
            "export = []",
            "export = []\nlibrary = \"x\"\nnegotiate = \"x_negotiate\"",
        );
        assert!(check("code", code, file).unwrap_err().contains("no code"));
        let shader = format!("{file}\n[[shader]]\nid = \"s\"\n");
        assert!(
            check("shader", plain.clone(), &shader)
                .unwrap_err()
                .contains("no shaders")
        );
        let overrides = format!("{file}override = \"b.timeline/en\"\n");
        assert!(
            check("override", plain.clone(), &overrides)
                .unwrap_err()
                .contains("overriding nothing")
        );
        let outside = file.replace("build/t.json", "../../etc/passwd");
        assert!(
            check("outside", plain, &outside)
                .unwrap_err()
                .contains("inside it")
        );
        let other = manifest("b_narration", "\"b\"", "") + &demo.replace("for = \"b\"", "");
        assert!(
            check("other", other, file)
                .unwrap_err()
                .contains("each `for")
        );
    }

    #[test]
    fn binaries_dir_of_a_test_and_a_binary() {
        let release = Path::new("/w/target/release");
        assert_eq!(binaries_dir(release), release);
        let out = release.join("build/render-lab-core/bf11dd145b9d9a73/out");
        assert_eq!(binaries_dir(&out), release);
        // An `out` folder elsewhere is a binary's own.
        assert_eq!(binaries_dir(Path::new("/w/out")), Path::new("/w/out"));
    }

    #[test]
    fn name_matches_directory() {
        let dir = directory("name", &[("a", &manifest("b", "", ""))]);
        assert!(refusal(&dir).contains("directory of another name"));
    }
}
