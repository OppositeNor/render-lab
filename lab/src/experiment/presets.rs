//! The experiments the viewer offers (the package's and the user's own), and an experiment's file read and written.

use super::*;

/// Where an experiment file comes from.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// A package's `experiment/<name>` resource.
    Shipped(String),
    /// A file of the user's.
    User(PathBuf),
}

/// An experiment the Experiments tab offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub name: String,
    pub source: Source,
}

impl Preset {
    pub fn load(&self) -> Result<Experiment> {
        let (text, at) = match &self.source {
            Source::Shipped(id) => (
                crate::script::data::resource_toml(id).map_err(anyhow::Error::msg)?,
                id.clone(),
            ),
            Source::User(path) => (file_toml(path)?, path.display().to_string()),
        };
        Experiment::parse(&text).with_context(|| at)
    }
}

/// The folder of the user's experiments for `investigation`:
/// `$XDG_CONFIG_HOME/render-lab/experiments/<engine>/<feature>`.
pub fn user_dir(investigation: &'static dyn Investigation) -> Option<PathBuf> {
    let config = crate::config::Config::default_path()?;
    Some(
        config
            .parent()?
            .join("experiments")
            .join(investigation.path()),
    )
}

/// The experiments for the current investigation: its package's
/// (`experiment/<name>` resources), then the user's.
pub fn presets() -> Vec<Preset> {
    let current = investigation::current();
    let mut out = Vec::new();
    if let Some(package) = current.package() {
        let prefix = format!("{package}.experiment/");
        for resource in crate::resources::all() {
            if let Some(name) = resource.id().strip_prefix(&prefix) {
                out.push(Preset {
                    name: name.to_string(),
                    source: Source::Shipped(resource.id().to_string()),
                });
            }
        }
    }
    if let Some(dir) = user_dir(current) {
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .map(|d| {
                d.filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.extension().is_some_and(|x| x == "toml"))
                    .collect()
            })
            .unwrap_or_default();
        files.sort();
        for path in files {
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.push(Preset {
                name,
                source: Source::User(path),
            });
        }
    }
    out
}

/// Save `experiment` among the user's experiments; the path written.
pub fn save_user(experiment: &Experiment) -> Result<PathBuf> {
    write(&user_file(&experiment.name)?, experiment)
}

/// The file an experiment named `name` is saved to among the user's (it may not exist).
pub fn user_file(name: &str) -> Result<PathBuf> {
    let dir = user_dir(investigation::current())
        .context("no settings folder (XDG_CONFIG_HOME or HOME)")?;
    Ok(dir.join(format!("{}.toml", file_name(name))))
}

/// Write `experiment` to `path` (its folder made), through a temporary file.
pub fn write(path: &Path, experiment: &Experiment) -> Result<PathBuf> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, experiment.to_toml())
        .with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("rename to {}", path.display()))?;
    Ok(path.to_path_buf())
}

/// Read an experiment: a file, or a package's resource by full key
/// (`godot_voxelgi.experiment/bias`).
pub fn load(at: &str) -> Result<Experiment> {
    Experiment::parse(&source_toml(at)?).with_context(|| at.to_string())
}

/// An experiment's TOML: a file's (a `.lam` file's binding), or a package's resource's by full key.
pub fn source_toml(at: &str) -> Result<String> {
    let path = Path::new(at);
    if path.exists() {
        return file_toml(path);
    }
    match crate::resources::find(at) {
        Some(_) => crate::script::data::resource_toml(at).map_err(anyhow::Error::msg),
        None => bail!("no experiment file or resource `{at}`"),
    }
}

/// An experiment file's text as TOML: a `.lam` file's binding named after the file (`ssao.lam` is `ssao`, as a
/// resource's is after its key, lab/src/script/data.rs), else the file's own text.
pub(super) fn file_toml(path: &Path) -> Result<String> {
    let text = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    if path.extension().is_some_and(|e| e == "lam") {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        let name = lamlet_present::vocab::camel(&[stem]).map_err(anyhow::Error::msg)?;
        return crate::script::data::toml(&path.display().to_string(), &text, &name)
            .map_err(anyhow::Error::msg);
    }
    Ok(text)
}
