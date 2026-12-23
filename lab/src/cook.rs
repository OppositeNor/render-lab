//! The build of the packages: every source package (packages/ in a source
//! checkout) is built into the folder the loader reads, `packages/` beside
//! the binary (src/resources.rs, `packages_dir`). A built package is a
//! package like its source, self-contained:
//!
//! - `manifest.toml`: the source's, with one collection, and `cooked-from`,
//!   the source package it was built from;
//! - `resources.toml`: every resource with its output (`file`), its source
//!   (for messages), and its `stamp` (src/pipeline: what the output is made
//!   from), and the shaders;
//! - the outputs: a `file` resource at its path in the package (linked to its
//!   source, or copied), a processed one at `cooked/<key>.bin`;
//! - `lib/`: its library, from where the Cargo build put it (beside the binary);
//! - its notices' license files, at their paths in the package.
//!
//! The build is incremental: an output whose stamp has not changed is kept,
//! so running it on every launch from a checkout costs a look at each
//! source's size and time. A built package that was not built from this
//! checkout (one shared with the lab, with no `cooked-from` of this
//! checkout's) is never touched.

use crate::packages::{self, Package};
use crate::pipeline::{self, Declaration, Form};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

/// What one build did.
#[derive(Default)]
pub struct Report {
    /// Outputs made, by full key.
    pub produced: Vec<String>,
    /// Outputs kept.
    pub kept: usize,
    /// Libraries linked into their packages.
    pub libraries: Vec<String>,
    /// Files and packages removed (no source names them any more).
    pub removed: Vec<PathBuf>,
    /// Source packages that wait, each with what it misses: each built as its manifest alone.
    pub waiting: Vec<(String, Vec<packages::Missing>)>,
    /// Source packages refused, by name, with why: none is built.
    pub refused: Vec<(String, String)>,
}

/// A TOML basic string.
fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => write!(out, "\\u{:04X}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn list(items: &[String]) -> String {
    format!(
        "[{}]",
        items
            .iter()
            .map(|s| quote(s))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Writes `text` to `path` so that a reader never sees half of it.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let partial = path.with_extension(format!("partial.{}", std::process::id()));
    fs::write(&partial, text)
        .and_then(|_| fs::rename(&partial, path))
        .map_err(|e| format!("packages: write {}: {e}", path.display()))
}

/// The package a built package's manifest says it was built from.
fn cooked_from(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("manifest.toml")).ok()?;
    let document = toml_edit::Document::parse(text).ok()?;
    document.get("cooked-from")?.as_str().map(String::from)
}

/// The stamps and outputs a built collection recorded, by key.
fn previous(dir: &Path) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let Ok(text) = fs::read_to_string(dir.join("resources.toml")) else {
        return out;
    };
    let Ok(document) = toml_edit::Document::parse(text) else {
        return out;
    };
    for table in document
        .get("resource")
        .and_then(|r| r.as_array_of_tables())
        .into_iter()
        .flatten()
    {
        let field = |name: &str| table.get(name).and_then(|v| v.as_str()).map(String::from);
        if let (Some(id), Some(file), Some(stamp)) = (field("id"), field("file"), field("stamp")) {
            out.insert(id, (stamp, file));
        }
    }
    out
}

/// Holds the build's lock while it lives, so two launches do not build at once.
struct Lock(#[allow(dead_code)] crate::platform::lock::FileLock);

fn lock(dir: &Path) -> Result<Lock, String> {
    fs::create_dir_all(dir).map_err(|e| format!("packages: create {}: {e}", dir.display()))?;
    crate::platform::lock::FileLock::exclusive(&dir.join(".build.lock"))
        .map(Lock)
        .map_err(|e| format!("packages: lock {}: {e}", dir.display()))
}

/// Whether `a` and `b` are the same file, or files of the same size and time.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(a), Ok(b)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    if crate::platform::fs::same_file(&a, &b) {
        return true;
    }
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
}

/// A script can be replaced without changing its size or timestamps. Compare distinct files byte for byte.
fn same_script(a: &Path, b: &Path) -> bool {
    let (Ok(source), Ok(output)) = (fs::metadata(a), fs::symlink_metadata(b)) else {
        return false;
    };
    output.is_file()
        && (crate::platform::fs::same_file(&source, &output)
            || (source.len() == output.len()
                && matches!((fs::read(a), fs::read(b)), (Ok(left), Ok(right)) if left == right)))
}

/// Links (or copies) `from` to `to`.
fn link(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("packages: create {}: {e}", dir.display()))?;
    }
    let partial = to.with_extension(format!("partial.{}", std::process::id()));
    if fs::hard_link(from, &partial).is_err() {
        fs::copy(from, &partial).map_err(|e| format!("packages: copy {}: {e}", from.display()))?;
    }
    fs::rename(&partial, to).map_err(|e| format!("packages: write {}: {e}", to.display()))
}

/// Writes `bytes` to `to` (through a partial file), unless it holds them already.
fn write_if_changed(to: &Path, bytes: &[u8]) -> Result<(), String> {
    if fs::read(to).is_ok_and(|held| held == bytes) {
        return Ok(());
    }
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("packages: create {}: {e}", dir.display()))?;
    }
    let partial = to.with_extension(format!("partial.{}", std::process::id()));
    fs::write(&partial, bytes)
        .map_err(|e| format!("packages: write {}: {e}", partial.display()))?;
    fs::rename(&partial, to).map_err(|e| format!("packages: write {}: {e}", to.display()))
}

/// Refuses a resource whose output is where the built package keeps one of its Lamlet collections (or holds it), and
/// a notice license copied there.
fn check_lamlet_paths(package: &Package, sources: &Sources) -> Result<(), String> {
    for (_, local) in &sources.lamlets.files {
        // A notice's license is copied to its own path in the package.
        let mut notices = package.notices.iter().filter_map(|n| n.license.as_ref());
        if let Some(file) = notices.find(|f| Path::new(f) == Path::new(local)) {
            return Err(format!(
                "packages: {}: the notice license {file} is where the built package keeps its Lamlet collection",
                package.manifest
            ));
        }
        for decl in &sources.resources {
            let output = decl.output();
            if output == *local || local.starts_with(&format!("{output}/")) {
                return Err(format!(
                    "resources: {}: `{}` is built at {output}, where the built package keeps its Lamlet collection {local}",
                    decl.manifest, decl.id
                ));
            }
        }
    }
    Ok(())
}

/// Every file under `dir`, relative to it.
fn files(dir: &Path, base: &Path, out: &mut Vec<String>) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, base, out);
        } else {
            out.push(pipeline::relative(base, &path));
        }
    }
}

/// The canonical path of `package`'s source, once `out` is free for its build: empty, or built from it before.
fn claim_output(package: &Package, out: &Path) -> Result<String, String> {
    let source = fs::canonicalize(&package.dir)
        .map_err(|e| format!("packages: {}: {e}", package.dir.display()))?
        .to_string_lossy()
        .into_owned();
    if out.join("manifest.toml").is_file() && cooked_from(out).as_deref() != Some(source.as_str()) {
        return Err(format!(
            "packages: {} was not built from {source} (it came from elsewhere): remove it or rename the source package",
            out.display()
        ));
    }
    Ok(source)
}

/// Writes `key = [..]` with `names` into a manifest or collection, unless there are none.
fn write_names<'a>(out: &mut String, key: &str, names: impl IntoIterator<Item = &'a str>) {
    let names: Vec<String> = names.into_iter().map(String::from).collect();
    if !names.is_empty() {
        writeln!(out, "{key} = {}", list(&names)).unwrap();
    }
}

/// Builds `package` (the source in `package.dir`, after the packages it imports, `imported`) into `out`.
fn build(
    root: &Path,
    package: &Package,
    imported: &[Package],
    out: &Path,
    report: &mut Report,
) -> Result<(), String> {
    let source = claim_output(package, out)?;
    let sources = read_sources(root, package, imported)?;
    let previous = previous(out);
    let mut kept_files: BTreeSet<String> = ["manifest.toml", "resources.toml"]
        .into_iter()
        .map(String::from)
        .collect();
    check_lamlet_paths(package, &sources)?;
    for key in &package.tools {
        let path = packages::tools::file(key);
        if sources
            .resources
            .iter()
            .any(|decl| decl.output().eq_ignore_ascii_case(&path))
        {
            return Err(format!(
                "packages: {}: resource would overwrite {path}",
                package.manifest
            ));
        }
    }
    let collection = built_collection(&sources, (out, &previous), (&mut kept_files, report))?;
    // Its Lamlet collections travel with it, evaluated again where it loads: copies of what the cook evaluated.
    for (bytes, local) in &sources.lamlets.files {
        write_if_changed(&out.join(local), bytes)?;
        kept_files.insert(local.clone());
    }
    // Its library, from the Cargo build.
    if let Some((name, _)) = &package.library {
        let file = libloading::library_filename(name)
            .to_string_lossy()
            .into_owned();
        let built = packages::bin_dir().join(&file);
        let target = out.join("lib").join(&file);
        if built.is_file() && !same_file(&built, &target) {
            link(&built, &target)?;
            report.libraries.push(package.name.clone());
        }
        kept_files.insert(format!("lib/{file}"));
    }
    for key in &package.tools {
        let file = packages::tools::file(key);
        let (from, to) = (package.dir.join(&file), out.join(&file));
        if !same_script(&from, &to) {
            link(&from, &to)?;
        }
        kept_files.insert(file);
    }
    // Its notices' terms travel with it.
    for file in package.notices.iter().filter_map(|n| n.license.as_ref()) {
        let (from, to) = (package.dir.join(file), out.join(file));
        if !same_file(&from, &to) {
            link(&from, &to)?;
        }
        kept_files.insert(file.clone());
    }
    fs::create_dir_all(out).map_err(|e| format!("packages: create {}: {e}", out.display()))?;
    write(&out.join("resources.toml"), &collection)?;
    let manifest = built_manifest(package, &source);
    write(&out.join("manifest.toml"), &manifest)?;
    // What no source names any more, and what an interrupted build left
    // (no other build runs: this one holds the lock).
    let mut present = Vec::new();
    files(out, out, &mut present);
    for file in present {
        if !kept_files.contains(&file) {
            let path = out.join(&file);
            fs::remove_file(&path)
                .map_err(|e| format!("packages: remove {}: {e}", path.display()))?;
            report.removed.push(path);
        }
    }
    Ok(())
}

/// A source package's Lamlet collections: each file's bytes as the cook evaluated them and where its built package
/// keeps them, and the full keys of the resources they list (conditional in the built collection).
#[derive(Default)]
struct Lamlets {
    files: Vec<(Vec<u8>, String)>,
    conditional: BTreeSet<String>,
}

/// What a source package's collections declare: its resources, the shaders of its TOML collections (a Lamlet
/// collection's are evaluated again where it loads), and its Lamlet collections; the ids its TOML collections
/// declare as resources, and what its Lamlet collections declare with each choice of its optional imports.
struct Sources {
    resources: Vec<Declaration>,
    shaders: Vec<pipeline::ShaderDeclaration>,
    lamlets: Lamlets,
    always: BTreeSet<String>,
    choices: Vec<Choice>,
}

/// What a package's Lamlet collections declare with one choice of its optional imports: its resources' ids, and its
/// shaders.
#[derive(Default)]
struct Choice {
    resources: BTreeSet<String>,
    shaders: Vec<pipeline::ShaderDeclaration>,
}

/// Reads `package`'s collections, after the packages it imports, `imported`; a Lamlet one evaluated with the
/// checkout's packages.
fn read_sources(root: &Path, package: &Package, imported: &[Package]) -> Result<Sources, String> {
    let resolve = |reference: &str| packages::resolve_optional(package, imported, reference);
    let mut sources = Sources {
        resources: Vec::new(),
        shaders: Vec::new(),
        lamlets: Lamlets::default(),
        always: BTreeSet::new(),
        choices: Vec::new(),
    };
    for collection in &package.collections {
        let lamlet = pipeline::lamlet::is_lamlet(collection);
        // A Lamlet collection's bytes, read before it is evaluated: the built package keeps what was checked.
        let snapshot = match lamlet {
            true => fs::read(collection)
                .map_err(|e| format!("packages: read {}: {e}", collection.display()))?,
            false => Vec::new(),
        };
        let read = if lamlet {
            let (read, choices) = read_lamlet(root, (package, imported), collection)?;
            // Each collection is evaluated over the same choices, in the same order.
            sources.choices.resize_with(choices.len(), Choice::default);
            for (all, choice) in sources.choices.iter_mut().zip(choices) {
                all.resources.extend(choice.resources);
                all.shaders.extend(choice.shaders);
            }
            read
        } else {
            pipeline::read_collection(
                root,
                &package.dir,
                collection,
                (&package.name, &package.optional_imports),
                Form::Source,
                &resolve,
            )?
        };
        if lamlet {
            let local = format!(
                "collections/{}",
                pipeline::relative(&package.dir, collection)
            );
            sources.lamlets.files.push((snapshot, local));
            sources
                .lamlets
                .conditional
                .extend(read.resources.iter().map(|r| r.id.clone()));
        } else {
            sources
                .always
                .extend(read.resources.iter().map(|r| r.id.clone()));
            sources.shaders.extend(read.shaders);
        }
        for decl in read.resources {
            if let Some(other) = sources.resources.iter().find(|r| r.id == decl.id) {
                return Err(format!(
                    "resources: `{}` is declared by {} and {}",
                    decl.id, other.manifest, decl.manifest
                ));
            }
            sources.resources.push(decl);
        }
    }
    check_declared(package, &sources)?;
    Ok(sources)
}

/// The most optional imports a Lamlet collection is evaluated over (it is evaluated for each choice of them).
const MOST_OPTIONAL: usize = 8;

/// A Lamlet collection's resources over every choice of the optional imports available here (each `some` or
/// `none`), so the built package holds whatever the loader selects with fewer; an id names one resource in all.
/// Also what each choice declares.
fn read_lamlet(
    root: &Path,
    (package, imported): (&Package, &[Package]),
    collection: &Path,
) -> Result<(pipeline::Collection, Vec<Choice>), String> {
    let available: Vec<usize> = (0..package.optional_imports.len())
        .filter(|&i| package.optional_imports[i].available)
        .collect();
    if available.len() > MOST_OPTIONAL {
        return Err(format!(
            "packages: {}: a Lamlet collection is evaluated for at most {MOST_OPTIONAL} available optional imports",
            package.manifest
        ));
    }
    let mut out = pipeline::Collection::default();
    let mut choices = Vec::new();
    // Every choice, all of them first: bit `b` of `choice` keeps the `b`th available one.
    for choice in (0..1usize << available.len()).rev() {
        let mut optional = package.optional_imports.clone();
        for (b, &i) in available.iter().enumerate() {
            optional[i].available = choice & (1 << b) != 0;
        }
        // Its references resolve with this choice's availability, as the loader's do where it has those.
        let resolve =
            |reference: &str| packages::resolve_with(package, &optional, imported, reference);
        let read = pipeline::read_collection(
            root,
            &package.dir,
            collection,
            (&package.name, &optional),
            Form::Source,
            &resolve,
        )?;
        choices.push(Choice {
            resources: read.resources.iter().map(|r| r.id.clone()).collect(),
            shaders: read.shaders,
        });
        for decl in read.resources {
            match out.resources.iter().find(|r| r.id == decl.id) {
                Some(other) if !other.same_as(&decl) => {
                    return Err(format!(
                        "resources: {}: `{}` names another resource when the optional imports differ (an id names one resource)",
                        decl.manifest, decl.id
                    ));
                }
                Some(_) => {}
                None => out.resources.push(decl),
            }
        }
    }
    Ok((out, choices))
}

/// Refuses what the loader would find undeclared with a choice of `package`'s optional imports the cook built for
/// (the loader's choice is always one: `cooked-without`): an export, an own key a demo or a field's icon names, or
/// an own part of a shader.
fn check_declared(package: &Package, sources: &Sources) -> Result<(), String> {
    let own = |key: &str| key.split_once('.').is_some_and(|(p, _)| p == package.name);
    let every = match package.optional_imports.is_empty() {
        true => "",
        false => " with every choice of its optional imports",
    };
    let fail = |what: String| {
        Err(format!(
            "packages: {}: {what}, which it does not declare{every}",
            package.manifest
        ))
    };
    // Without a Lamlet collection, its TOML collections are its one choice.
    let one = [Choice::default()];
    let choices = match sources.choices.is_empty() {
        true => &one[..],
        false => &sources.choices,
    };
    for choice in choices {
        // A demo's timeline and audio and a field's icon are resources; an export or a shader's part may be a shader.
        let resource = |key: &str| sources.always.contains(key) || choice.resources.contains(key);
        let shaders = || sources.shaders.iter().chain(&choice.shaders);
        let declared = |key: &str| resource(key) || shaders().any(|s| s.id == key);
        for key in &package.exports {
            let field = package.fields.iter().any(|f| &f.key == key);
            if !field && !declared(&format!("{}.{key}", package.name)) {
                return fail(format!("exports `{key}`"));
            }
        }
        for demo in &package.demos {
            if let Some(key) = [&demo.timeline, &demo.audio]
                .into_iter()
                .find(|k| own(k) && !resource(k))
            {
                return fail(format!("demo `{}` names `{key}` as a resource", demo.key));
            }
        }
        if let Some(field) = package
            .fields
            .iter()
            .find(|f| own(&f.icon) && !resource(&f.icon))
        {
            return fail(format!(
                "field `{}`'s icon is `{}`, a resource",
                field.key, field.icon
            ));
        }
        for shader in shaders() {
            if let Some(part) = shader.parts.iter().find(|p| own(p) && !declared(p)) {
                return fail(format!("shader `{}` composes `{part}`", shader.id));
            }
        }
    }
    Ok(())
}

/// Each resource produced into `out` (kept when its stamp and output are the last build's), and the built
/// collection that lists them, the shaders, and the Lamlet collections; the files kept.
fn built_collection(
    sources: &Sources,
    (out, previous): (&Path, &BTreeMap<String, (String, String)>),
    (kept_files, report): (&mut BTreeSet<String>, &mut Report),
) -> Result<String, String> {
    let mut collection = String::from(
        "# Built from the package's source collections; rebuilt when they change. Do not edit.\n",
    );
    let files = sources
        .lamlets
        .files
        .iter()
        .map(|(_, local)| local.as_str());
    write_names(&mut collection, "lamlet", files);
    for decl in &sources.resources {
        // A resource is produced again only when its stamp or output changed (or the file is gone); each is listed.
        let output = decl.output();
        let stamp = decl.stamp();
        match &stamp {
            // A tool's output that is not built yet.
            None => {}
            Some(stamp)
                if previous
                    .get(decl.key())
                    .is_some_and(|(s, f)| s == stamp && *f == output)
                    && out.join(&output).exists() =>
            {
                report.kept += 1
            }
            Some(_) => {
                decl.produce(&out.join(&output))?;
                report.produced.push(decl.id.clone());
            }
        }
        if decl.kind.name == "directory" {
            kept_files.extend(decl.files().into_iter().map(|f| format!("{output}/{f}")));
        } else {
            kept_files.insert(output.clone());
        }
        writeln!(
            collection,
            "\n[[resource]]\nid = {}\nkind = {}\nfile = {}\nsource = {}\nlicense = {}",
            quote(decl.key()),
            quote(decl.kind.name),
            quote(&output),
            quote(&decl.source),
            quote(&decl.license)
        )
        .unwrap();
        if let Some(stamp) = &stamp {
            writeln!(collection, "stamp = {}", quote(stamp)).unwrap();
        }
        if decl.built {
            collection.push_str("built = true\n");
        }
        if decl.overridable {
            collection.push_str("overridable = true\n");
        }
        if let Some(target) = &decl.overrides {
            writeln!(collection, "override = {}", quote(target)).unwrap();
        }
        if sources.lamlets.conditional.contains(&decl.id) {
            collection.push_str("conditional = true\n");
        }
    }
    for shader in &sources.shaders {
        let key = shader
            .id
            .split_once('.')
            .map(|(_, k)| k)
            .unwrap_or(&shader.id);
        writeln!(
            collection,
            "\n[[shader]]\nid = {}\nparts = {}",
            quote(key),
            list(&shader.written)
        )
        .unwrap();
    }
    Ok(collection)
}

/// A built manifest's demos, as its source's give them.
fn write_demos(manifest: &mut String, demos: &[packages::Demo]) {
    for demo in demos {
        writeln!(
            manifest,
            "\n[[provides]]\ntype = \"demo\"\nkey = {}\ntitle = {}\ntimeline = {}\naudio = {}",
            quote(&demo.key),
            quote(&demo.title),
            quote(&demo.timeline),
            quote(&demo.audio)
        )
        .unwrap();
        if let Some(narrated) = &demo.narrates {
            writeln!(manifest, "for = {}", quote(narrated)).unwrap();
        }
    }
}

/// A built manifest's top-level keys, as the source's give them, before `cooked-from`.
fn manifest_head(manifest: &mut String, package: &Package) {
    writeln!(
        manifest,
        "id = {}\nname = {}\nauthor = {}",
        quote(&package.name),
        quote(&package.display_name),
        quote(&package.author)
    )
    .unwrap();
    if let Some(contact) = &package.contact {
        writeln!(manifest, "contact = {}", quote(contact)).unwrap();
    }
    let optional = &package.optional_imports;
    let optional_names: Vec<String> = optional.iter().map(|o| o.name.clone()).collect();
    // `[import]` as an inline table: the top-level keys after it come before the first table.
    writeln!(
        manifest,
        "license = {}\nimport = {{ required = {}, optional = {} }}\nexport = {}",
        quote(&package.license),
        list(&package.imports),
        list(&optional_names),
        list(&package.exports)
    )
    .unwrap();
    // Those it was cooked without: its Lamlet collections' resources for them were not built.
    let lamlet = package
        .collections
        .iter()
        .any(|c| pipeline::lamlet::is_lamlet(c));
    let without = optional.iter().filter(|o| lamlet && !o.available);
    write_names(manifest, "cooked-without", without.map(|o| o.name.as_str()));
    if let Some((library, negotiate)) = &package.library {
        writeln!(
            manifest,
            "library = {}\nnegotiate = {}",
            quote(library),
            quote(negotiate)
        )
        .unwrap();
    }
    // Top-level keys before the first table.
    if let Some(credit) = &package.credit {
        writeln!(manifest, "credit-text = {}", quote(credit)).unwrap();
    }
    if let Some(description) = &package.description {
        writeln!(manifest, "description-text = {}", quote(description)).unwrap();
    }
    write_names(
        manifest,
        "requires",
        package.requires.iter().map(String::as_str),
    );
    if let Some(field) = &package.field {
        writeln!(manifest, "field = {}", quote(field)).unwrap();
    }
}

/// The built manifest of a source package that waits: its top-level keys and where it was cooked from, with nothing
/// it provides, so the loader lists it as waiting and mounts none of its content.
fn waiting_manifest(package: &Package, missing: &[packages::Missing], source: &str) -> String {
    let mut manifest = format!(
        "# Built from {source}, which waits on its imports; rebuilt when it changes. Do not edit.\n"
    );
    manifest_head(&mut manifest, package);
    writeln!(manifest, "cooked-from = {}", quote(source)).unwrap();
    // What it missed, so the loader keeps it waiting even where those packages are installed beside it.
    write_names(
        &mut manifest,
        "waits-on",
        missing.iter().map(|m| m.name.as_str()),
    );
    write_dependencies(&mut manifest, package);
    manifest
}

/// A built manifest's `[[dependency]]` tables, as the source's give them.
fn write_dependencies(manifest: &mut String, package: &Package) {
    for dependency in &package.dependencies {
        writeln!(
            manifest,
            "\n[[dependency]]\nname = {}",
            quote(&dependency.name)
        )
        .unwrap();
        if let Some(url) = &dependency.url {
            writeln!(manifest, "url = {}", quote(url)).unwrap();
        }
    }
}

/// The built package's manifest: what the source's says, with where it was cooked from and its one collection.
fn built_manifest(package: &Package, source: &str) -> String {
    let mut manifest = format!("# Built from {source}; rebuilt when it changes. Do not edit.\n");
    manifest_head(&mut manifest, package);
    writeln!(
        manifest,
        "cooked-from = {}\n\n[[provides]]\ntype = \"resource\"\npath = \"resources.toml\"",
        quote(source)
    )
    .unwrap();
    for key in &package.tools {
        writeln!(
            manifest,
            "\n[[provides]]\ntype = \"tool\"\nkey = {}\nruntime = \"python3\"",
            quote(key)
        )
        .unwrap();
    }
    for integration in &package.integrations {
        use packages::integration::Format;
        let (field, values) = match &integration.format {
            Format::Command(words) => ("command", words),
            Format::Json(path) => ("json-path", path),
        };
        writeln!(manifest, "\n[[provides]]\ntype = \"integration\"\nkey = {}\ntitle-text = {}\ntool = {}\n{field} = {}",
            quote(&integration.key), quote(&integration.title), quote(&integration.tool), list(values)).unwrap();
        if let Some(key) = &integration.prompt {
            writeln!(manifest, "prompt-text = {}", quote(key)).unwrap();
        }
    }
    write_demos(&mut manifest, &package.demos);
    for series in &package.series {
        let by_language = |m: &std::collections::BTreeMap<String, String>| {
            format!(
                "{{ {} }}",
                m.iter()
                    .map(|(k, v)| format!("{} = {}", quote(k), quote(v)))
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        };
        writeln!(
            manifest,
            "\n[[provides]]\ntype = \"series\"\nkey = {}\ntitle = {}\nsummary = {}\nparts = {}",
            quote(&series.key),
            by_language(&series.title),
            by_language(&series.summary),
            list(&series.parts)
        )
        .unwrap();
    }
    for field in &package.fields {
        writeln!(
            manifest,
            "\n[[provides]]\ntype = \"field\"\nkey = {}\ntitle-text = {}\nicon = {}\norder = {}",
            quote(&field.key),
            quote(&field.title),
            quote(&field.icon),
            field.order
        )
        .unwrap();
        if let Some(summary) = &field.summary {
            writeln!(manifest, "summary-text = {}", quote(summary)).unwrap();
        }
    }
    for notice in &package.notices {
        writeln!(
            manifest,
            "\n[[notice]]\nnotice-text = {}",
            quote(&notice.text)
        )
        .unwrap();
        if let Some(file) = &notice.license {
            writeln!(manifest, "license = {}", quote(file)).unwrap();
        }
    }
    write_dependencies(&mut manifest, package);
    manifest
}

/// Builds every package of `source_dir` into `out_dir`, and removes the
/// packages there that were built from it but no longer exist. A source
/// package that waits is built as its manifest alone (`build_waiting`); a
/// refused one is not built, and its old build is removed.
pub fn cook(root: &Path, source_dir: &Path, out_dir: &Path) -> Result<Report, String> {
    let _lock = lock(out_dir)?;
    let canonical = fs::canonicalize(source_dir)
        .map_err(|e| format!("packages: {}: {e}", source_dir.display()))?;
    let from_here =
        |dir: &Path| cooked_from(dir).is_some_and(|from| Path::new(&from).starts_with(&canonical));
    // The packages installed beside the build, not built from here, decide availability; they are not built.
    let foreign = |dir: &Path| !from_here(dir);
    let sources = packages::scan_beside(root, source_dir, (out_dir, &foreign))?;
    let ours = |p: &Package| p.dir.parent() == Some(source_dir);
    let mut report = Report::default();
    for (i, package) in sources.active.iter().enumerate() {
        if !ours(package) {
            continue;
        }
        build(
            root,
            package,
            &sources.active[..i],
            &out_dir.join(&package.name),
            &mut report,
        )?;
    }
    for (package, missing) in sources.waiting.iter().filter(|(p, _)| ours(p)) {
        build_waiting(package, missing, &out_dir.join(&package.name))?;
        report.waiting.push((package.name.clone(), missing.clone()));
    }
    let refused = sources.refused.iter();
    report.refused = refused
        .filter(|(name, _)| source_dir.join(name).is_dir())
        .cloned()
        .collect();
    let kept = |name: &std::ffi::OsStr| {
        let built = |p: &Package| ours(p) && name == std::ffi::OsStr::new(&p.name);
        sources.active.iter().any(built) || sources.waiting.iter().any(|(p, _)| built(p))
    };
    // A built package of here that no source builds any more is removed; one the lab does not see is left.
    let unseen = |name: &std::ffi::OsStr| !packages::seen(&name.to_string_lossy());
    for entry in fs::read_dir(out_dir).into_iter().flatten().flatten() {
        let dir = entry.path();
        let name = dir.file_name().unwrap_or_default();
        if from_here(&dir) && !kept(name) && !unseen(name) {
            fs::remove_dir_all(&dir)
                .map_err(|e| format!("packages: remove {}: {e}", dir.display()))?;
            report.removed.push(dir);
        }
    }
    Ok(report)
}

/// Builds a source package that waits into `out` as its manifest alone, replacing what an earlier build put there
/// (none of its content may mount); a build that already is that manifest alone is kept.
fn build_waiting(
    package: &Package,
    missing: &[packages::Missing],
    out: &Path,
) -> Result<(), String> {
    let source = claim_output(package, out)?;
    let manifest = waiting_manifest(package, missing, &source);
    let mut present = Vec::new();
    files(out, out, &mut present);
    let current = fs::read_to_string(out.join("manifest.toml")).ok();
    if present == ["manifest.toml"] && current.as_deref() == Some(manifest.as_str()) {
        return Ok(());
    }
    if out.exists() {
        fs::remove_dir_all(out).map_err(|e| format!("packages: remove {}: {e}", out.display()))?;
    }
    fs::create_dir_all(out).map_err(|e| format!("packages: create {}: {e}", out.display()))?;
    write(&out.join("manifest.toml"), &manifest)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A source package directory: `p` lists a shader of `q`'s in a Lamlet collection, when `q` is available.
    fn sources(dir: &Path, with_q: bool) {
        let _ = fs::remove_dir_all(dir);
        let write = |path: &str, text: &str| {
            let path = dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let head = |name: &str| format!("name = \"{name}\"\nauthor = \"a\"\nlicense = \"MIT\"\n");
        write(
            "src/p/manifest.toml",
            &(head("p")
                + "import.required = []\nimport.optional = [\"q\"]\nexport = []\n\n[[provides]]\ntype = \"resource\"\npath = \"resources.lam\"\n"),
        );
        write(
            "src/p/resources.lam",
            "P's resources.\n\n$[Import* std]\n$[Import* render_lab_imports]\n\n\
             $[# _own [% {' {. id \"wgsl/own\" kind \"file\" source \"own.wgsl\" license \"MIT\"}}]]\n\
             $[# {_compare v} {' {. id \"wgsl/compare\" kind \"file\" source \"compare.wgsl\" license \"MIT\"}}]\n\
             $[# {_shaders v} {' {. id \"shader/compare\" parts {' {key v \"wgsl/x\"} \"wgsl/compare\"}}}]\n\
             $[# collection [% {. resource {append _own {caseOption q {^ {} {'}} _compare}}\n\
                 shader {caseOption q {^ {} {'}} _shaders}}]]\n",
        );
        write("src/p/own.wgsl", "// own\n");
        write("src/p/compare.wgsl", "// compare\n");
        if with_q {
            write(
                "src/q/manifest.toml",
                &(head("q")
                    + "import.required = []\nexport = [\"wgsl/x\"]\n\n[[provides]]\ntype = \"resource\"\npath = \"resources.toml\"\n"),
            );
            write(
                "src/q/resources.toml",
                "[[resource]]\nid = \"wgsl/x\"\nkind = \"file\"\nsource = \"x.wgsl\"\nlicense = \"MIT\"\n",
            );
            write("src/q/x.wgsl", "// x\n");
        }
    }

    /// `p`'s built collection read with `q` available or not (as the scan found it, for None): its resources' keys
    /// and its shaders' parts.
    fn read_built(
        dir: &Path,
        q_available: Option<bool>,
    ) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
        let scan = packages::scan(dir, &dir.join("out")).unwrap();
        let mut p = scan.active.into_iter().find(|p| p.name == "p").unwrap();
        if let Some(available) = q_available {
            p.optional_imports[0].available = available;
        }
        let resolve = |r: &str| {
            Ok(match r.split_once('.') {
                Some(_) => r.to_string(),
                None => format!("p.{r}"),
            })
        };
        let collection = pipeline::read_collection(
            dir,
            &p.dir,
            &p.collections[0],
            (&p.name, &p.optional_imports),
            Form::Built,
            &resolve,
        )?;
        let ids = collection.resources.iter().map(|r| r.id.clone()).collect();
        let parts = collection.shaders.iter().map(|s| s.parts.clone()).collect();
        Ok((ids, parts))
    }

    #[test]
    fn active_and_waiting_packages_keep_their_display_names() {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-names-{}", std::process::id()));
        for (id, imports) in [("a", ""), ("b", "\"missing\"")] {
            let source = dir.join("src").join(id);
            fs::create_dir_all(&source).unwrap();
            fs::write(source.join("manifest.toml"), format!(
                "id = \"{id}\"\nname = \"Demo {id}\"\nauthor = \"A\"\nlicense = \"MIT\"\nimport.required = [{imports}]\nexport = []\n"
            )).unwrap();
        }
        let out = dir.join("out");
        cook(&dir, &dir.join("src"), &out).unwrap();
        let scan = packages::scan(&dir, &out).unwrap();
        assert_eq!(scan.active[0].display_name, "Demo a");
        assert_eq!(scan.waiting[0].0.display_name, "Demo b");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_lamlet_collection_is_cooked_with_the_checkout_and_selected_where_it_loads() {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-lamlet-{}", std::process::id()));
        sources(&dir, true);
        cook(&dir, &dir.join("src"), &dir.join("out")).unwrap();
        let built = fs::read_to_string(dir.join("out/p/resources.toml")).unwrap();
        assert!(
            built.contains("lamlet = [\"collections/resources.lam\"]"),
            "{built}"
        );
        assert!(
            built.contains("conditional = true") && !built.contains("[[shader]]"),
            "{built}"
        );
        assert!(dir.join("out/p/collections/resources.lam").is_file());
        // With `q`, its comparison and shader; without it, only its own resource.
        let (ids, parts) = read_built(&dir, Some(true)).unwrap();
        assert_eq!(ids, ["p.wgsl/own", "p.wgsl/compare"]);
        assert_eq!(parts, [vec!["q.wgsl/x", "p.wgsl/compare"]]);
        let own = (vec!["p.wgsl/own".to_string()], vec![]);
        assert_eq!(read_built(&dir, Some(false)).unwrap(), own);
        // Cooked without `q`, it stays without `q` when `q` is installed beside it, so it selects nothing unbuilt.
        let saved = dir.join("q-built");
        copy_dir(&dir.join("out/q"), &saved);
        sources(&dir, false);
        fs::create_dir_all(dir.join("out")).unwrap();
        cook(&dir, &dir.join("src"), &dir.join("out")).unwrap();
        copy_dir(&saved, &dir.join("out/q"));
        assert_eq!(read_built(&dir, None).unwrap(), own);
        // A load that is told otherwise asks for a cook.
        let error = read_built(&dir, Some(true)).unwrap_err();
        assert!(error.contains("`p.wgsl/compare` was not built"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_id_names_one_resource_whatever_the_optional_imports() {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-same-id-{}", std::process::id()));
        sources(&dir, true);
        // The same id from another source when `q` is missing.
        fs::write(
            dir.join("src/p/resources.lam"),
            "P's resources.\n\n$[Import* std]\n$[Import* render_lab_imports]\n\n\
             $[# _with [% {' {. id \"wgsl/impl\" kind \"file\" source \"compare.wgsl\" license \"MIT\"}}]]\n\
             $[# _without [% {' {. id \"wgsl/impl\" kind \"file\" source \"own.wgsl\" license \"MIT\"}}]]\n\
             $[# collection [% {. resource {caseOption q {^ {} _without} {^ {v} _with}} shader {'}}]]\n",
        )
        .unwrap();
        let error = cook(&dir, &dir.join("src"), &dir.join("out"))
            .err()
            .unwrap();
        assert!(
            error.contains("`p.wgsl/impl` names another resource"),
            "{error}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The error cooking `p` gives, with `q` present, once `edit` changes its sources.
    fn cook_error(test: &str, edit: &dyn Fn(&Path)) -> String {
        cook_error_with(test, true, edit)
    }

    /// `cook_error`, with `q` present or not.
    fn cook_error_with(test: &str, with_q: bool, edit: &dyn Fn(&Path)) -> String {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-{test}-{}", std::process::id()));
        sources(&dir, with_q);
        edit(&dir.join("src/p"));
        let error = cook(&dir, &dir.join("src"), &dir.join("out"))
            .err()
            .unwrap();
        let _ = fs::remove_dir_all(&dir);
        error
    }

    #[test]
    fn each_choice_names_only_the_optional_imports_it_has() {
        let error = cook_error("choice-resolve", &|p| {
            // The `none` choice names `q`'s key outright, which the loader without `q` refuses.
            let lam = fs::read_to_string(p.join("resources.lam")).unwrap();
            let lam = lam.replace(
                "shader {caseOption q {^ {} {'}} _shaders}",
                "shader {caseOption q {^ {} {' {. id \"shader/x\" parts {' \"q.wgsl/x\"}}}} _shaders}",
            );
            fs::write(p.join("resources.lam"), lam).unwrap();
        });
        assert!(
            error.contains("names the optional import `q`, which is not available"),
            "{error}"
        );
    }

    /// Makes the package `p` in `dir` export `key`.
    fn export(p: &Path, key: &str) {
        let manifest = fs::read_to_string(p.join("manifest.toml")).unwrap();
        let manifest = manifest.replace("export = []", &format!("export = [\"{key}\"]"));
        fs::write(p.join("manifest.toml"), manifest).unwrap();
    }

    #[test]
    fn an_export_is_declared_whatever_the_optional_imports() {
        let every = "which it does not declare with every choice of its optional imports";
        // A resource or a shader only `q`'s branch declares, cooked with `q`.
        for key in ["wgsl/compare", "shader/compare"] {
            let error = cook_error(&format!("partial-export-{}", key.replace('/', "-")), &|p| {
                export(p, key)
            });
            assert!(
                error.contains(&format!("exports `{key}`, {every}")),
                "{error}"
            );
        }
        // Cooked without `q`, its branch is never evaluated: the export is declared by no choice the cook built.
        let error = cook_error_with("absent-export", false, &|p| export(p, "wgsl/compare"));
        assert!(
            error.contains(&format!("exports `wgsl/compare`, {every}")),
            "{error}"
        );
    }

    #[test]
    fn a_collection_path_stays_in_its_package() {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-dotted-{}", std::process::id()));
        sources(&dir, false);
        fs::create_dir_all(dir.join("src/p/sub")).unwrap();
        fs::copy(
            dir.join("src/p/resources.lam"),
            dir.join("src/p/sub/resources.lam"),
        )
        .unwrap();
        let original = fs::read_to_string(dir.join("src/p/manifest.toml")).unwrap();
        // Each spelling but `sub/resources.lam` names the file another way, which the cook would not keep.
        for path in [
            "sub/../resources.lam",
            "sub/./resources.lam",
            "sub//resources.lam",
            "./resources.lam",
        ] {
            let manifest =
                original.replace("path = \"resources.lam\"", &format!("path = \"{path}\""));
            fs::write(dir.join("src/p/manifest.toml"), manifest).unwrap();
            let report = cook(&dir, &dir.join("src"), &dir.join("out")).unwrap();
            assert_eq!(report.refused[0].0, "p", "{path}");
            assert!(
                report.refused[0].1.contains("names joined by `/`"),
                "{path}: {}",
                report.refused[0].1
            );
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_demo_names_a_resource_not_a_shader() {
        let error = cook_error("demo-shader", &|p| {
            // `shader/own` is declared with every choice, but it is a shader.
            let lam = fs::read_to_string(p.join("resources.lam")).unwrap();
            let lam = lam.replace(
                "shader {caseOption q {^ {} {'}} _shaders}",
                "shader {append {' {. id \"shader/own\" parts {' \"wgsl/own\"}}} {caseOption q {^ {} {'}} _shaders}}",
            );
            fs::write(p.join("resources.lam"), lam).unwrap();
            let manifest = fs::read_to_string(p.join("manifest.toml")).unwrap();
            let demo = "\n[[provides]]\ntype = \"demo\"\nkey = \"d\"\ntitle = \"t\"\ntimeline = \"shader/own\"\naudio = \"wgsl/own\"\n";
            fs::write(p.join("manifest.toml"), manifest + demo).unwrap();
        });
        assert!(
            error
                .contains("demo `d` names `p.shader/own` as a resource, which it does not declare"),
            "{error}"
        );
    }

    #[test]
    fn an_installed_package_not_built_here_counts_as_installed() {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-foreign-{}", std::process::id()));
        sources(&dir, false);
        // `q` (`p`'s optional import) and `b` (its dependency) are installed beside the build, from elsewhere.
        let head = |name: &str| {
            format!("name = \"{name}\"\nauthor = \"a\"\nlicense = \"MIT\"\nimport.required = []\n")
        };
        for (name, export) in [("q", "[\"wgsl/x\"]"), ("b", "[]")] {
            fs::create_dir_all(dir.join("out").join(name)).unwrap();
            let manifest = head(name) + &format!("export = {export}\n");
            fs::write(dir.join("out").join(name).join("manifest.toml"), manifest).unwrap();
        }
        let manifest = fs::read_to_string(dir.join("src/p/manifest.toml")).unwrap();
        fs::write(
            dir.join("src/p/manifest.toml"),
            manifest + "\n[[dependency]]\nname = \"b\"\n",
        )
        .unwrap();
        let report = cook(&dir, &dir.join("src"), &dir.join("out")).unwrap();
        assert!(report.waiting.is_empty() && report.refused.is_empty());
        let built = fs::read_to_string(dir.join("out/p/manifest.toml")).unwrap();
        assert!(
            !built.contains("cooked-without") && !built.contains("waits-on"),
            "{built}"
        );
        // The packages from elsewhere are neither built nor removed.
        assert!(
            !fs::read_to_string(dir.join("out/q/manifest.toml"))
                .unwrap()
                .contains("cooked-from")
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_resource_is_not_built_where_a_lamlet_collection_is_kept() {
        let error = cook_error("lamlet-path", &|p| {
            fs::create_dir_all(p.join("collections")).unwrap();
            fs::write(p.join("collections/resources.lam"), "x").unwrap();
            let lam = fs::read_to_string(p.join("resources.lam")).unwrap();
            let lam = lam.replace(
                "source \"own.wgsl\"",
                "source \"collections/resources.lam\"",
            );
            fs::write(p.join("resources.lam"), lam).unwrap();
        });
        assert!(
            error.contains("where the built package keeps its Lamlet collection"),
            "{error}"
        );
    }

    #[test]
    fn a_notice_license_is_not_copied_where_a_lamlet_collection_is_kept() {
        let error = cook_error("notice-path", &|p| {
            fs::create_dir_all(p.join("collections")).unwrap();
            fs::write(p.join("collections/resources.lam"), "terms").unwrap();
            let manifest = fs::read_to_string(p.join("manifest.toml")).unwrap();
            let notice =
                "\n[[notice]]\nnotice-text = \"n\"\nlicense = \"collections/resources.lam\"\n";
            fs::write(p.join("manifest.toml"), manifest + notice).unwrap();
        });
        assert!(
            error.contains("the notice license collections/resources.lam is where"),
            "{error}"
        );
    }

    #[test]
    fn a_built_lamlet_collection_is_what_the_cook_evaluated() {
        let dir =
            std::env::temp_dir().join(format!("render-lab-cook-snapshot-{}", std::process::id()));
        sources(&dir, true);
        cook(&dir, &dir.join("src"), &dir.join("out")).unwrap();
        let built = dir.join("out/p/collections/resources.lam");
        let cooked = fs::read(&built).unwrap();
        // An edit in place to the source leaves the built copy as it was cooked.
        let source = fs::OpenOptions::new()
            .append(true)
            .open(dir.join("src/p/resources.lam"));
        std::io::Write::write_all(&mut source.unwrap(), b"$[# broken").unwrap();
        assert_eq!(fs::read(&built).unwrap(), cooked);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Copies the files of `from` (links followed) into `to`.
    fn copy_dir(from: &Path, to: &Path) {
        let mut files = Vec::new();
        super::files(from, from, &mut files);
        for file in files {
            fs::create_dir_all(to.join(&file).parent().unwrap()).unwrap();
            fs::copy(from.join(&file), to.join(&file)).unwrap();
        }
    }
}
