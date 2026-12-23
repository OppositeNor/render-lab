//! A package supplies client-specific instructions as data. Preview and copy never execute them.

use super::{string, strings};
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
    pub fn preview(&self, package: &str, executable: &str) -> Option<String> {
        let launch = self.launch(package, executable);
        let Some(key) = &self.prompt else {
            return Some(launch);
        };
        let instructions = crate::i18n::try_package_text(package, key)?;
        Some(format!("{instructions}\n\n{launch}"))
    }

    fn launch(&self, package: &str, executable: &str) -> String {
        let id = format!("{package}.{}", self.tool);
        match &self.format {
            Format::Command(words) => {
                let path = crate::platform::clipboard::quote(executable);
                format!("{} {path} tool {id}", words.join(" "))
            }
            Format::Json(path) => {
                let mut value = serde_json::json!({"command": executable, "args": ["tool", id]});
                for key in path.iter().rev() {
                    value = serde_json::json!({(key): value});
                }
                value.to_string()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packages::tests::{directory, manifest, refusal};

    #[test]
    fn previews_preserve_the_executable_and_qualified_key() {
        let exe = "/test/my lab's copy/render-lab";
        let mut integration = Integration {
            key: "client".into(),
            title: "client-label".into(),
            prompt: None,
            tool: "run".into(),
            format: Format::Json(vec!["servers".into(), "demo".into()]),
        };
        let json: serde_json::Value =
            serde_json::from_str(&integration.launch("lab", exe)).unwrap();
        assert_eq!(
            json["servers"]["demo"],
            serde_json::json!({"command":exe,"args":["tool","lab.run"]})
        );
        integration.format = Format::Command(vec!["register".into(), "--".into()]);
        let command = integration.launch("lab", exe);
        #[cfg(unix)]
        assert_eq!(
            command,
            r"register -- '/test/my lab'\''s copy/render-lab' tool lab.run"
        );
        #[cfg(windows)]
        assert_eq!(
            command,
            "register -- '/test/my lab''s copy/render-lab' tool lab.run"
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
}
