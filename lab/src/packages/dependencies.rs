//! The dependency check: `scan` reads every manifest of a packages directory (`gather`) and decides each package's
//! status (`resolve_all`). A package whose manifest does not read is refused, named by its directory. A package
//! whose imports are not all usable waits: an import that is not installed, that waits itself, or that was refused,
//! a package that imports itself, and the packages of an import cycle (each waits on the next, with the cycle's
//! path). An optional import that is installed orders the package as an import does (a cycle through it waits
//! too); it is available when it is active, and the package loads either way. A `[[dependency]]` is available
//! when it is installed and its manifest reads; a package without a library
//! waits until all are (one with a library decides in its negotiation, src/packages.rs `load_all`). A package whose
//! imports are all usable is active once its content's references to them resolve (its
//! demos' files, its fields), and refused with the error when one does not. The rest load either way.

use super::{Package, fields, read, resolve};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Why a package that another needs is unavailable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// No package of that name is installed.
    NotInstalled,
    /// It waits itself.
    Waiting,
    /// It was refused: its manifest, its content's references, or its library.
    Refused,
    /// It closes an import cycle: the cycle's path, from the waiting package round to it again.
    Cycle(Vec<String>),
    /// A dependency (`[[dependency]]`) the package's library cannot do without (src/plugin.rs).
    Required,
}

/// A package another needs and cannot have, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Missing {
    pub name: String,
    pub why: Why,
}

impl Missing {
    /// The reason in English, for the command line and the log.
    pub fn describe(&self) -> String {
        let name = &self.name;
        match &self.why {
            Why::NotInstalled => format!("`{name}` is not installed"),
            Why::Waiting => format!("`{name}` waits"),
            Why::Refused => format!("`{name}` was refused"),
            Why::Cycle(path) => format!("`{name}` closes an import cycle: {}", path.join(" -> ")),
            Why::Required => format!("`{name}` is not installed, and its library needs it"),
        }
    }

    /// The reason's word in JSON: `not-installed`, `waiting`, `refused`, or `cycle`.
    pub fn word(&self) -> &'static str {
        match self.why {
            Why::NotInstalled => "not-installed",
            Why::Waiting => "waiting",
            Why::Refused => "refused",
            Why::Cycle(_) => "cycle",
            Why::Required => "required",
        }
    }
}

/// What `scan` found: the active packages, each after the packages it imports (and otherwise by name); the waiting
/// ones with what they miss; and the refused ones, by name, with why.
#[derive(Default)]
pub struct Scan {
    pub active: Vec<Package>,
    pub waiting: Vec<(Package, Vec<Missing>)>,
    pub refused: Vec<(String, String)>,
}

/// Every package in `dir`, each with its status (`Scan`). Only a directory that cannot be read is an error.
pub fn scan(root: &Path, dir: &Path) -> Result<Scan, String> {
    let (gathered, refused) = gather(root, dir)?;
    Ok(resolve_all(gathered, refused))
}

/// A package as read, with its demos' timeline and audio references as written.
type Gathered = (Package, Vec<(String, String)>);

/// Refused packages, by name, each with why.
type Refusals = Vec<(String, String)>;

/// Reads every manifest of `dir`, by directory name: the packages that read, and the directories that did not,
/// each with the error.
fn gather(root: &Path, dir: &Path) -> Result<(Vec<Gathered>, Refusals), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("packages: read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("manifest.toml").is_file())
        .collect();
    entries.sort();
    let mut gathered = Vec::new();
    let mut refused = Vec::new();
    for entry in entries {
        match read(root, &entry) {
            Ok(package) => gathered.push(package),
            Err(e) => {
                let name = entry.file_name().unwrap_or_default().to_string_lossy();
                refused.push((name.into_owned(), e));
            }
        }
    }
    Ok((gathered, refused))
}

/// What the check decided for a package, as its importers see it.
#[derive(Clone, Copy, PartialEq)]
enum State {
    Active,
    Waiting,
    Refused,
}

/// Decides each gathered package's status, taking, by name, a package whose imports are all decided (a package
/// that is not installed, or itself, counts as decided); when none is, the pending packages hold a cycle, whose
/// packages wait.
fn resolve_all(mut pending: Vec<Gathered>, refused: Refusals) -> Scan {
    let mut decided: BTreeMap<String, State> = refused
        .iter()
        .map(|(name, _)| (name.clone(), State::Refused))
        .collect();
    let installed: Vec<String> = pending.iter().map(|(p, _)| p.name.clone()).collect();
    for (package, _) in &mut pending {
        for dependency in &mut package.dependencies {
            dependency.available = installed.contains(&dependency.name);
        }
    }
    let mut scan = Scan {
        refused,
        ..Scan::default()
    };
    while !pending.is_empty() {
        let is_pending = |name: &str| pending.iter().any(|(p, _)| p.name == name);
        let ready = pending.iter().position(|(p, _)| {
            p.orders()
                .all(|i| i == &p.name || decided.contains_key(i) || !is_pending(i))
        });
        let Some(i) = ready else {
            wait_on_cycle(&mut pending, &mut decided, &mut scan);
            continue;
        };
        let (mut package, references) = pending.remove(i);
        for optional in &mut package.optional_imports {
            optional.available = decided.get(&optional.name) == Some(&State::Active);
        }
        let mut missing = unavailable(&package, &decided, &pending);
        missing.extend(unavailable_dependencies(&package, &decided));
        let name = package.name.clone();
        let state = take(package, &references, missing, &mut scan);
        decided.insert(name, state);
    }
    scan
}

/// The imports of `package` it cannot have, among those decided or not installed (a pending one is neither).
fn unavailable(
    package: &Package,
    decided: &BTreeMap<String, State>,
    pending: &[Gathered],
) -> Vec<Missing> {
    let mut missing = Vec::new();
    for name in &package.imports {
        let why = if name == &package.name {
            Why::Cycle(vec![name.clone(), name.clone()])
        } else {
            match decided.get(name) {
                Some(State::Active) => continue,
                Some(State::Waiting) => Why::Waiting,
                Some(State::Refused) => Why::Refused,
                None if pending.iter().any(|(p, _)| &p.name == name) => continue,
                None => Why::NotInstalled,
            }
        };
        missing.push(Missing {
            name: name.clone(),
            why,
        });
    }
    missing
}

/// The dependencies a package without a library waits on: those unavailable (a package with a library decides in
/// its negotiation).
fn unavailable_dependencies(package: &Package, decided: &BTreeMap<String, State>) -> Vec<Missing> {
    if package.library.is_some() {
        return Vec::new();
    }
    let refused = |name: &str| decided.get(name) == Some(&State::Refused);
    package
        .dependencies
        .iter()
        .filter(|d| !d.available)
        .map(|d| Missing {
            name: d.name.clone(),
            why: if refused(&d.name) {
                Why::Refused
            } else {
                Why::NotInstalled
            },
        })
        .collect()
}

/// Records a package whose imports are all decided: waiting when it misses one, else active once its demos and
/// fields resolve against the active packages before it, else refused with the error.
fn take(
    mut package: Package,
    references: &[(String, String)],
    missing: Vec<Missing>,
    scan: &mut Scan,
) -> State {
    if !missing.is_empty() {
        scan.waiting.push((package, missing));
        return State::Waiting;
    }
    match resolve_references(&mut package, references, &scan.active) {
        Ok(()) => {
            scan.active.push(package);
            State::Active
        }
        Err(e) => {
            scan.refused.push((package.name, e));
            State::Refused
        }
    }
}

/// `package`'s demos' timeline and audio and its fields, resolved to full keys against `active` (its imports among
/// them).
fn resolve_references(
    package: &mut Package,
    references: &[(String, String)],
    active: &[Package],
) -> Result<(), String> {
    for (n, (timeline, audio)) in references.iter().enumerate() {
        let fail = |e: String| {
            format!(
                "packages: {}: demo `{}`: {e}",
                package.manifest, package.demos[n].key
            )
        };
        let (timeline, audio) = (
            resolve(package, active, timeline).map_err(fail)?,
            resolve(package, active, audio).map_err(fail)?,
        );
        (package.demos[n].timeline, package.demos[n].audio) = (timeline, audio);
    }
    fields::resolve_fields(package, active)
}

/// Takes the packages of one cycle among `pending` (none of which has all its imports decided): each waits on the
/// next, with the cycle's path from it, and on any other import already unavailable.
fn wait_on_cycle(
    pending: &mut Vec<Gathered>,
    decided: &mut BTreeMap<String, State>,
    scan: &mut Scan,
) {
    let path: Vec<String> = cycle(pending.iter().map(|(p, _)| p))
        .into_iter()
        .map(String::from)
        .collect();
    let members = &path[..path.len() - 1];
    // What each misses, while every member is still pending (so another member is not counted twice).
    let mut taken = Vec::new();
    for (j, name) in members.iter().enumerate() {
        let Some((package, _)) = pending.iter().find(|(p, _)| &p.name == name) else {
            continue;
        };
        // Its path starts at it and comes round to it again.
        let mut round: Vec<String> = members[j..].iter().chain(&members[..j]).cloned().collect();
        round.push(name.clone());
        let next = Missing {
            name: round[1].clone(),
            why: Why::Cycle(round),
        };
        let mut missing = vec![next];
        missing.extend(unavailable(package, decided, pending));
        taken.push((name, missing));
    }
    for (name, missing) in taken {
        let Some(i) = pending.iter().position(|(p, _)| &p.name == name) else {
            continue;
        };
        let (package, _) = pending.remove(i);
        decided.insert(name.clone(), State::Waiting);
        scan.waiting.push((package, missing));
    }
}

/// A cycle among `pending` packages (through imports and installed optional imports), none of which has all its
/// imports taken: its names in order, the first again at the end.
fn cycle<'a>(pending: impl Iterator<Item = &'a Package> + Clone) -> Vec<&'a str> {
    let find = |name: &str| pending.clone().find(|p| p.name == name);
    let mut path: Vec<&Package> = pending.clone().take(1).collect();
    loop {
        // Each pending package imports a pending one; follow it until a package comes round again.
        let last = path[path.len() - 1];
        let Some(next) = last.orders().find_map(|i| find(i)) else {
            return path.iter().map(|p| p.name.as_str()).collect();
        };
        if let Some(start) = path.iter().position(|p| p.name == next.name) {
            let mut names: Vec<&str> = path[start..].iter().map(|p| p.name.as_str()).collect();
            names.push(&next.name);
            return names;
        }
        path.push(next);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{directory, manifest};
    use super::*;

    fn names(packages: &[Package]) -> Vec<&str> {
        packages.iter().map(|p| p.name.as_str()).collect()
    }

    /// The waiting packages' names with what each misses.
    fn waiting(scan: &Scan) -> Vec<(&str, Vec<Missing>)> {
        scan.waiting
            .iter()
            .map(|(p, m)| (p.name.as_str(), m.clone()))
            .collect()
    }

    fn missing(name: &str, why: Why) -> Missing {
        Missing {
            name: name.into(),
            why,
        }
    }

    #[test]
    fn a_missing_import_makes_its_importer_wait() {
        let dir = directory(
            "missing",
            &[
                ("a", &manifest("a", "\"c\"", "")),
                ("b", &manifest("b", "", "")),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["b"]);
        assert_eq!(
            waiting(&scan),
            [("a", vec![missing("c", Why::NotInstalled)])]
        );
        assert!(scan.refused.is_empty());
    }

    #[test]
    fn an_importer_of_a_waiting_package_waits_on_it() {
        let dir = directory(
            "chain",
            &[
                ("a", &manifest("a", "\"b\"", "")),
                ("b", &manifest("b", "\"c\", \"b\"", "")),
                ("d", &manifest("d", "", "")),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["d"]);
        let b = vec![
            missing("c", Why::NotInstalled),
            missing("b", Why::Cycle(vec!["b".into(), "b".into()])),
        ];
        assert_eq!(
            waiting(&scan),
            [("b", b), ("a", vec![missing("b", Why::Waiting)])]
        );
    }

    #[test]
    fn a_cycle_waits_with_its_path() {
        // `a` imports the cycle and is not part of it; `d` is outside it.
        let dir = directory(
            "cycle",
            &[
                ("a", &manifest("a", "\"b\"", "")),
                ("b", &manifest("b", "\"c\"", "")),
                ("c", &manifest("c", "\"b\", \"x\"", "")),
                ("d", &manifest("d", "", "")),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["d"]);
        let path = |p: &[&str]| Why::Cycle(p.iter().map(|s| s.to_string()).collect());
        assert_eq!(
            waiting(&scan),
            [
                ("b", vec![missing("c", path(&["b", "c", "b"]))]),
                (
                    "c",
                    vec![
                        missing("b", path(&["c", "b", "c"])),
                        missing("x", Why::NotInstalled)
                    ]
                ),
                ("a", vec![missing("b", Why::Waiting)]),
            ]
        );
        assert!(scan.waiting[0].1[0].describe().contains("b -> c -> b"));
    }

    #[test]
    fn an_unreadable_manifest_is_refused_by_its_directory() {
        let dir = directory(
            "unreadable",
            &[
                ("a", "name = \"a\"\nnot toml"),
                ("b", &manifest("b", "\"a\"", "")),
                ("c", &manifest("c", "", "")),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["c"]);
        assert_eq!(scan.refused.len(), 1);
        assert_eq!(scan.refused[0].0, "a");
        assert!(scan.refused[0].1.contains("parse"), "{}", scan.refused[0].1);
        assert_eq!(waiting(&scan), [("b", vec![missing("a", Why::Refused)])]);
    }

    #[test]
    fn a_missing_dependency_makes_only_a_package_without_code_wait() {
        let needs = |name: &str| format!("\n[[dependency]]\nname = \"{name}\"\n");
        let library = "library = \"x\"\nnegotiate = \"x_negotiate\"\n";
        let dir = directory(
            "dependency",
            &[
                ("a", &(manifest("a", "", "") + &needs("x"))),
                ("b", &(manifest("b", "", "") + library + &needs("x"))),
                ("c", &(manifest("c", "", "") + &needs("b"))),
                // A dependency may import its dependent: it orders nothing.
                ("d", &(manifest("d", "\"e\"", "") + &needs("x"))),
                ("e", &(manifest("e", "", "") + library + &needs("d"))),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["b", "c", "e"]);
        assert_eq!(
            waiting(&scan),
            [
                ("a", vec![missing("x", Why::NotInstalled)]),
                ("d", vec![missing("x", Why::NotInstalled)])
            ]
        );
        let b = &scan.active[0].dependencies[0];
        assert_eq!((b.name.as_str(), b.available), ("x", false));
        assert!(scan.active[2].dependencies[0].available);
    }

    #[test]
    fn an_optional_import_orders_its_importer_and_never_makes_it_wait() {
        let optional = |names: &str| format!("optional-import = [{names}]\n");
        let dir = directory(
            "optional",
            &[
                // `b` is active, `x` not installed, `w` waits: `a` comes after `b` and `w`, and loads.
                (
                    "a",
                    &(manifest("a", "", "") + &optional("\"b\", \"x\", \"w\"")),
                ),
                ("b", &manifest("b", "", "\"k\"")),
                // A cycle through an optional import waits, as an import cycle does.
                ("c", &(manifest("c", "", "") + &optional("\"d\""))),
                ("d", &manifest("d", "\"c\"", "")),
                ("e", &(manifest("e", "\"b\"", "") + &optional("\"b\""))),
                ("w", &manifest("w", "\"nowhere\"", "")),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["b", "a"]);
        let a = &scan.active[1];
        let available: Vec<(&str, bool)> = a
            .optional_imports
            .iter()
            .map(|o| (o.name.as_str(), o.available))
            .collect();
        assert_eq!(available, [("b", true), ("x", false), ("w", false)]);
        assert_eq!(resolve(a, &scan.active, "b.k").unwrap(), "b.k");
        let absent = resolve(a, &scan.active, "x.k").unwrap_err();
        assert!(
            absent.contains("optional import `x`, which is not available"),
            "{absent}"
        );
        let waiting: Vec<&str> = scan.waiting.iter().map(|(p, _)| p.name.as_str()).collect();
        assert_eq!(waiting, ["w", "c", "d"]);
        assert!(matches!(scan.waiting[1].1[0].why, Why::Cycle(_)));
        assert_eq!(scan.refused.len(), 1);
        assert!(
            scan.refused[0].1.contains("also an import"),
            "{}",
            scan.refused[0].1
        );
    }

    #[test]
    fn a_reference_that_does_not_resolve_refuses_only_its_package() {
        let demo = "[[provides]]\ntype = \"demo\"\nkey = \"v\"\ntitle = \"V\"\ntimeline = \"b.hidden\"\naudio = \"a\"\n";
        let dir = directory(
            "unresolved",
            &[
                ("a", &(manifest("a", "\"b\"", "") + demo)),
                ("b", &manifest("b", "", "")),
            ],
        );
        let scan = scan(&dir, &dir).unwrap();
        assert_eq!(names(&scan.active), ["b"]);
        assert_eq!(scan.refused[0].0, "a");
        assert!(scan.refused[0].1.contains("does not export"));
    }
}
