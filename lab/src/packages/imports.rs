//! A manifest's `[import]`: the packages it imports (`required`), and those it uses when they are installed
//! (`optional`).

use super::{Dependency, check_listed, strings, strings_or_empty};

/// A manifest's `[import]` table (or inline table): its `required` list, and its `optional` list, empty when it is
/// left out.
pub(super) fn read_imports(
    table: &toml_edit::Table,
    fail: &dyn Fn(String) -> String,
) -> Result<(Vec<String>, Vec<String>), String> {
    let item = table.get("import").ok_or_else(|| {
        fail("`[import]` is missing (its `required` list, which may be empty, and `optional`, if given)".into())
    })?;
    let import = match (item.as_table(), item.as_inline_table()) {
        (Some(import), _) => import.clone(),
        (None, Some(inline)) => inline.clone().into_table(),
        (None, None) => {
            return Err(fail(
                "`import` is a table: `required` and `optional`".into(),
            ));
        }
    };
    let fail = |message: String| fail(format!("`[import]`: {message}"));
    if let Some((key, _)) = import
        .iter()
        .find(|(key, _)| !["required", "optional"].contains(key))
    {
        return Err(fail(format!(
            "unknown key `{key}` (it has required, optional)"
        )));
    }
    Ok((
        strings(&import, "required", &fail)?,
        strings_or_empty(&import, "optional", &fail)?,
    ))
}

/// A manifest's optional imports (`[import]`'s `optional`): each a package's name, once, neither the package itself
/// nor one it imports or depends on.
pub(super) fn read_optional_imports(
    listed: Vec<String>,
    (name, imports, dependencies): (&str, &[String], &[Dependency]),
    fail: &dyn Fn(String) -> String,
) -> Result<Vec<Dependency>, String> {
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
        // letter), beside what `Import* std` and the imports package name (`lamlet::taken`).
        let (binding, lamlet_taken) = (
            crate::pipeline::lamlet::camel(optional),
            crate::pipeline::lamlet::taken,
        );
        let clash = listed[..i]
            .iter()
            .any(|other| crate::pipeline::lamlet::camel(other) == binding);
        if !binding.starts_with(|c: char| c.is_ascii_lowercase()) || lamlet_taken(&binding) || clash
        {
            return Err(fail(format!(
                "optional import `{optional}`: its Lamlet binding `{binding}` starts with a digit or is taken (by Lamlet's std or its `true` and `false`, `key`, or another optional import)"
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

#[cfg(test)]
mod tests {
    use super::super::scan;
    use super::super::tests::{directory, refusal};

    #[test]
    fn imports_are_a_table_of_required_and_optional() {
        let head = |name: &str| {
            format!("name = \"{name}\"\nauthor = \"a\"\nlicense = \"MIT\"\nexport = []\n")
        };
        let dir = directory(
            "import-table",
            &[
                (
                    "a",
                    &(head("a") + "\n[import]\nrequired = [\"b\"]\noptional = [\"c\"]\n"),
                ),
                ("b", &(head("b") + "import = { required = [] }\n")),
                ("c", &(head("c") + "import.required = []\n")),
            ],
        );
        let packages = scan(&dir, &dir).unwrap().active;
        let a = packages.iter().find(|p| p.name == "a").unwrap();
        assert_eq!(a.imports, ["b"]);
        assert_eq!(a.optional_imports[0].name, "c");
        // The old keys, a missing `[import]`, and an unknown key in it are refused.
        for (test, manifest, error) in [
            (
                "import-list",
                head("a") + "import = [\"b\"]\n",
                "`import` is a table",
            ),
            ("import-missing", head("a"), "`[import]` is missing"),
            (
                "import-unknown",
                head("a") + "[import]\nrequired = []\nmaybe = []\n",
                "unknown key `maybe`",
            ),
            (
                "import-old-optional",
                head("a") + "import.required = []\noptional-import = []\n",
                "unknown key `optional-import`",
            ),
        ] {
            let error_is = refusal(&directory(test, &[("a", &manifest)]));
            assert!(error_is.contains(error), "{test}: {error_is}");
        }
    }
}
