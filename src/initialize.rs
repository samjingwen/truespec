use std::{
    collections::BTreeMap,
    fs,
    io::{self, IsTerminal, Read, Write},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use dialoguer::{MultiSelect, theme::ColorfulTheme};
use uuid::Uuid;

use crate::{
    integration::{self, InstallArtifact, InstallContext, Integration},
    project::{GlobalConfig, ProjectConfig},
};

pub struct InitPlan {
    artifacts: Vec<InstallArtifact>,
    managed_expectations: BTreeMap<PathBuf, Option<Vec<u8>>>,
    force: bool,
    workspace: WorkspacePlan,
}

pub struct WorkspacePlan {
    git_exclude: Option<GitExcludePlan>,
}

pub struct InitConfiguration<'a> {
    pub effective: &'a ProjectConfig,
    pub write_repository: bool,
    pub global: &'a GlobalConfig,
    pub global_path: &'a Path,
}

pub fn select_integrations(
    selected: &[String],
    all: bool,
    defaults: &[String],
) -> Result<Vec<&'static dyn Integration>> {
    select_integrations_with_terminal(
        selected,
        all,
        defaults,
        io::stdin().is_terminal() && io::stdout().is_terminal(),
    )
}

fn select_integrations_with_terminal(
    selected: &[String],
    all: bool,
    defaults: &[String],
    interactive: bool,
) -> Result<Vec<&'static dyn Integration>> {
    if all {
        return Ok(integration::integrations().to_vec());
    }
    if !selected.is_empty() {
        let mut resolved = BTreeMap::new();
        for id in selected {
            let integration = integration::integration(id)
                .with_context(|| format!("Unknown coding integration: {id}"))?;
            resolved.insert(integration.id(), integration);
        }
        return Ok(resolved.into_values().collect());
    }
    if !defaults.is_empty() {
        let mut resolved = BTreeMap::new();
        for id in defaults {
            let integration = integration::integration(id)
                .with_context(|| format!("Unknown coding integration in global config: {id}"))?;
            resolved.insert(integration.id(), integration);
        }
        return Ok(resolved.into_values().collect());
    }
    if !interactive {
        let available = integration::integrations()
            .iter()
            .map(|integration| integration.id())
            .collect::<Vec<_>>()
            .join(", ");
        bail!(
            "No integration selected. Available integrations: {available}\nRun `truespec init --integration opencode`."
        );
    }
    let integrations = integration::integrations();
    let labels: Vec<_> = integrations
        .iter()
        .map(|integration| integration.label())
        .collect();
    let selected = MultiSelect::with_theme(&ColorfulTheme::default())
        .with_prompt("Select coding integrations")
        .items(&labels)
        .defaults(&vec![true; labels.len()])
        .interact()?;
    ensure!(!selected.is_empty(), "Select at least one integration.");
    Ok(selected
        .into_iter()
        .map(|index| integrations[index])
        .collect())
}

impl InitPlan {
    pub fn build(
        root: &Path,
        configuration: InitConfiguration<'_>,
        integrations: &[&dyn Integration],
        context: &InstallContext,
        force: bool,
    ) -> Result<Self> {
        let mut generated = vec![InstallArtifact::managed(
            configuration.global_path,
            configuration.global.contents()?,
            "TrueSpec global configuration",
        )];
        if configuration.write_repository {
            generated.push(InstallArtifact::managed(
                ProjectConfig::path(root),
                configuration.effective.contents()?,
                "TrueSpec repository configuration",
            ));
        }
        for integration in integrations {
            generated.extend(integration.artifacts(context)?);
        }
        let mut deduplicated: BTreeMap<PathBuf, InstallArtifact> = BTreeMap::new();
        for artifact in generated {
            if let Some(existing) = deduplicated.get(&artifact.destination) {
                ensure!(
                    existing.contents == artifact.contents
                        && existing.protected == artifact.protected,
                    "Generated artifacts conflict at {}",
                    artifact.destination.display()
                );
                continue;
            }
            deduplicated.insert(artifact.destination.clone(), artifact);
        }
        let artifacts: Vec<_> = deduplicated.into_values().collect();
        let mut conflicts = Vec::new();
        let mut pending = Vec::new();
        let mut managed_expectations = BTreeMap::new();
        for artifact in &artifacts {
            let existing = match fs::read(&artifact.destination) {
                Ok(existing) => Some(existing),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                Err(error) => {
                    return Err(error).with_context(|| {
                        format!("Cannot inspect {}", artifact.destination.display())
                    });
                }
            };
            if !artifact.protected {
                managed_expectations.insert(artifact.destination.clone(), existing.clone());
            }
            match existing {
                Some(existing) if existing == artifact.contents => continue,
                Some(_) if artifact.protected && !force => {
                    conflicts.push(format!(
                        "{}: {}",
                        artifact.label,
                        artifact.destination.display()
                    ));
                }
                Some(_) | None => {}
            }
            pending.push(artifact.clone());
        }
        if !conflicts.is_empty() {
            bail!(
                "Refusing to overwrite differing generated files:\n{}\nRe-run with --force only if you want to replace them.",
                conflicts.join("\n")
            );
        }
        Ok(Self {
            artifacts: pending,
            managed_expectations,
            force,
            workspace: WorkspacePlan::build(root)?,
        })
    }

    pub fn apply(self) -> Result<Vec<PathBuf>> {
        for (path, expected) in &self.managed_expectations {
            let current = match fs::read(path) {
                Ok(bytes) => Some(bytes),
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("Cannot inspect {}", path.display()));
                }
            };
            ensure!(
                &current == expected,
                "Managed configuration changed after initialization preflight: {}",
                path.display()
            );
        }
        self.workspace.apply()?;
        let mut changed = Vec::new();
        for artifact in self.artifacts {
            if fs::read(&artifact.destination).is_ok_and(|existing| existing == artifact.contents) {
                continue;
            }
            if artifact.protected && !self.force && artifact.destination.exists() {
                bail!(
                    "Refusing to overwrite a generated file that changed after preflight: {}",
                    artifact.destination.display()
                );
            }
            let directory = artifact
                .destination
                .parent()
                .context("Generated file has no parent directory")?;
            fs::create_dir_all(directory)
                .with_context(|| format!("Cannot create {}", directory.display()))?;
            let filename = artifact
                .destination
                .file_name()
                .context("Generated file has no filename")?
                .to_string_lossy();
            let temporary = directory.join(format!(".{filename}.{}.tmp", Uuid::new_v4()));
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .with_context(|| format!("Cannot stage {}", temporary.display()))?;
            file.write_all(&artifact.contents)?;
            file.sync_all()?;
            #[cfg(windows)]
            if artifact.destination.exists() {
                fs::remove_file(&artifact.destination)?;
            }
            fs::rename(&temporary, &artifact.destination)
                .with_context(|| format!("Cannot install {}", artifact.destination.display()))?;
            changed.push(artifact.destination);
        }
        Ok(changed)
    }
}

impl WorkspacePlan {
    pub fn build(root: &Path) -> Result<Self> {
        Ok(Self {
            git_exclude: GitExcludePlan::build(root)?,
        })
    }

    pub fn apply(self) -> Result<()> {
        if let Some(exclude) = self.git_exclude {
            exclude.apply()?;
        }
        Ok(())
    }
}

struct GitExcludePlan {
    path: PathBuf,
    original: Vec<u8>,
    updated: Vec<u8>,
}

impl GitExcludePlan {
    const PATTERN: &'static str = "/truespec/.state/";

    fn build(root: &Path) -> Result<Option<Self>> {
        let common = git_common_directory(root)?;
        let path = common.join("info/exclude");
        let original = read_optional_file(&path, 1024 * 1024, "Git exclude")?.unwrap_or_default();
        if original
            .split(|byte| *byte == b'\n')
            .any(|line| trim_ascii(line) == Self::PATTERN.as_bytes())
        {
            return Ok(None);
        }
        let mut updated = original.clone();
        if !updated.is_empty() && !updated.ends_with(b"\n") {
            updated.push(b'\n');
        }
        updated.extend_from_slice(Self::PATTERN.as_bytes());
        updated.push(b'\n');
        Ok(Some(Self {
            path,
            original,
            updated,
        }))
    }

    fn apply(self) -> Result<()> {
        let parent = self.path.parent().context("Git exclude has no parent")?;
        match parent.symlink_metadata() {
            Ok(metadata) => ensure!(
                metadata.is_dir() && !metadata.file_type().is_symlink(),
                "Git info path must be a directory"
            ),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                fs::create_dir(parent)
                    .with_context(|| format!("Cannot create {}", parent.display()))?;
            }
            Err(error) => return Err(error).context("Cannot inspect Git info path"),
        }
        let current =
            read_optional_file(&self.path, 1024 * 1024, "Git exclude")?.unwrap_or_default();
        if current == self.updated {
            return Ok(());
        }
        ensure!(
            current == self.original,
            "Git exclude changed after initialization preflight"
        );
        let temporary = parent.join(format!(".exclude.{}.tmp", Uuid::new_v4()));
        {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .with_context(|| format!("Cannot stage {}", temporary.display()))?;
            file.write_all(&self.updated)?;
            file.sync_all()?;
        }
        #[cfg(windows)]
        if self.path.exists() {
            fs::remove_file(&self.path)?;
        }
        fs::rename(&temporary, &self.path)
            .with_context(|| format!("Cannot update {}", self.path.display()))
    }
}

fn trim_ascii(mut bytes: &[u8]) -> &[u8] {
    while bytes.first().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[1..];
    }
    while bytes.last().is_some_and(u8::is_ascii_whitespace) {
        bytes = &bytes[..bytes.len() - 1];
    }
    bytes
}

fn git_common_directory(root: &Path) -> Result<PathBuf> {
    let marker = root.join(".git");
    let metadata = marker
        .symlink_metadata()
        .context("Repository has no Git metadata")?;
    ensure!(
        !metadata.file_type().is_symlink(),
        "Git repository marker must not be a symlink"
    );
    if metadata.is_dir() {
        return marker
            .canonicalize()
            .context("Cannot resolve Git metadata directory");
    }
    ensure!(
        metadata.is_file(),
        "Git repository marker must be a file or directory"
    );
    let bytes = read_optional_file(&marker, 4096, "Git worktree marker")?
        .context("Git worktree marker disappeared")?;
    let text = std::str::from_utf8(&bytes).context("Git worktree marker must be valid UTF-8")?;
    let line = text.trim();
    let location = line
        .strip_prefix("gitdir:")
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .context("Git worktree marker is malformed")?;
    let gitdir = resolve_metadata_path(root, Path::new(location))
        .canonicalize()
        .context("Cannot resolve Git worktree directory")?;
    ensure!(
        gitdir.is_dir(),
        "Git worktree directory must be a directory"
    );
    let commondir = gitdir.join("commondir");
    let Some(bytes) = read_optional_file(&commondir, 4096, "Git common-dir marker")? else {
        return Ok(gitdir);
    };
    let text = std::str::from_utf8(&bytes).context("Git common-dir marker must be valid UTF-8")?;
    let location = text.trim();
    ensure!(!location.is_empty(), "Git common-dir marker is malformed");
    let common = resolve_metadata_path(&gitdir, Path::new(location))
        .canonicalize()
        .context("Cannot resolve Git common directory")?;
    ensure!(common.is_dir(), "Git common directory must be a directory");
    Ok(common)
}

fn resolve_metadata_path(base: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_owned()
    } else {
        base.join(path)
    }
}

fn read_optional_file(path: &Path, limit: usize, label: &str) -> Result<Option<Vec<u8>>> {
    let metadata = match path.symlink_metadata() {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(error).with_context(|| format!("Cannot inspect {}", path.display()));
        }
    };
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "{label} must be a regular file"
    );
    ensure!(metadata.len() <= limit as u64, "{label} is too large");
    let mut options = fs::OpenOptions::new();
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
    Read::by_ref(&mut file)
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "{label} is too large");
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        integration::Integration,
        project::{GlobalConfig, ProjectConfig},
    };

    struct FakeIntegration {
        id: &'static str,
        artifacts: Vec<InstallArtifact>,
    }

    impl Integration for FakeIntegration {
        fn id(&self) -> &'static str {
            self.id
        }

        fn label(&self) -> &'static str {
            self.id
        }

        fn artifacts(&self, _context: &InstallContext) -> Result<Vec<InstallArtifact>> {
            Ok(self.artifacts.clone())
        }
    }

    fn context(root: &Path) -> InstallContext {
        InstallContext {
            binary: root.join("truespec"),
            config_dir: root.join("user"),
        }
    }

    fn plan(
        root: &Path,
        config: &ProjectConfig,
        integrations: &[&dyn Integration],
        force: bool,
    ) -> Result<InitPlan> {
        fs::create_dir_all(root.join(".git")).unwrap();
        InitPlan::build(
            root,
            InitConfiguration {
                effective: config,
                write_repository: true,
                global: &GlobalConfig::empty(),
                global_path: &root.join("user/truespec/config.json"),
            },
            integrations,
            &context(root),
            force,
        )
    }

    #[test]
    fn preflights_the_complete_plan_and_force_repairs_it() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        fs::create_dir(root.join("docs")).unwrap();
        let config = ProjectConfig::new(&root, "markdown", Path::new("docs")).unwrap();
        let one = root.join("user/one");
        let two = root.join("user/two");
        fs::create_dir_all(one.parent().unwrap()).unwrap();
        fs::write(&one, "user one").unwrap();
        fs::write(&two, "user two").unwrap();
        let integration = FakeIntegration {
            id: "fake",
            artifacts: vec![
                InstallArtifact::protected(&one, b"generated one".to_vec(), "one"),
                InstallArtifact::protected(&two, b"generated two".to_vec(), "two"),
            ],
        };
        let error = plan(&root, &config, &[&integration], false)
            .err()
            .unwrap()
            .to_string();
        assert!(error.contains(one.to_str().unwrap()));
        assert!(error.contains(two.to_str().unwrap()));
        assert!(!ProjectConfig::path(&root).exists());
        assert_eq!(fs::read_to_string(&one).unwrap(), "user one");
        assert_eq!(fs::read_to_string(&two).unwrap(), "user two");

        let changed = plan(&root, &config, &[&integration], true)
            .unwrap()
            .apply()
            .unwrap();
        assert_eq!(changed.len(), 4);
        assert_eq!(fs::read_to_string(&one).unwrap(), "generated one");
        assert_eq!(fs::read_to_string(&two).unwrap(), "generated two");
        assert_eq!(ProjectConfig::load(&root).unwrap(), config);
        assert!(
            plan(&root, &config, &[&integration], false)
                .unwrap()
                .apply()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn deduplicates_matching_artifacts_and_repairs_missing_files() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let config = ProjectConfig::new(&root, "markdown", Path::new(".")).unwrap();
        let destination = root.join("user/shared");
        let artifact = InstallArtifact::protected(&destination, b"generated".to_vec(), "shared");
        let first = FakeIntegration {
            id: "first",
            artifacts: vec![artifact.clone()],
        };
        let second = FakeIntegration {
            id: "second",
            artifacts: vec![artifact],
        };
        let changed = plan(&root, &config, &[&first, &second], false)
            .unwrap()
            .apply()
            .unwrap();
        assert_eq!(changed.len(), 3);
        assert_eq!(fs::read_to_string(&destination).unwrap(), "generated");

        fs::remove_file(&destination).unwrap();
        let repaired = plan(&root, &config, &[&first], false)
            .unwrap()
            .apply()
            .unwrap();
        assert_eq!(repaired, [destination]);
    }

    #[test]
    fn rejects_two_generated_bodies_for_one_destination() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let config = ProjectConfig::new(&root, "markdown", Path::new(".")).unwrap();
        let destination = root.join("shared");
        let one = FakeIntegration {
            id: "one",
            artifacts: vec![InstallArtifact::protected(
                &destination,
                b"one".to_vec(),
                "one",
            )],
        };
        let two = FakeIntegration {
            id: "two",
            artifacts: vec![InstallArtifact::protected(
                &destination,
                b"two".to_vec(),
                "two",
            )],
        };
        assert!(plan(&root, &config, &[&one, &two], false).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn refuses_a_protected_file_created_after_preflight() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let config = ProjectConfig::new(&root, "markdown", Path::new(".")).unwrap();
        let destination = root.join("user/generated");
        let integration = FakeIntegration {
            id: "fake",
            artifacts: vec![InstallArtifact::protected(
                &destination,
                b"generated".to_vec(),
                "generated",
            )],
        };
        let plan = plan(&root, &config, &[&integration], false).unwrap();
        fs::create_dir_all(destination.parent().unwrap()).unwrap();
        fs::write(&destination, "user file").unwrap();
        assert!(plan.apply().is_err());
        assert_eq!(fs::read_to_string(destination).unwrap(), "user file");
    }

    #[test]
    fn refuses_a_managed_config_changed_after_preflight() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let config = ProjectConfig::new(&root, "markdown", Path::new(".")).unwrap();
        let global = root.join("user/truespec/config.json");
        fs::create_dir_all(global.parent().unwrap()).unwrap();
        fs::write(&global, GlobalConfig::empty().contents().unwrap()).unwrap();
        let plan = plan(&root, &config, &[], false).unwrap();
        fs::write(&global, "user update\n").unwrap();
        assert!(plan.apply().is_err());
        assert_eq!(fs::read_to_string(global).unwrap(), "user update\n");
    }

    #[test]
    fn rejects_an_empty_linked_worktree_common_dir_marker() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("linked");
        let gitdir = fixture.path().join("common/.git/worktrees/linked");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&gitdir).unwrap();
        fs::write(root.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
        fs::write(gitdir.join("commondir"), "").unwrap();
        assert!(GitExcludePlan::build(&root).is_err());
    }

    #[test]
    fn preserves_non_utf8_git_exclude_content() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("repository");
        fs::create_dir_all(root.join(".git/info")).unwrap();
        fs::write(root.join(".git/info/exclude"), [0xff, b'\n']).unwrap();
        GitExcludePlan::build(&root)
            .unwrap()
            .unwrap()
            .apply()
            .unwrap();
        let exclude = fs::read(root.join(".git/info/exclude")).unwrap();
        assert!(exclude.starts_with(&[0xff, b'\n']));
        assert!(exclude.ends_with(b"/truespec/.state/\n"));
    }

    #[test]
    fn workspace_plan_applies_only_local_state_exclusion() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("repository");
        fs::create_dir_all(root.join(".git")).unwrap();
        WorkspacePlan::build(&root).unwrap().apply().unwrap();
        assert_eq!(
            fs::read(root.join(".git/info/exclude")).unwrap(),
            b"/truespec/.state/\n"
        );
        assert!(!ProjectConfig::path(&root).exists());
        assert!(!root.join("truespec/.state").exists());
    }

    #[test]
    fn concurrent_workspace_plans_accept_only_the_exact_completed_write() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("repository");
        fs::create_dir_all(root.join(".git")).unwrap();
        let first = WorkspacePlan::build(&root).unwrap();
        let matching = WorkspacePlan::build(&root).unwrap();
        first.apply().unwrap();
        matching.apply().unwrap();

        fs::write(root.join(".git/info/exclude"), "user change\n").unwrap();
        let conflicting = WorkspacePlan::build(&root).unwrap();
        fs::write(root.join(".git/info/exclude"), "newer user change\n").unwrap();
        assert!(conflicting.apply().is_err());
        assert_eq!(
            fs::read_to_string(root.join(".git/info/exclude")).unwrap(),
            "newer user change\n"
        );
    }

    #[test]
    fn workspace_plan_updates_a_linked_worktrees_common_exclude() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().join("linked");
        let common = fixture.path().join("common/.git");
        let gitdir = common.join("worktrees/linked");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&gitdir).unwrap();
        fs::write(root.join(".git"), format!("gitdir: {}\n", gitdir.display())).unwrap();
        fs::write(gitdir.join("commondir"), "../..").unwrap();
        WorkspacePlan::build(&root).unwrap().apply().unwrap();
        assert_eq!(
            fs::read(common.join("info/exclude")).unwrap(),
            b"/truespec/.state/\n"
        );
        assert!(!root.join("truespec/.state").exists());
    }

    #[test]
    fn resolves_duplicate_all_unknown_and_missing_integration_selection() {
        let selected = select_integrations_with_terminal(
            &["opencode".into(), "opencode".into()],
            false,
            &[],
            false,
        )
        .unwrap();
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].id(), "opencode");
        assert_eq!(
            select_integrations_with_terminal(&[], true, &[], false)
                .unwrap()
                .len(),
            integration::integrations().len()
        );
        assert!(select_integrations_with_terminal(&["missing".into()], false, &[], false).is_err());
        assert!(select_integrations_with_terminal(&[], false, &[], false).is_err());
        assert_eq!(
            select_integrations_with_terminal(&[], false, &["opencode".into()], false).unwrap()[0]
                .id(),
            "opencode"
        );
    }
}
