use std::{
    collections::HashSet,
    fs,
    fs::OpenOptions,
    io::Read,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::source;

const CONFIG_VERSION: u8 = 1;
const CONFIG_PATH: &str = "truespec/config/project.json";
const GLOBAL_CONFIG_VERSION: u8 = 1;
const GLOBAL_CONFIG_LIMIT: usize = 64 * 1024;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectConfig {
    version: u8,
    source: SourceConfig,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceConfig {
    adapter: String,
    path: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GlobalConfig {
    version: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<SourceConfig>,
    #[serde(default)]
    integrations: Vec<String>,
}

impl GlobalConfig {
    pub fn empty() -> Self {
        Self {
            version: GLOBAL_CONFIG_VERSION,
            source: None,
            integrations: Vec::new(),
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let Some(bytes) = read_bounded(path, GLOBAL_CONFIG_LIMIT)? else {
            return Ok(Self::empty());
        };
        let mut config: Self = serde_json::from_slice(&bytes)
            .with_context(|| format!("Invalid TrueSpec global configuration {}", path.display()))?;
        config.normalize()?;
        Ok(config)
    }

    pub fn contents(&self) -> Result<Vec<u8>> {
        let mut config = self.clone();
        config.normalize()?;
        let mut bytes = serde_json::to_vec_pretty(&config)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    #[cfg(test)]
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, self.contents()?)?;
        Ok(())
    }

    #[cfg(test)]
    pub fn set_source(&mut self, adapter: &str, path: &Path) -> Result<()> {
        ensure!(
            source::adapter(adapter).is_some(),
            "Unknown document source adapter: {adapter}"
        );
        if path != Path::new(".") {
            source::check_relative(path)?;
        }
        self.source = Some(SourceConfig {
            adapter: adapter.into(),
            path: path
                .to_str()
                .context("Global source path must be valid UTF-8")?
                .into(),
        });
        Ok(())
    }

    pub fn source(&self) -> Option<&SourceConfig> {
        self.source.as_ref()
    }

    pub fn resolve_source(
        &self,
        root: &Path,
        requested_adapter: Option<&str>,
        requested_path: Option<&Path>,
    ) -> Result<ProjectConfig> {
        let adapter = requested_adapter
            .and_then(source::adapter)
            .or_else(|| {
                requested_adapter
                    .is_none()
                    .then(|| {
                        self.source()
                            .and_then(|source| crate::source::adapter(&source.adapter))
                    })
                    .flatten()
            })
            .unwrap_or_else(|| source::detect(root));
        if let Some(id) = requested_adapter {
            ensure!(adapter.id() == id, "Unknown document source adapter: {id}");
        }
        let path = requested_path
            .or_else(|| {
                requested_adapter
                    .is_none()
                    .then(|| self.source().map(|source| Path::new(&source.path)))
                    .flatten()
            })
            .unwrap_or_else(|| adapter.default_path());
        ProjectConfig::new(root, adapter.id(), path)
    }

    pub fn set_resolved_source(&mut self, source: &ProjectConfig) {
        self.source = Some(source.source.clone());
    }

    pub fn integrations(&self) -> &[String] {
        &self.integrations
    }

    pub fn set_integrations<I, S>(&mut self, integrations: I)
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut seen = HashSet::new();
        self.integrations = integrations
            .into_iter()
            .map(|integration| integration.as_ref().to_owned())
            .filter(|integration| seen.insert(integration.clone()))
            .collect();
    }

    fn normalize(&mut self) -> Result<()> {
        ensure!(
            self.version == GLOBAL_CONFIG_VERSION,
            "Unsupported TrueSpec global configuration version {}",
            self.version
        );
        if let Some(source) = &self.source {
            ensure!(
                crate::source::adapter(&source.adapter).is_some(),
                "Unknown document source adapter: {}",
                source.adapter
            );
            if Path::new(&source.path) != Path::new(".") {
                crate::source::check_relative(Path::new(&source.path))?;
            }
        }
        ensure!(
            self.integrations
                .iter()
                .all(|integration| !integration.is_empty()),
            "Global integration IDs must not be empty"
        );
        let integrations = std::mem::take(&mut self.integrations);
        self.set_integrations(integrations);
        Ok(())
    }
}

impl ProjectConfig {
    pub fn initialize(
        root: &Path,
        requested_adapter: Option<&str>,
        requested_path: Option<&Path>,
    ) -> Result<Self> {
        if requested_adapter.is_none() && requested_path.is_none() && Self::path(root).is_file() {
            return Self::load(root);
        }
        let existing = Self::load(root).ok();
        let adapter = requested_adapter
            .and_then(source::adapter)
            .or_else(|| {
                requested_adapter
                    .is_none()
                    .then(|| existing.as_ref().map(Self::adapter))
                    .flatten()
            })
            .unwrap_or_else(|| source::detect(root));
        if let Some(id) = requested_adapter {
            ensure!(adapter.id() == id, "Unknown document source adapter: {id}");
        }
        let path = requested_path
            .or_else(|| {
                (requested_adapter.is_none())
                    .then(|| existing.as_ref().map(Self::source_path))
                    .flatten()
            })
            .unwrap_or_else(|| adapter.default_path());
        Self::new(root, adapter.id(), path)
    }

    pub fn repository_root() -> Result<PathBuf> {
        let root = std::env::current_dir()?.canonicalize()?;
        ensure!(
            root.join(".git")
                .symlink_metadata()
                .is_ok_and(|metadata| !metadata.file_type().is_symlink()),
            "Run `truespec init` from the repository root."
        );
        Ok(root)
    }

    pub fn new(root: &Path, adapter: &str, path: &Path) -> Result<Self> {
        ensure!(
            source::adapter(adapter).is_some(),
            "Unknown document source adapter: {adapter}"
        );
        let path = source::validate_source_path(root, path)?;
        Ok(Self {
            version: CONFIG_VERSION,
            source: SourceConfig {
                adapter: adapter.into(),
                path,
            },
        })
    }

    pub fn load(root: &Path) -> Result<Self> {
        let path = Self::path(root);
        let bytes = fs::read(&path).with_context(|| format!("Cannot read {}", path.display()))?;
        let config: Self = serde_json::from_slice(&bytes).with_context(|| {
            format!("Invalid TrueSpec project configuration {}", path.display())
        })?;
        config.validate(root)?;
        Ok(config)
    }

    pub fn resolve(root: &Path, global: &GlobalConfig) -> Result<Self> {
        let path = Self::path(root);
        match path.symlink_metadata() {
            Ok(metadata) => {
                ensure!(
                    metadata.is_file() && !metadata.file_type().is_symlink(),
                    "TrueSpec repository configuration must be a regular file"
                );
                Self::load(root)
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                global.resolve_source(root, None, None)
            }
            Err(error) => Err(error).with_context(|| format!("Cannot inspect {}", path.display())),
        }
    }

    #[cfg(test)]
    pub fn save(&self, root: &Path) -> Result<()> {
        self.validate(root)?;
        let path = Self::path(root);
        fs::create_dir_all(
            path.parent()
                .context("Project configuration path has no parent")?,
        )?;
        fs::write(&path, self.contents()?)
            .with_context(|| format!("Cannot write {}", path.display()))
    }

    pub fn contents(&self) -> Result<Vec<u8>> {
        let mut bytes = serde_json::to_vec_pretty(self)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub fn fingerprint(&self) -> Result<String> {
        Ok(format!("{:x}", Sha256::digest(self.contents()?)))
    }

    pub fn path(root: &Path) -> PathBuf {
        root.join(CONFIG_PATH)
    }

    pub fn adapter(&self) -> &'static dyn source::SourceAdapter {
        source::adapter(&self.source.adapter).expect("validated project source adapter")
    }

    pub fn source_path(&self) -> &Path {
        Path::new(&self.source.path)
    }

    fn validate(&self, root: &Path) -> Result<()> {
        ensure!(
            self.version == CONFIG_VERSION,
            "Unsupported TrueSpec project configuration version {}",
            self.version
        );
        ensure!(
            source::adapter(&self.source.adapter).is_some(),
            "Unknown document source adapter: {}",
            self.source.adapter
        );
        let validated = source::validate_source_path(root, Path::new(&self.source.path))?;
        ensure!(
            validated == self.source.path,
            "Project source path must be canonical"
        );
        Ok(())
    }
}

fn read_bounded(path: &Path, limit: usize) -> Result<Option<Vec<u8>>> {
    let metadata = match path.symlink_metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("Cannot inspect {}", path.display()));
        }
    };
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "TrueSpec global configuration must be a regular file"
    );
    ensure!(
        metadata.len() <= limit as u64,
        "TrueSpec global configuration is too large"
    );
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(nix::libc::O_NOFOLLOW);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("Cannot open {}", path.display()))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= limit,
        "TrueSpec global configuration is too large"
    );
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    #[test]
    fn saves_and_loads_versioned_source_configuration() {
        let fixture = root();
        let root = fixture.path().canonicalize().unwrap();
        fs::create_dir(root.join("openspec")).unwrap();
        let config = ProjectConfig::new(&root, "openspec", Path::new("openspec")).unwrap();
        config.save(&root).unwrap();
        assert_eq!(ProjectConfig::load(&root).unwrap(), config);
        assert_eq!(config.adapter().id(), "openspec");
        assert_eq!(config.source_path(), Path::new("openspec"));
        assert!(
            String::from_utf8(config.contents().unwrap())
                .unwrap()
                .ends_with('\n')
        );
    }

    #[test]
    fn rejects_invalid_versions_adapters_and_paths_without_rewriting() {
        let fixture = root();
        let root = fixture.path().canonicalize().unwrap();
        fs::create_dir_all(root.join("truespec/config")).unwrap();
        fs::write(
            ProjectConfig::path(&root),
            r#"{"version":2,"source":{"adapter":"markdown","path":"."}}"#,
        )
        .unwrap();
        assert!(ProjectConfig::load(&root).is_err());
        assert!(ProjectConfig::new(&root, "missing", Path::new(".")).is_err());
        assert!(ProjectConfig::new(&root, "markdown", Path::new("missing")).is_err());
        fs::create_dir_all(root.join("truespec/.state")).unwrap();
        assert!(ProjectConfig::new(&root, "markdown", Path::new("truespec/.state")).is_err());
        assert_eq!(
            fs::read_to_string(ProjectConfig::path(&root)).unwrap(),
            r#"{"version":2,"source":{"adapter":"markdown","path":"."}}"#
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_source_symlinks_that_escape_the_repository() {
        let fixture = root();
        let outside = root();
        let root = fixture.path().canonicalize().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.join("linked")).unwrap();
        assert!(ProjectConfig::new(&root, "markdown", Path::new("linked")).is_err());
    }

    #[test]
    fn detects_sources_and_keeps_existing_configuration() {
        let fixture = root();
        let root = fixture.path().canonicalize().unwrap();
        assert_eq!(
            ProjectConfig::initialize(&root, None, None)
                .unwrap()
                .adapter()
                .id(),
            "markdown"
        );
        fs::create_dir(root.join("openspec")).unwrap();
        let detected = ProjectConfig::initialize(&root, None, None).unwrap();
        assert_eq!(detected.adapter().id(), "openspec");
        detected.save(&root).unwrap();
        fs::remove_dir(root.join("openspec")).unwrap();
        assert!(ProjectConfig::initialize(&root, None, None).is_err());
    }

    #[test]
    fn global_configuration_is_strict_versioned_and_deduplicated() {
        let fixture = root();
        let path = fixture.path().join("config.json");
        assert_eq!(GlobalConfig::load(&path).unwrap(), GlobalConfig::empty());

        let mut config = GlobalConfig::empty();
        config
            .set_source("markdown", Path::new("documentation"))
            .unwrap();
        config.set_integrations(["opencode", "opencode"]);
        config.save(&path).unwrap();

        let loaded = GlobalConfig::load(&path).unwrap();
        assert_eq!(loaded.source().unwrap().adapter, "markdown");
        assert_eq!(loaded.source().unwrap().path, "documentation");
        assert_eq!(loaded.integrations(), ["opencode"]);
        assert!(fs::read(&path).unwrap().ends_with(b"\n"));

        fs::write(&path, r#"{"version":2}"#).unwrap();
        assert!(GlobalConfig::load(&path).is_err());
        fs::write(&path, r#"{"version":1,"unknown":true}"#).unwrap();
        assert!(GlobalConfig::load(&path).is_err());
    }

    #[test]
    fn repository_source_overrides_global_defaults_and_detection() {
        let fixture = root();
        let root = fixture.path().canonicalize().unwrap();
        fs::create_dir(root.join("openspec")).unwrap();
        fs::create_dir(root.join("documentation")).unwrap();

        let mut global = GlobalConfig::empty();
        global
            .set_source("markdown", Path::new("documentation"))
            .unwrap();
        let resolved = ProjectConfig::resolve(&root, &global).unwrap();
        assert_eq!(resolved.adapter().id(), "markdown");
        assert_eq!(resolved.source_path(), Path::new("documentation"));

        let project = ProjectConfig::new(&root, "openspec", Path::new("openspec")).unwrap();
        project.save(&root).unwrap();
        assert_eq!(
            ProjectConfig::resolve(&root, &global).unwrap(),
            project,
            "The repository override must remain authoritative"
        );

        fs::remove_file(ProjectConfig::path(&root)).unwrap();
        let detected = ProjectConfig::resolve(&root, &GlobalConfig::empty()).unwrap();
        assert_eq!(detected.adapter().id(), "openspec");
        assert_eq!(detected.source_path(), Path::new("openspec"));
    }

    #[test]
    fn effective_fingerprint_tracks_source_but_not_integration_defaults() {
        let fixture = root();
        let root = fixture.path().canonicalize().unwrap();
        fs::create_dir(root.join("openspec")).unwrap();
        fs::create_dir(root.join("documentation")).unwrap();

        let mut global = GlobalConfig::empty();
        global
            .set_source("markdown", Path::new("documentation"))
            .unwrap();
        let first = ProjectConfig::resolve(&root, &global)
            .unwrap()
            .fingerprint()
            .unwrap();

        global.set_integrations(["opencode"]);
        let integration_changed = ProjectConfig::resolve(&root, &global)
            .unwrap()
            .fingerprint()
            .unwrap();
        assert_eq!(first, integration_changed);

        global
            .set_source("openspec", Path::new("openspec"))
            .unwrap();
        let source_changed = ProjectConfig::resolve(&root, &global)
            .unwrap()
            .fingerprint()
            .unwrap();
        assert_ne!(first, source_changed);
    }

    #[cfg(unix)]
    #[test]
    fn global_configuration_rejects_symlinks_and_oversized_files() {
        let fixture = root();
        let target = fixture.path().join("target.json");
        let link = fixture.path().join("config.json");
        fs::write(&target, r#"{"version":1}"#).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(GlobalConfig::load(&link).is_err());

        fs::remove_file(&link).unwrap();
        fs::write(&link, vec![b' '; GLOBAL_CONFIG_LIMIT + 1]).unwrap();
        assert!(GlobalConfig::load(&link).is_err());
    }
}
