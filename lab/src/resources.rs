//! The resources the built packages declare (src/packages.rs: every
//! directory of `packages/` beside the binary, `packages_dir`), loaded at run
//! time. From a source checkout (the lab's root has `packages/`), the lab
//! first brings the built packages up to date with their sources
//! (src/cook.rs, incrementally); a binary without sources reads what is
//! beside it. A resource is named by its full key
//! (`resources::get("render_lab.font/dejavu-sans")`).
//!
//! Nothing is read until it is asked for. Data a scene decodes (the sky, a
//! mesh) is read with `load`, which keeps no copy; the lab's loading step
//! (src/loading.rs) `prepare`s a scene's resources before it plays. Data
//! the lab keeps for the whole run (fonts) is read with `bytes`.

use crate::cook;
use crate::investigation::TimelineInfo;
use crate::packages::{self, Package};
use crate::pipeline::{self, Declaration, Form, ShaderDeclaration};
use anyhow::{Context, Result, anyhow};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct Resource {
    decl: Declaration,
    bytes: OnceLock<Vec<u8>>,
}

struct Registry {
    /// The active packages, each after the packages it imports.
    packages: Vec<Package>,
    /// The packages that wait, each with what it misses, and those refused, by name, with why (src/packages.rs
    /// `scan`; from a checkout, its source packages' refusals too).
    waiting: Vec<(Package, Vec<packages::Missing>)>,
    refused: Vec<(String, String)>,
    resources: Vec<Resource>,
    shaders: Vec<ShaderDeclaration>,
    /// The demos that narrate each package's investigations (its own, and those of packages `for` it), as the
    /// viewer plays them.
    timelines: BTreeMap<String, Vec<TimelineInfo>>,
}

static ROOT: OnceLock<PathBuf> = OnceLock::new();
static ROOT_EXPLICIT: AtomicBool = AtomicBool::new(false);
static REGISTRY: OnceLock<Registry> = OnceLock::new();

/// Sets the lab's root (a source checkout: the repository's directory)
/// before any resource is loaded. Without it the root is `RENDER_LAB_ROOT`,
/// or the repository this lab was built from.
pub fn set_root(root: PathBuf) {
    assert!(
        ROOT.set(root).is_ok(),
        "the lab's root is set once, before any resource is loaded"
    );
    ROOT_EXPLICIT.store(true, Ordering::Release);
}

/// The lab's root: the source checkout whose packages are built, and the
/// paths messages name are relative to it.
pub fn root() -> &'static Path {
    ROOT.get_or_init(|| {
        std::env::var_os("RENDER_LAB_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("LAB_ROOT")))
    })
}

/// Whether the lab's root was chosen with `--root` or `RENDER_LAB_ROOT`, rather than built in.
pub fn root_explicit() -> bool {
    ROOT_EXPLICIT.load(Ordering::Acquire) || std::env::var_os("RENDER_LAB_ROOT").is_some()
}

/// Where the built packages are: `RENDER_LAB_PACKAGES`, or `packages/` beside the binary.
pub fn packages_dir() -> PathBuf {
    std::env::var_os("RENDER_LAB_PACKAGES")
        .map(PathBuf::from)
        .unwrap_or_else(|| packages::bin_dir().join("packages"))
}

/// The source checkout's packages, if the root is one.
pub fn sources_dir() -> Option<PathBuf> {
    let dir = root().join("packages");
    let has_package = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .any(|e| e.path().join("manifest.toml").is_file());
    has_package.then_some(dir)
}

/// Builds the source checkout's packages into `packages_dir` (nothing
/// without sources): what the lab does before it reads them.
pub fn build_packages() -> Result<Option<cook::Report>> {
    let Some(sources) = sources_dir() else {
        return Ok(None);
    };
    cook::cook(root(), &sources, &packages_dir())
        .map(Some)
        .map_err(|e| anyhow!(e))
}

fn mount() -> Result<Registry> {
    let root = root().to_path_buf();
    let cooked = build_packages()?;
    if let Some(report) = &cooked
        && (!report.produced.is_empty() || !report.libraries.is_empty())
    {
        eprintln!(
            "packages: built {} resource(s) and {} library(ies) into {}",
            report.produced.len(),
            report.libraries.len(),
            packages_dir().display()
        );
    }
    let dir = packages_dir();
    if !dir.is_dir() {
        return Err(anyhow!(
            "packages: no {} (a source checkout's packages are built there; RENDER_LAB_ROOT or --root names one)",
            dir.display()
        ));
    }
    let packages::Scan {
        active: packages,
        mut waiting,
        mut refused,
    } = packages::scan(&root, &dir).map_err(|e| anyhow!(e))?;
    if let Some(report) = cooked {
        add_source_refusals(&mut waiting, &mut refused, report.refused);
    }
    report_unmounted(&waiting, &refused);
    let (mut resources, shaders, overrides) = read_collections(&root, &packages)?;
    // A package replaces, for everyone, what an imported package lets it.
    apply_overrides(&mut resources, overrides)?;
    resources.sort_by(|a, b| a.decl.id.cmp(&b.decl.id));
    let declared = |key: &str| {
        shaders.iter().any(|s| s.id == key)
            || resources
                .binary_search_by(|r| r.decl.id.as_str().cmp(key))
                .is_ok()
    };
    for shader in &shaders {
        for part in &shader.parts {
            if !declared(part) {
                return Err(anyhow!(
                    "resources: shader `{}` ({}): no resource or shader `{part}`",
                    shader.id,
                    shader.manifest
                ));
            }
        }
    }
    let mut timelines = BTreeMap::new();
    for package in &packages {
        // A package exports its resources and shaders, and the fields of study it declares.
        for key in &package.exports {
            if !declared(&format!("{}.{key}", package.name))
                && !package.fields.iter().any(|f| &f.key == key)
            {
                return Err(anyhow!(
                    "packages: {}: exports `{key}`, which it does not declare",
                    package.manifest
                ));
            }
        }
        for field in &package.fields {
            // A field's icon is a PNG the package or an import declares.
            let png = resources
                .binary_search_by(|r| r.decl.id.as_str().cmp(&field.icon))
                .is_ok_and(|i| {
                    resources[i]
                        .decl
                        .file
                        .extension()
                        .is_some_and(|e| e == "png")
                });
            if !png {
                return Err(anyhow!(
                    "packages: {}: field `{}`: its icon `{}` is not a PNG resource",
                    package.manifest,
                    field.key,
                    field.icon
                ));
            }
        }
        add_timelines(&mut timelines, package, &resources)?;
    }
    remember_sources(&resources);
    Ok(Registry {
        packages,
        waiting,
        refused,
        resources,
        shaders,
        timelines,
    })
}

/// Adds the source packages the build refused (which it leaves no built package of) to `refused`, and names them
/// as refused, not missing, in what the waiting packages miss.
fn add_source_refusals(
    waiting: &mut [(Package, Vec<packages::Missing>)],
    refused: &mut Vec<(String, String)>,
    sources: Vec<(String, String)>,
) {
    for (_, missing) in waiting.iter_mut() {
        for m in missing.iter_mut() {
            if m.why == packages::Why::NotInstalled && sources.iter().any(|(n, _)| n == &m.name) {
                m.why = packages::Why::Refused;
            }
        }
    }
    for (name, error) in sources {
        if !refused.iter().any(|(n, _)| n == &name) {
            refused.push((name, error));
        }
    }
}

/// Tells the log which packages are not mounted, and why.
fn report_unmounted(waiting: &[(Package, Vec<packages::Missing>)], refused: &[(String, String)]) {
    for (package, missing) in waiting {
        let why = packages::Missing::describe_all(missing);
        eprintln!("packages: {} waits: {why}", package.manifest);
    }
    for (name, error) in refused {
        eprintln!("packages: `{name}` was refused: {error}");
    }
}

/// The source of every editable resource as the run read it: an in-place editor write changes a hard-linked
/// built file and its source together, so this copy is what tells an edit, and what a failed reload puts back.
static SOURCE_BYTES: std::sync::Mutex<Vec<(String, &'static [u8])>> =
    std::sync::Mutex::new(Vec::new());

/// Whether `source` is editable content, which an explicit `reload` reads again.
fn editable(source: &str) -> bool {
    [".wgsl", ".ftl", ".lam", ".toml"]
        .iter()
        .any(|extension| source.ends_with(extension))
}

/// Remembers the source of every editable resource as the loader reads it (the loader calls this once, after
/// mounting), so a later in-place edit is seen even when the source and its hard-linked built file changed
/// together.
fn remember_sources(resources: &[Resource]) {
    if sources_dir().is_none() {
        return;
    }
    let mut remembered = SOURCE_BYTES.lock().unwrap_or_else(|e| e.into_inner());
    remembered.clear();
    for resource in resources {
        if resource.decl.built || !editable(&resource.decl.source) {
            continue;
        }
        let Ok(bytes) = std::fs::read(root().join(&resource.decl.source)) else {
            continue;
        };
        remembered.push((
            resource.decl.id.clone(),
            Box::leak(bytes.into_boxed_slice()),
        ));
    }
}

/// Adds `package`'s demos to the demos of the packages they narrate: its own, or the one each names with `for`.
fn add_timelines(
    timelines: &mut BTreeMap<String, Vec<TimelineInfo>>,
    package: &Package,
    resources: &[Resource],
) -> Result<()> {
    timelines.entry(package.name.clone()).or_default();
    for demo in &package.demos {
        let source = |key: &str| -> Result<String> {
            let i = resources
                .binary_search_by(|r| r.decl.id.as_str().cmp(key))
                .map_err(|_| {
                    anyhow!(
                        "packages: {}: demo `{}`: no resource `{key}`",
                        package.manifest,
                        demo.key
                    )
                })?;
            Ok(resources[i].decl.file.to_string_lossy().into_owned())
        };
        let info = TimelineInfo {
            id: demo.key.clone(),
            title: demo.title.clone(),
            path: source(&demo.timeline)?,
            narration: source(&demo.audio)?,
        };
        // A narration package's demo joins the demos of the package it narrates (imported, so read before it).
        let narrated = demo.narrates.as_ref().unwrap_or(&package.name);
        let list: &mut Vec<TimelineInfo> = timelines.entry(narrated.clone()).or_default();
        if list.iter().any(|t| t.id == info.id) {
            return Err(anyhow!(
                "packages: {}: demo `{}`: `{narrated}` already has a demo of that key",
                package.manifest,
                demo.key
            ));
        }
        list.push(info);
    }
    Ok(())
}

/// Every package's built collections read: their resources and shaders (each declared once), and the overrides
/// among the resources.
fn read_collections(
    root: &Path,
    packages: &[packages::Package],
) -> Result<(Vec<Resource>, Vec<ShaderDeclaration>, Vec<Declaration>)> {
    let mut resources: Vec<Resource> = Vec::new();
    let mut shaders: Vec<ShaderDeclaration> = Vec::new();
    let mut overrides: Vec<Declaration> = Vec::new();
    for (i, package) in packages.iter().enumerate() {
        let resolve =
            |reference: &str| packages::resolve_optional(package, &packages[..i], reference);
        for collection in &package.collections {
            let read = pipeline::read_collection(
                root,
                &package.dir,
                collection,
                (&package.name, &package.optional_imports),
                Form::Built,
                &resolve,
            )
            .map_err(|e| anyhow!(e))?;
            for decl in read.resources {
                if let Some(other) = resources.iter().find(|r| r.decl.id == decl.id) {
                    return Err(anyhow!(
                        "resources: `{}` is declared by {} and {}",
                        decl.id,
                        other.decl.manifest,
                        decl.manifest
                    ));
                }
                if decl.overrides.is_some() {
                    overrides.push(decl.clone());
                }
                resources.push(Resource {
                    decl,
                    bytes: OnceLock::new(),
                });
            }
            for shader in read.shaders {
                if let Some(other) = shaders.iter().find(|s| s.id == shader.id) {
                    return Err(anyhow!(
                        "resources: shader `{}` is declared by {} and {}",
                        shader.id,
                        other.manifest,
                        shader.manifest
                    ));
                }
                shaders.push(shader);
            }
        }
    }
    Ok((resources, shaders, overrides))
}

/// A package replaces, for everyone, what an imported package lets it: each override in place of the resource it
/// names (once, and only an `overridable` one).
fn apply_overrides(resources: &mut [Resource], overrides: Vec<Declaration>) -> Result<()> {
    let mut replaced: Vec<(String, String)> = Vec::new();
    for decl in overrides {
        let target = decl.overrides.clone().unwrap();
        if let Some((_, by)) = replaced.iter().find(|(t, _)| *t == target) {
            return Err(anyhow!(
                "resources: `{target}` is overridden by {by} and {}",
                decl.manifest
            ));
        }
        let Some(slot) = resources.iter_mut().find(|r| r.decl.id == target) else {
            return Err(anyhow!(
                "resources: `{}` ({}) overrides `{target}`, which is not a resource any package declares",
                decl.id,
                decl.manifest
            ));
        };
        if !slot.decl.overridable {
            return Err(anyhow!(
                "resources: `{}` ({}) overrides `{target}`, which is not `overridable` ({})",
                decl.id,
                decl.manifest,
                slot.decl.manifest
            ));
        }
        replaced.push((target.clone(), decl.manifest.clone()));
        *slot = Resource {
            decl: Declaration {
                id: target,
                overridable: false,
                overrides: None,
                ..decl
            },
            bytes: OnceLock::new(),
        };
    }
    Ok(())
}

/// The full key `reference` names in `package`'s content: its own key, or
/// one an imported package exports (src/packages.rs, `resolve`).
pub fn resolve(package: &str, reference: &str) -> Result<String, String> {
    let packages = &registry().packages;
    let at = packages
        .iter()
        .position(|p| p.name == package)
        .ok_or_else(|| format!("no package `{package}`"))?;
    packages::resolve(&packages[at], &packages[..at], reference)
}

fn registry() -> &'static Registry {
    REGISTRY.get_or_init(|| mount().unwrap_or_else(|e| panic!("{e:#}")))
}

/// Every mounted (active) package, each after the packages it imports.
pub fn packages() -> &'static [Package] {
    &registry().packages
}

/// The packages that wait, each with what it misses (none of their content is mounted).
pub fn waiting() -> &'static [(Package, Vec<packages::Missing>)] {
    &registry().waiting
}

/// The packages that were refused, by name, with why.
pub fn refused() -> &'static [(String, String)] {
    &registry().refused
}

/// The legal notices of package `name` (`[[notice]]`, src/packages.rs):
/// each one's text in the current language, and the file of its terms in
/// the built package.
pub fn notices(name: &str) -> Vec<(String, Option<PathBuf>)> {
    packages()
        .iter()
        .find(|p| p.name == name)
        .map_or_else(Vec::new, |p| {
            p.notices
                .iter()
                .map(|n| {
                    (
                        crate::i18n::package_text(name, &n.text).to_string(),
                        n.license.as_ref().map(|f| p.dir.join(f)),
                    )
                })
                .collect()
        })
}

/// The copyright and license line of package `name` (`credit-text`), in the
/// current language, `{ $year }` the current year.
pub fn credit(name: &str) -> Option<String> {
    let key = packages()
        .iter()
        .find(|p| p.name == name)?
        .credit
        .as_ref()?;
    Some(crate::i18n::package_text_with(
        name,
        key,
        crate::args!(year = crate::readback::local_year()),
    ))
}

/// Every series the packages provide, with the package that provides it.
pub fn series() -> impl Iterator<Item = (&'static Package, &'static packages::Series)> {
    packages()
        .iter()
        .flat_map(|p| p.series.iter().map(move |s| (p, s)))
}

/// The series package `name` is a part of (the first that lists it), and its part's index there.
pub fn part_of(name: &str) -> Option<(&'static packages::Series, usize)> {
    series().find_map(|(_, s)| s.parts.iter().position(|p| p == name).map(|i| (s, i)))
}

pub fn timelines(name: &str) -> &'static [TimelineInfo] {
    registry()
        .timelines
        .get(name)
        .map(Vec::as_slice)
        .unwrap_or_else(|| panic!("no package `{name}` in {}", packages_dir().display()))
}

/// Every resource of the packages, by full key.
pub fn all() -> &'static [Resource] {
    &registry().resources
}

/// The resource `id` (a full key), if a package declares it.
pub fn find(id: &str) -> Option<&'static Resource> {
    let resources = &registry().resources;
    resources
        .binary_search_by(|r| r.decl.id.as_str().cmp(id))
        .ok()
        .map(|i| &resources[i])
}

/// Every shader the packages declare, in their order.
pub fn shaders() -> &'static [ShaderDeclaration] {
    &registry().shaders
}

/// The shader `id` (a full key), if a package declares it.
pub fn shader(id: &str) -> Option<&'static ShaderDeclaration> {
    registry().shaders.iter().find(|s| s.id == id)
}

/// The resource `id` (a full key); a resource no package declares is a bug in
/// the code that names it.
pub fn get(id: &str) -> &'static Resource {
    find(id).unwrap_or_else(|| {
        panic!(
            "no resource `{id}` in the packages {}",
            registry()
                .packages
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

impl Resource {
    pub fn id(&self) -> &str {
        &self.decl.id
    }

    /// The processor that made `bytes` (src/pipeline's `KINDS`).
    pub fn kind(&self) -> &'static str {
        self.decl.kind.name
    }

    /// The built collection that declares it.
    pub fn manifest(&self) -> &str {
        &self.decl.manifest
    }

    /// The file it was made from, from the lab's root (for messages).
    pub fn source(&self) -> &str {
        &self.decl.source
    }

    /// Its file in its built package, for what reads a file itself (FFplay,
    /// the viewer's timeline and the images beside it).
    pub fn path(&self) -> PathBuf {
        self.decl.file.clone()
    }

    /// A tool's output; it may not be built yet.
    pub fn built(&self) -> bool {
        self.decl.built
    }

    pub fn license(&self) -> &str {
        &self.decl.license
    }

    fn read(&self) -> Result<Vec<u8>> {
        std::fs::read(&self.decl.file).with_context(|| {
            format!(
                "resources: {}: read {}",
                self.decl.id,
                self.decl.file.display()
            )
        })
    }

    /// Checks that it is there to read (a tool's output may not be built yet).
    pub fn prepare(&self) -> Result<()> {
        if self.decl.file.exists() {
            Ok(())
        } else {
            Err(anyhow!(
                "resources: {}: {} is not built",
                self.decl.id,
                self.decl.file.display()
            ))
        }
    }

    /// The processed bytes, for whoever decodes them; the lab keeps no copy.
    pub fn load(&'static self) -> Loaded {
        Loaded {
            resource: self,
            bytes: self.read().unwrap_or_else(|e| panic!("{e:#}")),
        }
    }

    /// The processed bytes, read on first use and kept for the whole run
    /// (or what a live reload read since: `reload_changed`).
    pub fn bytes(&'static self) -> &'static [u8] {
        if let Some(bytes) = RELOADED
            .lock()
            .unwrap()
            .iter()
            .find(|(id, _)| *id == self.decl.id)
            .map(|(_, b)| *b)
        {
            return bytes;
        }
        self.bytes
            .get_or_init(|| self.read().unwrap_or_else(|e| panic!("{e:#}")))
    }

    pub fn text(&'static self) -> &'static str {
        std::str::from_utf8(self.bytes())
            .unwrap_or_else(|_| panic!("resource {} is not UTF-8", self.id()))
    }
}

/// The resources a live reload read again: each one's newest bytes (kept for
/// the run: a reload is an edit, and edits are few).
static RELOADED: std::sync::Mutex<Vec<(String, &'static [u8])>> = std::sync::Mutex::new(Vec::new());
/// How many live reloads have changed a resource (what caches of composed
/// shaders key on).
static GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// The resources' generation: 0 until a live reload changes one.
pub fn generation() -> u64 {
    GENERATION.load(std::sync::atomic::Ordering::Relaxed)
}

/// Live reload of the checkout's shaders (the viewer's): reads again every
/// WGSL source (a `.wgsl` file a package declares, not a tool's output) whose
/// file changed since it was last looked at, and returns their ids (none on
/// the first call, which notes when each was last changed, and without a
/// source checkout). What they are read as is the source itself: a WGSL
/// resource is the file as it is.
pub fn reload_changed() -> Vec<String> {
    static SEEN: std::sync::Mutex<
        Option<Vec<(String, std::path::PathBuf, std::time::SystemTime)>>,
    > = std::sync::Mutex::new(None);
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut seen = SEEN.lock().unwrap();
    let watched = seen.get_or_insert_with(|| {
        if sources_dir().is_none() {
            return Vec::new();
        }
        all()
            .iter()
            .filter(|r| r.decl.source.ends_with(".wgsl") && !r.decl.built)
            .filter_map(|r| {
                let path = root().join(&r.decl.source);
                Some((r.decl.id.clone(), path.clone(), modified(&path)?))
            })
            .collect()
    });
    let mut changed = Vec::new();
    for (id, path, when) in watched.iter_mut() {
        let Some(now) = modified(path).filter(|now| now != when) else {
            continue;
        };
        *when = now;
        // A file caught half written reads again on the next look.
        let Ok(bytes) = std::fs::read(&*path) else {
            continue;
        };
        if std::str::from_utf8(&bytes).is_err() {
            continue;
        }
        let mut reloaded = RELOADED.lock().unwrap();
        reloaded.retain(|(r, _)| r != id);
        reloaded.push((id.clone(), Box::leak(bytes.into_boxed_slice())));
        changed.push(id.clone());
    }
    if !changed.is_empty() {
        GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    changed
}

/// An editable resource whose source differs from what the run reads now: its id, source path, and new bytes.
pub struct Content {
    pub id: String,
    pub source: String,
    pub bytes: Vec<u8>,
    /// What the run read for it before: a failed reload puts this back.
    pub previous: Option<Vec<u8>>,
}

/// What each committed resource read before it was replaced, by id (for `restore_content`).
pub type Previous = Vec<(String, Option<Vec<u8>>)>;

/// The editable resources (WGSL, Fluent, Lamlet, TOML) whose source differs from what the run read at mount,
/// and the files that could not be read. Nothing is committed or leaked: `commit_content` publishes them.
pub fn content_candidates() -> (Vec<Content>, Vec<String>) {
    let (mut content, mut errors) = (Vec::new(), Vec::new());
    if sources_dir().is_none() {
        return (content, errors);
    }
    for resource in all() {
        if resource.decl.built || !editable(&resource.decl.source) {
            continue;
        }
        let path = root().join(&resource.decl.source);
        match std::fs::read(&path) {
            Ok(bytes) if std::str::from_utf8(&bytes).is_ok() => {
                let remembered = SOURCE_BYTES
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|(id, _)| *id == resource.decl.id)
                    .map(|(_, bytes)| bytes.to_vec());
                if remembered.as_deref() == Some(bytes.as_slice()) {
                    continue;
                }
                content.push(Content {
                    id: resource.decl.id.clone(),
                    source: resource.decl.source.clone(),
                    previous: remembered,
                    bytes,
                });
            }
            Ok(_) => errors.push(format!(
                "{}: {} is not UTF-8",
                resource.decl.id, resource.decl.source
            )),
            Err(e) => errors.push(format!(
                "{}: read {}: {e}",
                resource.decl.id, resource.decl.source
            )),
        }
    }
    (content, errors)
}

/// Publishes content candidates (their bytes live for the run), bumps the resources' generation, and returns the
/// ids and what each read before (for `restore_content`). Only content that changed is read or leaked, so a
/// reload with no edits changes nothing.
pub fn commit_content(content: Vec<Content>) -> (Vec<String>, Previous) {
    if content.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let mut ids = Vec::new();
    let mut previous = Vec::new();
    {
        let mut reloaded = RELOADED.lock().unwrap_or_else(|e| e.into_inner());
        let mut remembered = SOURCE_BYTES.lock().unwrap_or_else(|e| e.into_inner());
        for candidate in content {
            let bytes: &'static [u8] = Box::leak(candidate.bytes.into_boxed_slice());
            reloaded.retain(|(id, _)| *id != candidate.id);
            remembered.retain(|(id, _)| *id != candidate.id);
            reloaded.push((candidate.id.clone(), bytes));
            remembered.push((candidate.id.clone(), bytes));
            previous.push((candidate.id.clone(), candidate.previous));
            ids.push(candidate.id);
        }
    }
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    (ids, previous)
}

/// Puts content a reload committed back to what the run read before it, for a reload that failed validation
/// after committing (a shader that does not compile, a script that does not check). Bumps the generation again;
/// a live reload's old bytes are published so a cooked broken file cannot be read.
pub fn restore_content(previous: Previous) {
    if previous.is_empty() {
        return;
    }
    {
        let mut reloaded = RELOADED.lock().unwrap_or_else(|e| e.into_inner());
        let mut remembered = SOURCE_BYTES.lock().unwrap_or_else(|e| e.into_inner());
        for (id, bytes) in previous {
            reloaded.retain(|(other, _)| *other != id);
            remembered.retain(|(other, _)| *other != id);
            if let Some(bytes) = bytes {
                let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
                reloaded.push((id.clone(), leaked));
                remembered.push((id, leaked));
            }
        }
    }
    GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

/// A resource's processed bytes, read by `Resource::load`.
pub struct Loaded {
    pub resource: &'static Resource,
    pub bytes: Vec<u8>,
}

impl Loaded {
    pub fn id(&self) -> &str {
        self.resource.id()
    }

    /// The little-endian `u32` at word `i`: a processor's header.
    pub fn word(&self, i: usize) -> u32 {
        u32::from_le_bytes(self.bytes[4 * i..4 * i + 4].try_into().unwrap())
    }

    /// `count` values of `T` from byte `offset`, copied (the bytes need not be
    /// aligned).
    pub fn array<T: bytemuck::Pod>(&self, offset: usize, count: usize) -> Vec<T> {
        bytemuck::pod_collect_to_vec(&self.bytes[offset..offset + count * size_of::<T>()])
    }
}
