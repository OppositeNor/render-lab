//! A package supplies client-specific instructions as data. Preview and copy never execute them.

use super::{string, strings};
use std::path::{Path, PathBuf};
use toml_edit::Table;

pub struct Integration {
    pub key: String,
    pub title: String,
    pub tool: String,
    pub format: Format,
    pub prompt: Option<String>,
}

pub enum Format {
    Command(Vec<String>),
    Json(Vec<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewError {
    MissingPrompt,
    InvalidPath,
}

pub const KEYS: &[&str] = &[
    "type",
    "key",
    "title-text",
    "prompt-text",
    "tool",
    "command",
    "json-path",
];

pub fn read(
    entry: &Table,
    previous: &[Integration],
    fail: &dyn Fn(String) -> String,
) -> Result<Integration, String> {
    let field = |name| {
        string(entry, name, fail)?.ok_or_else(|| fail(format!("an integration needs `{name}`")))
    };
    let key = field("key")?;
    if !super::valid_name(&key) || previous.iter().any(|i| i.key == key) {
        return Err(fail(format!(
            "invalid or duplicate integration key `{key}`"
        )));
    }
    let format = match (
        entry.contains_key("command"),
        entry.contains_key("json-path"),
    ) {
        (true, false) => {
            // Only plain command words are joined. The platform quotes the executable path separately.
            let words = strings(entry, "command", fail)?;
            if words.is_empty()
                || words.iter().any(|word| {
                    word.is_empty()
                        || !word
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
                })
            {
                return Err(fail(format!(
                    "integration `{key}` needs plain command words"
                )));
            }
            Format::Command(words)
        }
        (false, true) => {
            let path = strings(entry, "json-path", fail)?;
            if path.len() > 16
                || path
                    .iter()
                    .any(|part| part.is_empty() || part.chars().any(char::is_control))
            {
                return Err(fail(format!(
                    "integration `{key}` needs a JSON path of at most 16 nonempty keys"
                )));
            }
            Format::Json(path)
        }
        _ => {
            return Err(fail(format!(
                "integration `{key}` needs either `command` or `json-path`"
            )));
        }
    };
    Ok(Integration {
        key,
        title: field("title-text")?,
        prompt: string(entry, "prompt-text", fail)?,
        tool: field("tool")?,
        format,
    })
}

impl Integration {
    pub fn preview(&self, package: &str, executable: &str) -> Result<String, PreviewError> {
        let root = if crate::resources::root_explicit() {
            Some(absolute(crate::resources::root())?)
        } else {
            None
        };
        let packages = std::env::var_os("RENDER_LAB_PACKAGES")
            .map(PathBuf::from)
            .map(|path| absolute(&path))
            .transpose()?;
        self.preview_paths(package, executable, root.as_deref(), packages.as_deref())
    }

    fn preview_paths(
        &self,
        package: &str,
        executable: &str,
        root: Option<&Path>,
        packages: Option<&Path>,
    ) -> Result<String, PreviewError> {
        let root = root.map(path_text).transpose()?;
        let packages = packages.map(path_text).transpose()?;
        let launch = self.launch(package, executable, root, packages);
        let Some(key) = &self.prompt else {
            return Ok(self.with_environment_hint(launch, packages));
        };
        let instructions =
            crate::i18n::try_package_text(package, key).ok_or(PreviewError::MissingPrompt)?;
        Ok(self.with_environment_hint(format!("{instructions}\n\n{launch}"), packages))
    }

    /// A JSON client can carry an environment object; a command preview must name the setting instead.
    fn with_environment_hint(&self, mut text: String, packages: Option<&str>) -> String {
        if let (Format::Command(_), Some(packages)) = (&self.format, packages) {
            text.push_str("\n\n");
            text.push_str(&crate::i18n::tr_with(
                "packages-integration_env",
                crate::i18n::args!(name = "RENDER_LAB_PACKAGES", value = packages),
            ));
        }
        text
    }

    fn launch(
        &self,
        package: &str,
        executable: &str,
        root: Option<&str>,
        packages: Option<&str>,
    ) -> String {
        let id = format!("{package}.{}", self.tool);
        match &self.format {
            Format::Command(words) => {
                let path = crate::platform::clipboard::quote(executable);
                let root = root
                    .map(|root| format!(" --root {}", crate::platform::clipboard::quote(root)))
                    .unwrap_or_default();
                format!("{} {path}{root} tool {id}", words.join(" "))
            }
            Format::Json(path) => {
                let mut args = Vec::new();
                if let Some(root) = root {
                    args.extend(["--root".into(), root.to_owned()]);
                }
                args.extend(["tool".into(), id]);
                let mut value = serde_json::json!({
                    "command": executable,
                    "args": args,
                });
                if let Some(packages) = packages {
                    value["env"] = serde_json::json!({
                        "RENDER_LAB_PACKAGES": packages,
                    });
                }
                for key in path.iter().rev() {
                    value = serde_json::json!({(key): value});
                }
                value.to_string()
            }
        }
    }
}

fn absolute(path: &Path) -> Result<PathBuf, PreviewError> {
    std::path::absolute(path).map_err(|_| PreviewError::InvalidPath)
}

fn path_text(path: &Path) -> Result<&str, PreviewError> {
    path.to_str().ok_or(PreviewError::InvalidPath)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::tests::{directory, manifest, refusal};

    #[test]
    fn previews_preserve_the_executable_and_qualified_key() {
        let exe = "/test/my lab's copy/render-lab";
        let root = "/test/lab root";
        let packages = "/test/built packages";
        let mut integration = Integration {
            key: "client".into(),
            title: "client-label".into(),
            prompt: None,
            tool: "run".into(),
            format: Format::Json(vec!["servers".into(), "demo".into()]),
        };
        let json: serde_json::Value =
            serde_json::from_str(&integration.launch("lab", exe, Some(root), Some(packages)))
                .unwrap();
        assert_eq!(
            json["servers"]["demo"],
            serde_json::json!({
                "command": exe,
                "args": ["--root", "/test/lab root", "tool", "lab.run"],
                "env": {"RENDER_LAB_PACKAGES": "/test/built packages"},
            })
        );
        let json: serde_json::Value =
            serde_json::from_str(&integration.launch("lab", exe, Some(root), None)).unwrap();
        assert_eq!(
            json["servers"]["demo"],
            serde_json::json!({
                "command": exe,
                "args": ["--root", "/test/lab root", "tool", "lab.run"],
            })
        );
        let json: serde_json::Value =
            serde_json::from_str(&integration.launch("lab", exe, None, None)).unwrap();
        assert_eq!(
            json["servers"]["demo"],
            serde_json::json!({
                "command": exe,
                "args": ["tool", "lab.run"],
            })
        );
        integration.format = Format::Command(vec!["register".into(), "--".into()]);
        let command = integration.launch("lab", exe, Some(root), Some(packages));
        #[cfg(unix)]
        assert_eq!(
            command,
            r"register -- '/test/my lab'\''s copy/render-lab' --root '/test/lab root' tool lab.run"
        );
        #[cfg(windows)]
        assert_eq!(
            command,
            "register -- '/test/my lab''s copy/render-lab' --root '/test/lab root' tool lab.run"
        );
    }

    #[test]
    fn integration_rejects_unknown_tools_and_ambiguous_formats() {
        let entry = "\n[[provides]]\ntype = \"integration\"\nkey = \"client\"\ntitle-text = \"title\"\ntool = \"unknown\"\n";
        for (extra, reason) in [
            ("json-path = []", "unknown tool"),
            ("command = [\"add\"]\njson-path = []", "either"),
            ("command = [\"add;exit\"]", "plain command words"),
            ("", "either"),
        ] {
            let source = manifest("a", "", "") + entry + extra;
            let dir = directory("integration", &[("a", &source)]);
            assert!(refusal(&dir).contains(reason));
        }
    }

    #[test]
    fn command_preview_names_a_package_override() {
        let integration = Integration {
            key: "client".into(),
            title: "client-label".into(),
            prompt: None,
            tool: "run".into(),
            format: Format::Command(vec!["register".into()]),
        };
        let preview = integration
            .preview_paths(
                "lab",
                "/test/render-lab",
                Some(Path::new("/test/root")),
                Some(Path::new("/test/built packages")),
            )
            .unwrap();
        assert!(
            preview.contains("RENDER_LAB_PACKAGES=/test/built packages"),
            "{preview}"
        );
        assert!(preview.contains("--root '/test/root'"), "{preview}");
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_setup_paths_are_rejected() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let integration = Integration {
            key: "client".into(),
            title: "client-label".into(),
            prompt: None,
            tool: "run".into(),
            format: Format::Json(vec![]),
        };
        let path = Path::new(OsStr::from_bytes(b"/tmp/\xff"));
        assert!(matches!(
            integration.preview_paths("lab", "/test/render-lab", Some(path), None),
            Err(PreviewError::InvalidPath)
        ));
        assert!(matches!(
            integration.preview_paths("lab", "/test/render-lab", None, Some(path)),
            Err(PreviewError::InvalidPath)
        ));
    }
}
