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
struct Lock(#[allow(dead_code)] fs::File);

fn lock(dir: &Path) -> Result<Lock, String> {
    fs::create_dir_all(dir).map_err(|e| format!("packages: create {}: {e}", dir.display()))?;
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(".build.lock"))
        .map_err(|e| format!("packages: lock {}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        // SAFETY: a valid descriptor; the lock is released when the file closes.
        if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
            return Err(format!(
                "packages: lock {}: {}",
                dir.display(),
                std::io::Error::last_os_error()
            ));
        }
    }
    Ok(Lock(file))
}

/// Whether `a` and `b` are the same file, or files of the same size and time.
pub fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(a), Ok(b)) = (fs::metadata(a), fs::metadata(b)) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.dev() == b.dev() && a.ino() == b.ino() {
            return true;
        }
    }
    a.len() == b.len() && a.modified().ok() == b.modified().ok()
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

/// Builds `package` (the source in `package.dir`, after the packages it imports, `imported`) into `out`.
fn build(
    root: &Path,
    package: &Package,
    imported: &[Package],
    out: &Path,
    report: &mut Report,
) -> Result<(), String> {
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
    let sources = read_sources(root, package, imported)?;
    let previous = previous(out);
    let mut kept_files: BTreeSet<String> = ["manifest.toml", "resources.toml"]
        .into_iter()
        .map(String::from)
        .collect();
    // Its Lamlet collections travel with it, evaluated again where it loads.
    for (from, local) in &sources.lamlets.files {
        let to = out.join(local);
        if !same_file(from, &to) {
            link(from, &to)?;
        }
        kept_files.insert(local.clone());
    }
    let collection = built_collection(&sources, (out, &previous), (&mut kept_files, report))?;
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

/// A source package's Lamlet collections: each file and where its built package keeps it, and the full keys of
/// the resources they list (conditional in the built collection).
#[derive(Default)]
struct Lamlets {
    files: Vec<(PathBuf, String)>,
    conditional: BTreeSet<String>,
}

/// What a source package's collections declare: its resources, the shaders of its TOML collections (a Lamlet
/// collection's are evaluated again where it loads), and its Lamlet collections.
struct Sources {
    resources: Vec<Declaration>,
    shaders: Vec<pipeline::ShaderDeclaration>,
    lamlets: Lamlets,
}

/// Reads `package`'s collections, after the packages it imports, `imported`; a Lamlet one evaluated with the
/// checkout's packages.
fn read_sources(root: &Path, package: &Package, imported: &[Package]) -> Result<Sources, String> {
    let resolve = |reference: &str| packages::resolve(package, imported, reference);
    let mut sources = Sources {
        resources: Vec::new(),
        shaders: Vec::new(),
        lamlets: Lamlets::default(),
    };
    for collection in &package.collections {
        let read = pipeline::read_collection(
            root,
            &package.dir,
            collection,
            (&package.name, &package.optional_imports),
            Form::Source,
            &resolve,
        )
        .map_err(|e| e.to_string())?;
        let lamlet = pipeline::lamlet::is_lamlet(collection);
        if lamlet {
            let local = format!(
                "collections/{}",
                pipeline::relative(&package.dir, collection)
            );
            sources.lamlets.files.push((collection.clone(), local));
            sources
                .lamlets
                .conditional
                .extend(read.resources.iter().map(|r| r.id.clone()));
        } else {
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
    Ok(sources)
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
    if !sources.lamlets.files.is_empty() {
        let files: Vec<String> = sources
            .lamlets
            .files
            .iter()
            .map(|(_, l)| l.clone())
            .collect();
        writeln!(collection, "lamlet = {}", list(&files)).unwrap();
    }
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
        "name = {}\nauthor = {}",
        quote(&package.name),
        quote(&package.author)
    )
    .unwrap();
    if let Some(contact) = &package.contact {
        writeln!(manifest, "contact = {}", quote(contact)).unwrap();
    }
    writeln!(
        manifest,
        "license = {}\nimport = {}\nexport = {}",
        quote(&package.license),
        list(&package.imports),
        list(&package.exports)
    )
    .unwrap();
    if !package.optional_imports.is_empty() {
        let names: Vec<String> = package
            .optional_imports
            .iter()
            .map(|o| o.name.clone())
            .collect();
        writeln!(manifest, "optional-import = {}", list(&names)).unwrap();
    }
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
    if !package.requires.is_empty() {
        writeln!(manifest, "requires = {}", list(&package.requires)).unwrap();
    }
    if let Some(field) = &package.field {
        writeln!(manifest, "field = {}", quote(field)).unwrap();
    }
}

/// The built manifest of a source package that waits: its top-level keys and where it was cooked from, with nothing
/// it provides, so the loader lists it as waiting and mounts none of its content.
fn waiting_manifest(package: &Package, source: &str) -> String {
    let mut manifest = format!(
        "# Built from {source}, which waits on its imports; rebuilt when it changes. Do not edit.\n"
    );
    manifest_head(&mut manifest, package);
    writeln!(manifest, "cooked-from = {}", quote(source)).unwrap();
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
    let sources = packages::scan(root, source_dir)?;
    let mut report = Report::default();
    for (i, package) in sources.active.iter().enumerate() {
        build(
            root,
            package,
            &sources.active[..i],
            &out_dir.join(&package.name),
            &mut report,
        )?;
    }
    for (package, missing) in &sources.waiting {
        build_waiting(package, &out_dir.join(&package.name))?;
        report.waiting.push((package.name.clone(), missing.clone()));
    }
    report.refused.clone_from(&sources.refused);
    let source_dir = fs::canonicalize(source_dir)
        .map_err(|e| format!("packages: {}: {e}", source_dir.display()))?;
    let kept = |name: &std::ffi::OsStr| {
        let built = |p: &Package| name == std::ffi::OsStr::new(&p.name);
        sources.active.iter().any(built) || sources.waiting.iter().any(|(p, _)| built(p))
    };
    for entry in fs::read_dir(out_dir).into_iter().flatten().flatten() {
        let dir = entry.path();
        let built_here =
            cooked_from(&dir).is_some_and(|from| Path::new(&from).starts_with(&source_dir));
        if built_here && !dir.file_name().is_some_and(kept) {
            fs::remove_dir_all(&dir)
                .map_err(|e| format!("packages: remove {}: {e}", dir.display()))?;
            report.removed.push(dir);
        }
    }
    Ok(report)
}

/// Builds a source package that waits into `out` as its manifest alone, replacing what an earlier build put there
/// (none of its content may mount); a build that already is that manifest alone is kept.
fn build_waiting(package: &Package, out: &Path) -> Result<(), String> {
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
    let manifest = waiting_manifest(package, &source);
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
                + "import = []\noptional-import = [\"q\"]\nexport = []\n\n[[provides]]\ntype = \"resource\"\npath = \"resources.lam\"\n"),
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
                    + "import = []\nexport = [\"wgsl/x\"]\n\n[[provides]]\ntype = \"resource\"\npath = \"resources.toml\"\n"),
            );
            write(
                "src/q/resources.toml",
                "[[resource]]\nid = \"wgsl/x\"\nkind = \"file\"\nsource = \"x.wgsl\"\nlicense = \"MIT\"\n",
            );
            write("src/q/x.wgsl", "// x\n");
        }
    }

    /// `p`'s built collection read with `q` available or not: its resources' keys and its shaders' parts.
    fn read_built(
        dir: &Path,
        q_available: bool,
    ) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
        let scan = packages::scan(dir, &dir.join("out")).unwrap();
        let mut p = scan.active.into_iter().find(|p| p.name == "p").unwrap();
        p.optional_imports[0].available = q_available;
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
        let (ids, parts) = read_built(&dir, true).unwrap();
        assert_eq!(ids, ["p.wgsl/own", "p.wgsl/compare"]);
        assert_eq!(parts, [vec!["q.wgsl/x", "p.wgsl/compare"]]);
        assert_eq!(
            read_built(&dir, false).unwrap(),
            (vec!["p.wgsl/own".to_string()], vec![])
        );
        // Cooked without `q`, a load that has it asks for a cook.
        sources(&dir, false);
        cook(&dir, &dir.join("src"), &dir.join("out")).unwrap();
        let error = read_built(&dir, true).unwrap_err();
        assert!(error.contains("`p.wgsl/compare` was not built"), "{error}");
        let _ = fs::remove_dir_all(&dir);
    }
}
