//! The full keys a package's references name: its own keys, an import's exports, and an available optional
//! import's (from a Lamlet collection).

use super::{Dependency, Package};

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
                    "`{reference}` names the package `{name}`, which `[import]` does not list"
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
