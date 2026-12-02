use std::{
    cmp::Ordering,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    process::{Command, Output},
    sync::OnceLock,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use flate2::read::GzDecoder;
use reqwest::{
    Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tar::Archive;
use uuid::Uuid;

use crate::{
    initialize::IntegrationPlan,
    integration::{self, InstallContext},
    service::{MaintenanceLock, ServiceClient, ServicePaths, Status, UpdateLock},
};

pub const REPOSITORY: &str = "samjingwen/truespec";
const RELEASE_TARGETS: &str = include_str!("../release-targets.json");
const OFFICIAL_API: &str = "https://api.github.com/repos/samjingwen/truespec/releases/latest";
const OFFICIAL_DOWNLOADS: &str = "https://github.com/samjingwen/truespec/releases/download/";
const RELEASE_METADATA_LIMIT: usize = 256 * 1024;
const CHECKSUM_LIMIT: usize = 1024;
const ARCHIVE_LIMIT: usize = 64 * 1024 * 1024;
const EXECUTABLE_LIMIT: usize = 128 * 1024 * 1024;
const ARCHIVE_CONTENT_LIMIT: u64 = 192 * 1024 * 1024;
const ARCHIVE_ENTRY_LIMIT: usize = 16;
const INSTALLED_EXECUTABLE_LIMIT: usize = 256 * 1024 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: usize = 10;
const HANDOFF_PLAN_LIMIT: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ReleaseTarget {
    pub triple: &'static str,
    pub platform: &'static str,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VersionDecision {
    Update(Version),
    Current(Version),
    LocalNewer { current: Version, latest: Version },
}

#[derive(Clone, Debug)]
pub struct ReleaseSource {
    latest: Url,
    downloads: Url,
    allow_loopback_http: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StableRelease {
    pub tag: String,
    pub version: Version,
}

#[derive(Clone, Debug)]
pub struct ReleaseArtifact {
    pub target: ReleaseTarget,
    pub archive_name: String,
    pub archive_url: Url,
    pub checksum_url: Url,
}

pub struct VerifiedArchive {
    pub artifact: ReleaseArtifact,
    pub bytes: Vec<u8>,
}

pub struct StagedExecutable {
    path: Option<PathBuf>,
}

pub struct InstalledExecutable {
    path: PathBuf,
    parent: PathBuf,
    identity: FileIdentity,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct FileIdentity {
    length: u64,
    digest: String,
    #[cfg(unix)]
    device: u64,
    #[cfg(unix)]
    inode: u64,
}

pub struct ReleaseClient {
    http: Client,
    source: ReleaseSource,
}

#[derive(Deserialize)]
struct LatestRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    html_url: String,
}

#[derive(Deserialize)]
struct ReleaseTargetDefinition {
    os: String,
    architecture: String,
    target: String,
    platform: String,
}

pub const HANDOFF_PROTOCOL: u8 = 1;

pub fn run() -> Result<()> {
    ensure_update_build_is_allowed()?;
    let paths = ServicePaths::resolve()?;
    let update_lock = UpdateLock::acquire(&paths)?;
    let installed = InstalledExecutable::current()?;
    let installed_version = executable_version(installed.path())?;
    if installed_version.to_string() != env!("CARGO_PKG_VERSION") {
        drop(update_lock);
        return delegate_to_installed_update(installed.path());
    }
    let client = ReleaseClient::configured()?;
    let release = client.latest()?;
    match decide_version(&installed_version.to_string(), &release.tag)? {
        VersionDecision::Current(version) => {
            validate_service_for_refresh(&installed_version)?;
            refresh_integrations(&paths, installed.path())?;
            println!("TrueSpec {version} is already current.");
            println!("Configured integrations are current.");
            Ok(())
        }
        VersionDecision::LocalNewer { current, latest } => {
            validate_service_for_refresh(&installed_version)?;
            refresh_integrations(&paths, installed.path())?;
            println!(
                "TrueSpec {current} is newer than the latest stable release {latest}; no downgrade was performed."
            );
            println!("Configured integrations are current.");
            Ok(())
        }
        VersionDecision::Update(version) => update_to_release(
            &paths,
            &installed,
            &client,
            release,
            installed_version,
            version,
        ),
    }
}

fn delegate_to_installed_update(binary: &Path) -> Result<()> {
    let status = Command::new(binary)
        .arg("update")
        .status()
        .with_context(|| format!("Cannot delegate update to {}", binary.display()))?;
    ensure!(
        status.success(),
        "The currently installed TrueSpec binary could not finish the update"
    );
    Ok(())
}

pub fn handoff_preflight(installed_binary: &Path, _plan: &Path) -> Result<()> {
    let paths = ServicePaths::resolve()?;
    let plan_path = validate_plan_path(_plan, &paths)?;
    let plan = integration_plan(installed_binary)?;
    let contents = plan.contents()?;
    ensure!(
        contents.len() <= HANDOFF_PLAN_LIMIT,
        "Integration update plan is too large"
    );
    let mut file = create_private_file(&plan_path)?;
    file.write_all(&contents)?;
    file.sync_all()?;
    Ok(())
}

pub fn handoff_activate(installed_binary: &Path, _plan: &Path) -> Result<()> {
    let paths = ServicePaths::resolve()?;
    let plan_path = validate_plan_path(_plan, &paths)?;
    let cleanup = HandoffPlanFile {
        path: plan_path.clone(),
    };
    let metadata = plan_path
        .symlink_metadata()
        .with_context(|| format!("Cannot inspect {}", plan_path.display()))?;
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "Integration update plan must be a regular file"
    );
    ensure!(
        metadata.len() <= HANDOFF_PLAN_LIMIT as u64,
        "Integration update plan is too large"
    );
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(nix::libc::O_NOFOLLOW);
    }
    let file = options
        .open(&plan_path)
        .with_context(|| format!("Cannot open {}", plan_path.display()))?;
    let contents = read_bounded(file, HANDOFF_PLAN_LIMIT)?;
    let plan = IntegrationPlan::from_bytes(&contents)?;
    let expected = integration_plan(installed_binary)?;
    ensure!(
        plan.has_same_outputs(&expected),
        "Installed TrueSpec integration plan differs from preflight"
    );
    let result = plan.apply().map(drop);
    drop(cleanup);
    result
}

fn integration_plan(installed_binary: &Path) -> Result<IntegrationPlan> {
    ensure!(
        installed_binary.is_absolute(),
        "Installed TrueSpec binary path must be absolute"
    );
    let paths = ServicePaths::resolve()?;
    let context = InstallContext {
        binary: installed_binary.to_owned(),
        config_dir: integration::config_dir()?,
    };
    IntegrationPlan::build(&paths.user_config(), &context)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum PriorService {
    Stopped,
    Local,
    Tailnet(u16),
}

fn update_to_release(
    paths: &ServicePaths,
    installed: &InstalledExecutable,
    release_client: &ReleaseClient,
    release: StableRelease,
    installed_version: Version,
    version: Version,
) -> Result<()> {
    let target = current_target()?;
    println!("Downloading TrueSpec {version} for {}", target.triple);
    let archive = release_client.download(release_client.artifact(&release, target)?)?;
    let staged = stage_executable(&archive, installed.path())?;
    validate_staged_version(staged.path(), &version)?;
    let plan_path = handoff_plan_path(paths)?;
    let plan_cleanup = HandoffPlanFile {
        path: plan_path.clone(),
    };
    run_handoff(staged.path(), "preflight", installed.path(), &plan_path)
        .context("The downloaded TrueSpec binary could not preflight integration activation")?;
    pause_after_preflight_for_test()?;

    let maintenance = MaintenanceLock::acquire()?;
    let mut service_config = NewServiceConfigGuard::new(paths)?;
    let mut service = ServiceClient::open()?;
    let status = service.status()?;
    let prior = prior_service(&status, &installed_version)?;
    if prior != PriorService::Stopped
        && let Err(error) = service.pause_for_maintenance()
    {
        drop(plan_cleanup);
        drop(maintenance);
        let recovery = restore_service(installed.path(), prior);
        return match recovery {
            Ok(()) => Err(error.context(
                "Cannot pause the matching TrueSpec service for update; its prior mode was restored",
            )),
            Err(restart) => Err(error.context(format!(
                "Cannot pause the matching TrueSpec service for update, and restoration failed: {restart:#}. Run {}",
                recovery_command(prior)
            ))),
        };
    }
    let replacement = installed
        .validate_unchanged()
        .and_then(|()| staged.install(installed));
    let durability_error = match replacement {
        Ok(error) => {
            service_config.keep();
            error
        }
        Err(error) => {
            drop(plan_cleanup);
            drop(maintenance);
            let recovery = restore_service(installed.path(), prior);
            return match recovery {
                Ok(()) => Err(error.context(
                    "TrueSpec update replacement failed before activation; the prior service mode was restored",
                )),
                Err(restart) => Err(error.context(format!(
                    "TrueSpec update replacement failed, and service restoration also failed: {restart:#}. Run {}",
                    recovery_command(prior)
                ))),
            };
        }
    };
    let activation = run_handoff(installed.path(), "activate", installed.path(), &plan_path);
    drop(plan_cleanup);
    drop(maintenance);

    if let Err(error) = activation {
        let recovery = restore_service(installed.path(), prior);
        return match recovery {
            Ok(()) => Err(error.context(
                "TrueSpec binary update completed, but integration refresh did not; rerun `truespec update`",
            )),
            Err(restart) => Err(error.context(format!(
                "TrueSpec binary update completed, but integration refresh failed and service restoration also failed: {restart:#}. Run {}",
                recovery_command(prior)
            ))),
        };
    }
    if let Err(error) = restore_service(installed.path(), prior) {
        bail!(
            "TrueSpec binary and integrations updated to {version}, but service restoration failed: {error:#}. Run {}",
            recovery_command(prior)
        );
    }
    if let Some(error) = durability_error {
        bail!(
            "TrueSpec binary, integrations, and service updated to {version}, but the executable directory could not be synchronized: {error:#}. Rerun `truespec update`"
        );
    }
    println!("Updated TrueSpec to {version}.");
    Ok(())
}

struct NewServiceConfigGuard {
    path: PathBuf,
    remove: bool,
}

impl NewServiceConfigGuard {
    fn new(paths: &ServicePaths) -> Result<Self> {
        let path = paths.config();
        let remove = match path.symlink_metadata() {
            Ok(_) => false,
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(error) => {
                return Err(error).with_context(|| format!("Cannot inspect {}", path.display()));
            }
        };
        Ok(Self { path, remove })
    }

    fn keep(&mut self) {
        self.remove = false;
    }
}

impl Drop for NewServiceConfigGuard {
    fn drop(&mut self) {
        if self.remove {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn prior_service(status: &Status, installed_version: &Version) -> Result<PriorService> {
    match status.state {
        "stopped" => {
            ensure!(
                !status.tailnet.enabled,
                "Stopped TrueSpec service still has tailnet configuration; run `truespec up` and then `truespec down` before updating"
            );
            Ok(PriorService::Stopped)
        }
        "running" => {
            ensure!(
                status.version.as_deref() == Some(installed_version.to_string().as_str()),
                "The running TrueSpec service version does not match this updater"
            );
            if status.tailnet.enabled {
                ensure!(
                    status.tailnet.verified,
                    "TrueSpec tailnet ownership is not verified; refusing to update"
                );
                Ok(PriorService::Tailnet(status.tailnet.https_port))
            } else {
                Ok(PriorService::Local)
            }
        }
        state => bail!(
            "TrueSpec service state is {state}; restore a healthy matching service or stop it before updating"
        ),
    }
}

fn validate_service_for_refresh(installed_version: &Version) -> Result<()> {
    let status = ServiceClient::open()?.status()?;
    prior_service(&status, installed_version).map(drop)
}

fn refresh_integrations(paths: &ServicePaths, installed: &Path) -> Result<()> {
    let plan_path = handoff_plan_path(paths)?;
    let cleanup = HandoffPlanFile {
        path: plan_path.clone(),
    };
    run_handoff(installed, "preflight", installed, &plan_path)?;
    let result = run_handoff(installed, "activate", installed, &plan_path);
    drop(cleanup);
    result
}

fn restore_service(binary: &Path, prior: PriorService) -> Result<()> {
    if prior == PriorService::Stopped {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if std::env::var("TRUESPEC_TEST_FAIL_SERVICE_RESTART").as_deref() == Ok("1") {
        bail!("Injected service restart failure");
    }
    let output = Command::new(binary)
        .args(["up", "--json"])
        .output()
        .with_context(|| format!("Cannot restart TrueSpec with {}", binary.display()))?;
    command_succeeded(output, "The updated TrueSpec service did not restart")
}

fn pause_after_preflight_for_test() -> Result<()> {
    #[cfg(debug_assertions)]
    if let Some(path) = std::env::var_os("TRUESPEC_TEST_UPDATE_PAUSE_AFTER_PREFLIGHT") {
        let path = PathBuf::from(path);
        ensure!(
            path.is_absolute(),
            "TRUESPEC_TEST_UPDATE_PAUSE_AFTER_PREFLIGHT must be absolute"
        );
        let started = path.with_extension("started");
        fs::write(&started, b"started")?;
        let deadline = std::time::Instant::now() + Duration::from_secs(15);
        while path.exists() {
            ensure!(
                std::time::Instant::now() < deadline,
                "Timed out waiting for the update preflight test pause"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = fs::remove_file(started);
    }
    Ok(())
}

fn recovery_command(prior: PriorService) -> String {
    match prior {
        PriorService::Stopped => "`truespec status`".into(),
        PriorService::Local => "`truespec up`".into(),
        PriorService::Tailnet(port) => {
            format!("`truespec up --tailnet --tailnet-port {port}`")
        }
    }
}

fn run_handoff(binary: &Path, phase: &str, installed: &Path, plan: &Path) -> Result<()> {
    let output = Command::new(binary)
        .arg("update-handoff")
        .arg("--protocol")
        .arg(HANDOFF_PROTOCOL.to_string())
        .arg("--installed-binary")
        .arg(installed)
        .arg("--plan")
        .arg(plan)
        .arg(phase)
        .output()
        .with_context(|| format!("Cannot run update handoff with {}", binary.display()))?;
    command_succeeded(output, "TrueSpec update handoff failed")
}

fn command_succeeded(output: Output, message: &str) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = stderr.trim();
    if detail.is_empty() {
        bail!("{message}");
    }
    bail!("{message}: {detail}")
}

fn ensure_update_build_is_allowed() -> Result<()> {
    if !cfg!(debug_assertions) {
        return Ok(());
    }
    #[cfg(debug_assertions)]
    if std::env::var("TRUESPEC_TEST_ALLOW_SELF_UPDATE").as_deref() == Ok("1")
        && std::env::var_os("TRUESPEC_TEST_UPDATE_BASE_URL").is_some()
    {
        return Ok(());
    }
    bail!(
        "Debug TrueSpec builds cannot self-update; rebuild from source or use an installed release binary"
    )
}

struct HandoffPlanFile {
    path: PathBuf,
}

impl Drop for HandoffPlanFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn handoff_plan_path(paths: &ServicePaths) -> Result<PathBuf> {
    paths.ensure()?;
    Ok(paths
        .state_dir
        .join(format!(".update-plan-{}.json", Uuid::new_v4())))
}

fn validate_plan_path(path: &Path, paths: &ServicePaths) -> Result<PathBuf> {
    ensure!(
        path.is_absolute(),
        "Integration update plan path must be absolute"
    );
    paths.ensure()?;
    let parent = path
        .parent()
        .context("Integration update plan has no parent directory")?
        .canonicalize()
        .context("Cannot resolve the integration update plan directory")?;
    ensure!(
        parent == paths.state_dir.canonicalize()?,
        "Integration update plan must stay in the private TrueSpec state directory"
    );
    let filename = path
        .file_name()
        .and_then(|value| value.to_str())
        .context("Integration update plan filename must be valid UTF-8")?;
    let id = filename
        .strip_prefix(".update-plan-")
        .and_then(|value| value.strip_suffix(".json"))
        .context("Integration update plan filename is invalid")?;
    Uuid::parse_str(id).context("Integration update plan filename is invalid")?;
    Ok(parent.join(filename))
}

pub fn current_target() -> Result<ReleaseTarget> {
    #[cfg(debug_assertions)]
    if std::env::var("TRUESPEC_TEST_ALLOW_SELF_UPDATE").as_deref() == Ok("1") {
        let os = std::env::var("TRUESPEC_TEST_UPDATE_OS")
            .unwrap_or_else(|_| std::env::consts::OS.into());
        let architecture = std::env::var("TRUESPEC_TEST_UPDATE_ARCH")
            .unwrap_or_else(|_| std::env::consts::ARCH.into());
        let musl = std::env::var("TRUESPEC_TEST_UPDATE_MUSL").as_deref() == Ok("1");
        return release_target(&os, &architecture, musl);
    }
    release_target(
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(target_env = "musl"),
    )
}

pub fn release_target(os: &str, architecture: &str, musl: bool) -> Result<ReleaseTarget> {
    if os == "linux" && musl {
        bail!("musl Linux is not supported by TrueSpec releases");
    }
    let definition = release_target_definitions()?
        .iter()
        .find(|target| target.os == os && target.architecture == architecture)
        .with_context(|| format!("unsupported update platform: {os} {architecture}"))?;
    Ok(ReleaseTarget {
        triple: definition.target.as_str(),
        platform: definition.platform.as_str(),
    })
}

fn release_target_definitions() -> Result<&'static [ReleaseTargetDefinition]> {
    static DEFINITIONS: OnceLock<Vec<ReleaseTargetDefinition>> = OnceLock::new();
    if let Some(definitions) = DEFINITIONS.get() {
        return Ok(definitions);
    }
    let definitions: Vec<ReleaseTargetDefinition> =
        serde_json::from_str(RELEASE_TARGETS).context("Invalid embedded release target map")?;
    ensure!(
        definitions.len() == 4,
        "Embedded release target map must define exactly four targets"
    );
    let _ = DEFINITIONS.set(definitions);
    Ok(DEFINITIONS
        .get()
        .expect("release target definitions were set"))
}

pub fn decide_version(current: &str, latest_tag: &str) -> Result<VersionDecision> {
    let current =
        Version::parse(current).with_context(|| format!("Invalid local version: {current}"))?;
    let latest = parse_stable_tag(latest_tag)?;
    Ok(match current.cmp(&latest) {
        Ordering::Less => VersionDecision::Update(latest),
        Ordering::Equal => VersionDecision::Current(current),
        Ordering::Greater => VersionDecision::LocalNewer { current, latest },
    })
}

impl ReleaseSource {
    pub fn official() -> Result<Self> {
        Ok(Self {
            latest: Url::parse(OFFICIAL_API)?,
            downloads: Url::parse(OFFICIAL_DOWNLOADS)?,
            allow_loopback_http: false,
        })
    }

    pub fn configured() -> Result<Self> {
        #[cfg(debug_assertions)]
        if let Some(value) = std::env::var_os("TRUESPEC_TEST_UPDATE_BASE_URL") {
            let base = Url::parse(
                value
                    .to_str()
                    .context("TRUESPEC_TEST_UPDATE_BASE_URL must be valid UTF-8")?,
            )
            .context("TRUESPEC_TEST_UPDATE_BASE_URL must be a valid URL")?;
            ensure!(
                base.scheme() == "http"
                    && base
                        .host_str()
                        .is_some_and(|host| host == "127.0.0.1" || host == "::1"),
                "TRUESPEC_TEST_UPDATE_BASE_URL must use loopback HTTP"
            );
            ensure!(
                base.path().ends_with('/'),
                "TRUESPEC_TEST_UPDATE_BASE_URL must end with '/'"
            );
            return Ok(Self {
                latest: base.join("latest")?,
                downloads: base.join("releases/download/")?,
                allow_loopback_http: true,
            });
        }
        Self::official()
    }
}

impl ReleaseClient {
    pub fn new(source: ReleaseSource) -> Result<Self> {
        let allow_loopback_http = source.allow_loopback_http;
        let http = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(format!("truespec/{}", env!("CARGO_PKG_VERSION")))
            .redirect(Policy::custom(move |attempt| {
                if attempt.previous().len() >= MAX_REDIRECTS {
                    return attempt.error(io::Error::other("too many update redirects"));
                }
                if redirect_allowed(attempt.url(), allow_loopback_http) {
                    attempt.follow()
                } else {
                    attempt.error(io::Error::other(
                        "TrueSpec update refused an insecure redirect",
                    ))
                }
            }))
            .build()
            .context("Cannot build the TrueSpec update client")?;
        Ok(Self { http, source })
    }

    pub fn configured() -> Result<Self> {
        Self::new(ReleaseSource::configured()?)
    }

    pub fn latest(&self) -> Result<StableRelease> {
        let bytes = self.get_bounded(&self.source.latest, RELEASE_METADATA_LIMIT)?;
        parse_latest_release(&bytes)
    }

    pub fn artifact(
        &self,
        release: &StableRelease,
        target: ReleaseTarget,
    ) -> Result<ReleaseArtifact> {
        let archive_name = format!("truespec-{}.tar.gz", target.triple);
        let base = self.source.downloads.join(&format!("{}/", release.tag))?;
        let archive_url = base.join(&archive_name)?;
        let checksum_url = base.join(&format!("{archive_name}.sha256"))?;
        ensure!(
            redirect_allowed(&archive_url, self.source.allow_loopback_http)
                && redirect_allowed(&checksum_url, self.source.allow_loopback_http),
            "TrueSpec update asset URLs must use the trusted release source"
        );
        Ok(ReleaseArtifact {
            target,
            archive_name,
            archive_url,
            checksum_url,
        })
    }

    pub fn download(&self, artifact: ReleaseArtifact) -> Result<VerifiedArchive> {
        let sidecar = self.get_bounded(&artifact.checksum_url, CHECKSUM_LIMIT)?;
        let expected = parse_checksum(&sidecar, &artifact.archive_name)?;
        let response = self
            .http
            .get(artifact.archive_url.clone())
            .send()
            .with_context(|| format!("Cannot download {}", artifact.archive_url))?;
        let (bytes, actual) = read_response_with_hash(response, ARCHIVE_LIMIT)?;
        verify_checksum(&expected, &actual, &artifact.archive_name)?;
        Ok(VerifiedArchive { artifact, bytes })
    }

    fn get_bounded(&self, url: &Url, limit: usize) -> Result<Vec<u8>> {
        ensure!(
            redirect_allowed(url, self.source.allow_loopback_http),
            "TrueSpec update URL is outside the trusted release source"
        );
        let response = self
            .http
            .get(url.clone())
            .send()
            .with_context(|| format!("Cannot download {url}"))?;
        read_response(response, limit)
    }
}

impl StagedExecutable {
    pub fn path(&self) -> &Path {
        self.path
            .as_deref()
            .expect("staged executable was installed")
    }

    pub fn install(mut self, installed: &InstalledExecutable) -> Result<Option<anyhow::Error>> {
        installed.validate_unchanged()?;
        let staged = self.path.take().context("Staged executable is missing")?;
        #[cfg(windows)]
        bail!("TrueSpec self-update is not supported on Windows");
        #[cfg(not(windows))]
        fs::rename(&staged, installed.path()).with_context(|| {
            format!(
                "Cannot atomically replace {} with the verified update",
                installed.path().display()
            )
        })?;
        Ok(sync_directory(installed.parent()).err())
    }
}

impl Drop for StagedExecutable {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
    }
}

impl InstalledExecutable {
    pub fn current() -> Result<Self> {
        Self::from_path(&std::env::current_exe().context("Cannot locate the TrueSpec executable")?)
    }

    pub fn from_path(path: &Path) -> Result<Self> {
        let metadata = path
            .symlink_metadata()
            .with_context(|| format!("Cannot inspect {}", path.display()))?;
        ensure!(
            metadata.is_file() && !metadata.file_type().is_symlink(),
            "Installed TrueSpec path must be a regular file, not a symlink"
        );
        let path = path
            .canonicalize()
            .with_context(|| format!("Cannot resolve {}", path.display()))?;
        let parent = path
            .parent()
            .context("Installed TrueSpec executable has no parent directory")?
            .canonicalize()
            .context("Cannot resolve the installed TrueSpec directory")?;
        ensure!(
            path.parent() == Some(parent.as_path()),
            "Installed TrueSpec path changed while it was resolved"
        );
        preflight_install_directory(&parent)?;
        let identity = file_identity(&path)?;
        Ok(Self {
            path,
            parent,
            identity,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn parent(&self) -> &Path {
        &self.parent
    }

    pub fn validate_unchanged(&self) -> Result<()> {
        ensure!(
            file_identity(&self.path)? == self.identity,
            "Installed TrueSpec executable changed after update preflight"
        );
        Ok(())
    }
}

pub fn stage_executable(
    archive: &VerifiedArchive,
    installed_executable: &Path,
) -> Result<StagedExecutable> {
    let parent = installed_executable
        .parent()
        .context("Installed TrueSpec executable has no parent directory")?;
    let filename = installed_executable
        .file_name()
        .context("Installed TrueSpec executable has no filename")?
        .to_string_lossy();
    let path = parent.join(format!(".{filename}.update.{}.tmp", Uuid::new_v4()));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o700).custom_flags(nix::libc::O_NOFOLLOW);
    }
    let mut file = options.open(&path).with_context(|| {
        format!(
            "Cannot stage update beside {}",
            installed_executable.display()
        )
    })?;
    let staged = StagedExecutable { path: Some(path) };
    let expected = format!("truespec-{}/truespec", archive.artifact.target.triple);
    let bytes = extract_executable(&archive.bytes, Path::new(&expected), EXECUTABLE_LIMIT)?;
    validate_executable_format(&bytes, archive.artifact.target)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    let permissions = fs::metadata(installed_executable)
        .with_context(|| format!("Cannot inspect {}", installed_executable.display()))?
        .permissions();
    fs::set_permissions(staged.path(), permissions)
        .with_context(|| format!("Cannot set permissions on {}", staged.path().display()))?;
    file.sync_all()?;
    Ok(staged)
}

fn file_identity(path: &Path) -> Result<FileIdentity> {
    let metadata = path
        .symlink_metadata()
        .with_context(|| format!("Cannot inspect {}", path.display()))?;
    ensure!(
        metadata.is_file() && !metadata.file_type().is_symlink(),
        "Installed TrueSpec executable must remain a regular file"
    );
    let file = File::open(path).with_context(|| format!("Cannot open {}", path.display()))?;
    let (_, digest) = read_bounded_with_hash(file, INSTALLED_EXECUTABLE_LIMIT)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(FileIdentity {
            length: metadata.len(),
            digest,
            device: metadata.dev(),
            inode: metadata.ino(),
        })
    }
    #[cfg(not(unix))]
    {
        Ok(FileIdentity {
            length: metadata.len(),
            digest,
        })
    }
}

fn preflight_install_directory(parent: &Path) -> Result<()> {
    let metadata = parent
        .symlink_metadata()
        .with_context(|| format!("Cannot inspect {}", parent.display()))?;
    ensure!(
        metadata.is_dir() && !metadata.file_type().is_symlink(),
        "Installed TrueSpec parent must be a regular directory"
    );
    let first = parent.join(format!(".truespec-update-probe-{}", Uuid::new_v4()));
    let second = parent.join(format!(".truespec-update-probe-{}", Uuid::new_v4()));
    let result = (|| -> Result<()> {
        create_private_file(&first)?.sync_all()?;
        create_private_file(&second)?.sync_all()?;
        #[cfg(windows)]
        fs::remove_file(&second)?;
        fs::rename(&first, &second)
            .with_context(|| format!("Cannot atomically replace files in {}", parent.display()))?;
        sync_directory(parent)
    })();
    let _ = fs::remove_file(&first);
    let _ = fs::remove_file(&second);
    result.with_context(|| {
        format!(
            "TrueSpec cannot safely update its executable in {}",
            parent.display()
        )
    })
}

fn create_private_file(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600).custom_flags(nix::libc::O_NOFOLLOW);
    }
    options
        .open(path)
        .with_context(|| format!("Cannot create {}", path.display()))
}

fn sync_directory(path: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(path)
        .with_context(|| format!("Cannot open {}", path.display()))?
        .sync_all()
        .with_context(|| format!("Cannot sync {}", path.display()))?;
    Ok(())
}

pub fn validate_staged_version(path: &Path, version: &Version) -> Result<()> {
    let reported = executable_version(path)?;
    ensure!(
        &reported == version,
        "Downloaded executable reported version {reported}, expected {version}"
    );
    Ok(())
}

fn executable_version(path: &Path) -> Result<Version> {
    let output = Command::new(path)
        .arg("--version")
        .output()
        .with_context(|| format!("Downloaded executable cannot run: {}", path.display()))?;
    ensure!(
        output.status.success(),
        "Downloaded executable failed its version check"
    );
    let stdout = std::str::from_utf8(&output.stdout)
        .context("Downloaded executable version is not UTF-8")?;
    let version = stdout
        .trim_end_matches(['\r', '\n'])
        .strip_prefix("truespec ")
        .context("Downloaded executable reported an unexpected version")?;
    Version::parse(version).context("Downloaded executable reported an invalid semantic version")
}

fn extract_executable(bytes: &[u8], expected: &Path, limit: usize) -> Result<Vec<u8>> {
    let decoder = GzDecoder::new(bytes);
    let mut archive = Archive::new(decoder);
    let mut executable = None;
    let mut entry_count = 0_usize;
    let mut declared_size = 0_u64;
    for entry in archive
        .entries()
        .context("Cannot inspect the downloaded release archive")?
    {
        entry_count += 1;
        ensure!(
            entry_count <= ARCHIVE_ENTRY_LIMIT,
            "Release archive contains too many entries"
        );
        let mut entry = entry.context("Cannot read a release archive entry")?;
        let path = entry
            .path()
            .context("Release archive contains an invalid path")?
            .into_owned();
        validate_archive_path(&path)?;
        let entry_type = entry.header().entry_type();
        ensure!(
            entry_type.is_dir() || entry_type.is_file(),
            "Release archive contains a link or special file: {}",
            path.display()
        );
        declared_size = declared_size
            .checked_add(entry.size())
            .context("Release archive size overflow")?;
        ensure!(
            declared_size <= ARCHIVE_CONTENT_LIMIT,
            "Release archive expands beyond the allowed size"
        );
        if path != expected {
            continue;
        }
        ensure!(
            entry_type.is_file(),
            "Release executable entry must be a regular file"
        );
        ensure!(
            executable.is_none(),
            "Release archive contains duplicate executable entries"
        );
        ensure!(
            entry.size() <= limit as u64,
            "Release executable exceeds the {limit}-byte limit"
        );
        executable = Some(read_bounded(&mut entry, limit)?);
    }
    executable.context("Release archive does not contain the expected executable")
}

fn validate_archive_path(path: &Path) -> Result<()> {
    ensure!(!path.is_absolute(), "Release archive path must be relative");
    ensure!(
        path.components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir)),
        "Release archive contains an unsafe path"
    );
    Ok(())
}

fn validate_executable_format(bytes: &[u8], target: ReleaseTarget) -> Result<()> {
    match target.triple {
        "aarch64-apple-darwin" => ensure!(
            bytes.len() >= 8
                && bytes[..4] == [0xcf, 0xfa, 0xed, 0xfe]
                && bytes[4..8] == [0x0c, 0x00, 0x00, 0x01],
            "Release executable is not an Apple Silicon Mach-O binary"
        ),
        "x86_64-apple-darwin" => ensure!(
            bytes.len() >= 8
                && bytes[..4] == [0xcf, 0xfa, 0xed, 0xfe]
                && bytes[4..8] == [0x07, 0x00, 0x00, 0x01],
            "Release executable is not an Intel Mach-O binary"
        ),
        "aarch64-unknown-linux-gnu" => ensure!(
            bytes.len() >= 20
                && bytes[..4] == [0x7f, b'E', b'L', b'F']
                && bytes[18..20] == [0xb7, 0x00],
            "Release executable is not an ARM64 ELF binary"
        ),
        "x86_64-unknown-linux-gnu" => ensure!(
            bytes.len() >= 20
                && bytes[..4] == [0x7f, b'E', b'L', b'F']
                && bytes[18..20] == [0x3e, 0x00],
            "Release executable is not an x64 ELF binary"
        ),
        _ => bail!("Unsupported release target {}", target.triple),
    }
    Ok(())
}

fn parse_latest_release(bytes: &[u8]) -> Result<StableRelease> {
    let release: LatestRelease =
        serde_json::from_slice(bytes).context("Invalid latest TrueSpec release metadata")?;
    ensure!(!release.draft, "Latest TrueSpec release is still a draft");
    ensure!(
        !release.prerelease,
        "Latest TrueSpec release is a prerelease"
    );
    let version = parse_stable_tag(&release.tag_name)?;
    let page = Url::parse(&release.html_url).context("Latest release has an invalid page URL")?;
    ensure!(
        page.scheme() == "https"
            && page.host_str() == Some("github.com")
            && page.path() == format!("/{REPOSITORY}/releases/tag/{}", release.tag_name)
            && page.query().is_none()
            && page.fragment().is_none()
            && page.username().is_empty()
            && page.password().is_none(),
        "Latest release does not belong to the official TrueSpec repository"
    );
    Ok(StableRelease {
        tag: release.tag_name,
        version,
    })
}

fn parse_stable_tag(tag: &str) -> Result<Version> {
    let version_text = tag
        .strip_prefix('v')
        .context("Latest release tag must begin with 'v'")?;
    let version = Version::parse(version_text)
        .with_context(|| format!("Invalid latest release version: {tag}"))?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "Latest release tag must identify a stable semantic version"
    );
    Ok(version)
}

fn parse_checksum(bytes: &[u8], archive_name: &str) -> Result<String> {
    let text = std::str::from_utf8(bytes).context("Published checksum must be valid UTF-8")?;
    let mut lines = text.lines();
    let line = lines.next().context("Published checksum is empty")?;
    ensure!(
        lines.next().is_none(),
        "Published checksum must contain exactly one line"
    );
    let (digest, filename) = line
        .split_once("  ")
        .context("Published checksum must contain a digest and filename")?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()),
        "Published checksum digest is malformed"
    );
    ensure!(
        filename == archive_name,
        "Published checksum names an unexpected archive"
    );
    Ok(digest.to_ascii_lowercase())
}

fn read_response(response: Response, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        response.status().is_success(),
        "Update download returned HTTP {}",
        response.status()
    );
    if let Some(length) = response.content_length() {
        ensure!(
            length <= limit as u64,
            "Update download exceeds the {limit}-byte limit"
        );
    }
    read_bounded(response, limit)
}

fn read_response_with_hash(response: Response, limit: usize) -> Result<(Vec<u8>, String)> {
    ensure!(
        response.status().is_success(),
        "Update download returned HTTP {}",
        response.status()
    );
    if let Some(length) = response.content_length() {
        ensure!(
            length <= limit as u64,
            "Update download exceeds the {limit}-byte limit"
        );
    }
    read_bounded_with_hash(response, limit)
}

fn read_bounded(reader: impl Read, limit: usize) -> Result<Vec<u8>> {
    Ok(read_bounded_with_hash(reader, limit)?.0)
}

fn read_bounded_with_hash(mut reader: impl Read, limit: usize) -> Result<(Vec<u8>, String)> {
    let mut bytes = Vec::new();
    let mut digest = Sha256::new();
    let mut chunk = [0_u8; 16 * 1024];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        ensure!(
            bytes.len().saturating_add(read) <= limit,
            "Update download exceeds the {limit}-byte limit"
        );
        digest.update(&chunk[..read]);
        bytes.extend_from_slice(&chunk[..read]);
    }
    Ok((bytes, format!("{:x}", digest.finalize())))
}

fn verify_checksum(expected: &str, actual: &str, archive_name: &str) -> Result<()> {
    ensure!(
        actual.eq_ignore_ascii_case(expected),
        "Checksum verification failed for {archive_name}"
    );
    Ok(())
}

fn redirect_allowed(url: &Url, allow_loopback_http: bool) -> bool {
    if url.scheme() == "https" {
        return true;
    }
    allow_loopback_http
        && url.scheme() == "http"
        && url
            .host_str()
            .is_some_and(|host| host == "127.0.0.1" || host == "::1")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::service::TailnetStatus;
    use flate2::{Compression, write::GzEncoder};
    use std::io::Cursor;
    use tar::{Builder, EntryType, Header};

    #[test]
    fn maps_the_four_owned_release_targets() {
        assert_eq!(
            release_target("macos", "aarch64", false).unwrap().triple,
            "aarch64-apple-darwin"
        );
        assert_eq!(
            release_target("macos", "x86_64", false).unwrap().triple,
            "x86_64-apple-darwin"
        );
        assert_eq!(
            release_target("linux", "aarch64", false).unwrap().triple,
            "aarch64-unknown-linux-gnu"
        );
        assert_eq!(
            release_target("linux", "x86_64", false).unwrap().triple,
            "x86_64-unknown-linux-gnu"
        );
    }

    #[test]
    fn rejects_unsupported_and_musl_targets() {
        assert!(release_target("windows", "x86_64", false).is_err());
        assert!(release_target("macos", "riscv64", false).is_err());
        assert!(release_target("linux", "x86_64", true).is_err());
    }

    #[test]
    fn compares_stable_semantic_versions_without_downgrading() {
        assert_eq!(
            decide_version("0.1.1", "v0.1.2").unwrap(),
            VersionDecision::Update(Version::parse("0.1.2").unwrap())
        );
        assert_eq!(
            decide_version("0.1.1", "v0.1.1").unwrap(),
            VersionDecision::Current(Version::parse("0.1.1").unwrap())
        );
        assert_eq!(
            decide_version("0.2.0", "v0.1.2").unwrap(),
            VersionDecision::LocalNewer {
                current: Version::parse("0.2.0").unwrap(),
                latest: Version::parse("0.1.2").unwrap(),
            }
        );
    }

    #[test]
    fn rejects_prerelease_build_and_malformed_release_tags() {
        assert!(decide_version("0.1.1", "0.1.2").is_err());
        assert!(decide_version("0.1.1", "vnext").is_err());
        assert!(decide_version("0.1.1", "v0.1.2-rc.1").is_err());
        assert!(decide_version("0.1.1", "v0.1.2+fixture").is_err());
        assert!(decide_version("not-a-version", "v0.1.2").is_err());
    }

    fn status(state: &'static str, version: Option<&str>, tailnet: TailnetStatus) -> Status {
        Status {
            state,
            version: version.map(str::to_owned),
            pid: Some(42),
            endpoint: Some("http://127.0.0.1:47371/".into()),
            projects: Some(1),
            open_reviews: Some(1),
            tailnet,
            detail: None,
        }
    }

    #[test]
    fn accepts_only_stopped_or_healthy_verified_service_states() {
        let installed_version = Version::parse(env!("CARGO_PKG_VERSION")).unwrap();
        let disabled = TailnetStatus {
            enabled: false,
            https_port: 8443,
            origin: None,
            verified: false,
        };
        assert_eq!(
            prior_service(
                &status("stopped", None, disabled.clone()),
                &installed_version
            )
            .unwrap(),
            PriorService::Stopped
        );
        assert_eq!(
            prior_service(
                &status("running", Some(env!("CARGO_PKG_VERSION")), disabled.clone()),
                &installed_version
            )
            .unwrap(),
            PriorService::Local
        );
        for state in [
            "incompatible",
            "endpoint_collision",
            "unresponsive",
            "starting",
            "failed",
        ] {
            assert!(
                prior_service(
                    &status(state, Some(env!("CARGO_PKG_VERSION")), disabled.clone()),
                    &installed_version
                )
                .is_err()
            );
        }
        let unverified = TailnetStatus {
            enabled: true,
            https_port: 8443,
            origin: Some("https://device.example.ts.net:8443".into()),
            verified: false,
        };
        assert!(
            prior_service(
                &status("running", Some(env!("CARGO_PKG_VERSION")), unverified),
                &installed_version
            )
            .is_err()
        );
    }

    #[test]
    fn reports_exact_service_recovery_commands() {
        assert_eq!(recovery_command(PriorService::Local), "`truespec up`");
        assert_eq!(
            recovery_command(PriorService::Tailnet(9443)),
            "`truespec up --tailnet --tailnet-port 9443`"
        );
    }

    #[test]
    fn failed_pre_replacement_work_removes_only_a_new_service_config() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let paths = ServicePaths {
            config_dir: root.join("config/truespec"),
            state_dir: root.join("state/truespec"),
            data_dir: root.join("data/truespec"),
        };
        paths.ensure().unwrap();
        {
            let _guard = NewServiceConfigGuard::new(&paths).unwrap();
            fs::write(paths.config(), "created by update").unwrap();
        }
        assert!(!paths.config().exists());

        fs::write(paths.config(), "existing").unwrap();
        {
            let _guard = NewServiceConfigGuard::new(&paths).unwrap();
        }
        assert_eq!(fs::read_to_string(paths.config()).unwrap(), "existing");
    }

    fn release_json(tag: &str, draft: bool, prerelease: bool) -> Vec<u8> {
        serde_json::json!({
            "tag_name": tag,
            "draft": draft,
            "prerelease": prerelease,
            "html_url": format!("https://github.com/{REPOSITORY}/releases/tag/{tag}"),
        })
        .to_string()
        .into_bytes()
    }

    #[test]
    fn parses_only_official_stable_release_metadata() {
        assert_eq!(
            parse_latest_release(&release_json("v0.1.2", false, false)).unwrap(),
            StableRelease {
                tag: "v0.1.2".into(),
                version: Version::parse("0.1.2").unwrap(),
            }
        );
        assert!(parse_latest_release(b"not json").is_err());
        assert!(parse_latest_release(&release_json("v0.1.2", true, false)).is_err());
        assert!(parse_latest_release(&release_json("v0.1.2", false, true)).is_err());
        assert!(parse_latest_release(&release_json("next", false, false)).is_err());

        let mut wrong: serde_json::Value =
            serde_json::from_slice(&release_json("v0.1.2", false, false)).unwrap();
        wrong["html_url"] = serde_json::Value::String(
            "https://github.com/other/project/releases/tag/v0.1.2".into(),
        );
        assert!(parse_latest_release(&serde_json::to_vec(&wrong).unwrap()).is_err());
    }

    #[test]
    fn parses_one_strict_checksum_line_for_the_expected_archive() {
        let name = "truespec-aarch64-apple-darwin.tar.gz";
        let digest = "a".repeat(64);
        assert_eq!(
            parse_checksum(format!("{digest}  {name}\n").as_bytes(), name).unwrap(),
            digest
        );
        assert!(parse_checksum(b"", name).is_err());
        assert!(parse_checksum(format!("abc  {name}\n").as_bytes(), name).is_err());
        assert!(parse_checksum(format!("{}  other\n", "a".repeat(64)).as_bytes(), name).is_err());
        assert!(
            parse_checksum(
                format!("{}  {name}\nextra\n", "a".repeat(64)).as_bytes(),
                name
            )
            .is_err()
        );
    }

    #[test]
    fn bounds_downloads_while_hashing_and_detects_digest_mismatch() {
        let bytes = b"archive";
        let (downloaded, digest) = read_bounded_with_hash(Cursor::new(bytes), bytes.len()).unwrap();
        assert_eq!(downloaded, bytes);
        assert_eq!(digest, format!("{:x}", Sha256::digest(bytes)));
        assert!(read_bounded(Cursor::new(bytes), bytes.len() - 1).is_err());
        assert!(verify_checksum(&"0".repeat(64), &digest, "archive").is_err());
        assert!(verify_checksum(&digest.to_uppercase(), &digest, "archive").is_ok());
    }

    #[test]
    fn redirect_policy_allows_only_https_or_test_loopback() {
        assert!(redirect_allowed(
            &Url::parse("https://github.com/release").unwrap(),
            false
        ));
        assert!(!redirect_allowed(
            &Url::parse("http://github.com/release").unwrap(),
            false
        ));
        assert!(redirect_allowed(
            &Url::parse("http://127.0.0.1:9000/release").unwrap(),
            true
        ));
        assert!(!redirect_allowed(
            &Url::parse("http://example.com/release").unwrap(),
            true
        ));
    }

    #[test]
    fn constructs_only_fixed_release_asset_names() {
        let client = ReleaseClient::new(ReleaseSource::official().unwrap()).unwrap();
        let release = StableRelease {
            tag: "v0.1.2".into(),
            version: Version::parse("0.1.2").unwrap(),
        };
        let artifact = client
            .artifact(&release, release_target("macos", "aarch64", false).unwrap())
            .unwrap();
        assert_eq!(
            artifact.archive_name,
            "truespec-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            artifact.archive_url.as_str(),
            "https://github.com/samjingwen/truespec/releases/download/v0.1.2/truespec-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            artifact.checksum_url.as_str(),
            "https://github.com/samjingwen/truespec/releases/download/v0.1.2/truespec-aarch64-apple-darwin.tar.gz.sha256"
        );
    }

    fn archive_with(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
        let encoder = GzEncoder::new(Vec::new(), Compression::default());
        let mut archive = Builder::new(encoder);
        for (path, entry_type, bytes) in entries {
            let mut header = Header::new_gnu();
            header.set_entry_type(*entry_type);
            header.set_mode(if entry_type.is_dir() { 0o755 } else { 0o644 });
            header.set_size(bytes.len() as u64);
            header.set_cksum();
            archive
                .append_data(&mut header, path, Cursor::new(*bytes))
                .unwrap();
        }
        archive.into_inner().unwrap().finish().unwrap()
    }

    fn executable_header(target: ReleaseTarget) -> Vec<u8> {
        let mut bytes = vec![0_u8; 32];
        match target.triple {
            "aarch64-apple-darwin" => {
                bytes[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
                bytes[4..8].copy_from_slice(&[0x0c, 0x00, 0x00, 0x01]);
            }
            "x86_64-apple-darwin" => {
                bytes[..4].copy_from_slice(&[0xcf, 0xfa, 0xed, 0xfe]);
                bytes[4..8].copy_from_slice(&[0x07, 0x00, 0x00, 0x01]);
            }
            "aarch64-unknown-linux-gnu" => {
                bytes[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
                bytes[18..20].copy_from_slice(&[0xb7, 0x00]);
            }
            "x86_64-unknown-linux-gnu" => {
                bytes[..4].copy_from_slice(&[0x7f, b'E', b'L', b'F']);
                bytes[18..20].copy_from_slice(&[0x3e, 0x00]);
            }
            _ => unreachable!(),
        }
        bytes
    }

    #[test]
    fn extracts_exactly_one_expected_native_executable() {
        let target = release_target("macos", "aarch64", false).unwrap();
        let binary = executable_header(target);
        let expected = Path::new("truespec-aarch64-apple-darwin/truespec");
        let archive = archive_with(&[
            ("truespec-aarch64-apple-darwin/", EntryType::Directory, b""),
            (
                "truespec-aarch64-apple-darwin/README.md",
                EntryType::Regular,
                b"readme",
            ),
            (
                "truespec-aarch64-apple-darwin/truespec",
                EntryType::Regular,
                &binary,
            ),
        ]);
        let extracted = extract_executable(&archive, expected, 1024).unwrap();
        assert_eq!(extracted, binary);
        validate_executable_format(&extracted, target).unwrap();
    }

    #[test]
    fn stages_only_the_native_executable_beside_the_installation() {
        let fixture = tempfile::tempdir().unwrap();
        let installed = fixture.path().join("truespec");
        fs::write(&installed, "old").unwrap();
        let target = current_target().unwrap();
        let binary = executable_header(target);
        let release = StableRelease {
            tag: "v1.2.3".into(),
            version: Version::parse("1.2.3").unwrap(),
        };
        let artifact = ReleaseClient::new(ReleaseSource::official().unwrap())
            .unwrap()
            .artifact(&release, target)
            .unwrap();
        let entry = format!("truespec-{}/truespec", target.triple);
        let archive = VerifiedArchive {
            artifact,
            bytes: archive_with(&[(entry.as_str(), EntryType::Regular, &binary)]),
        };

        let staged = stage_executable(&archive, &installed).unwrap();
        assert_eq!(staged.path().parent(), installed.parent());
        assert_eq!(fs::read(staged.path()).unwrap(), binary);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(staged.path()).unwrap().permissions().mode() & 0o777,
                fs::metadata(&installed).unwrap().permissions().mode() & 0o777
            );
        }
        let path = staged.path().to_owned();
        drop(staged);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(installed).unwrap(), "old");
    }

    #[test]
    fn rejects_missing_duplicate_oversized_and_unsafe_archive_entries() {
        let expected = Path::new("truespec-aarch64-apple-darwin/truespec");
        assert!(extract_executable(&archive_with(&[]), expected, 1024).is_err());
        let duplicate = archive_with(&[
            (expected.to_str().unwrap(), EntryType::Regular, b"one"),
            (expected.to_str().unwrap(), EntryType::Regular, b"two"),
        ]);
        assert!(extract_executable(&duplicate, expected, 1024).is_err());
        let oversized =
            archive_with(&[(expected.to_str().unwrap(), EntryType::Regular, b"oversized")]);
        assert!(extract_executable(&oversized, expected, 3).is_err());
        assert!(validate_archive_path(Path::new("../truespec")).is_err());
        assert!(validate_archive_path(Path::new("/absolute/truespec")).is_err());

        let names = (0..=ARCHIVE_ENTRY_LIMIT)
            .map(|index| format!("package/file-{index}"))
            .collect::<Vec<_>>();
        let entries = names
            .iter()
            .map(|name| (name.as_str(), EntryType::Regular, b"".as_slice()))
            .collect::<Vec<_>>();
        assert!(extract_executable(&archive_with(&entries), expected, 1024).is_err());
    }

    #[test]
    fn rejects_links_special_files_and_wrong_native_formats() {
        let expected = Path::new("truespec-aarch64-apple-darwin/truespec");
        let link = archive_with(&[(
            "truespec-aarch64-apple-darwin/link",
            EntryType::Symlink,
            b"",
        )]);
        assert!(extract_executable(&link, expected, 1024).is_err());
        let special =
            archive_with(&[("truespec-aarch64-apple-darwin/device", EntryType::Char, b"")]);
        assert!(extract_executable(&special, expected, 1024).is_err());
        assert!(
            validate_executable_format(
                b"#!/bin/sh\n",
                release_target("macos", "aarch64", false).unwrap()
            )
            .is_err()
        );
    }

    #[cfg(unix)]
    #[test]
    fn validates_staged_execution_and_exact_reported_version() {
        use std::os::unix::fs::PermissionsExt;

        let fixture = tempfile::tempdir().unwrap();
        let good = fixture.path().join("good");
        fs::write(&good, "#!/bin/sh\nprintf 'truespec 1.2.3\\n'\n").unwrap();
        fs::set_permissions(&good, fs::Permissions::from_mode(0o700)).unwrap();
        validate_staged_version(&good, &Version::parse("1.2.3").unwrap()).unwrap();
        assert!(validate_staged_version(&good, &Version::parse("1.2.4").unwrap()).is_err());

        let incompatible = fixture.path().join("incompatible");
        fs::write(&incompatible, "not executable").unwrap();
        fs::set_permissions(&incompatible, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(validate_staged_version(&incompatible, &Version::parse("1.2.3").unwrap()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn installed_path_rejects_symlinks_and_cleans_preflight_probes() {
        let fixture = tempfile::tempdir().unwrap();
        let installed = fixture.path().join("truespec");
        fs::write(&installed, "binary").unwrap();
        let link = fixture.path().join("link");
        std::os::unix::fs::symlink(&installed, &link).unwrap();
        assert!(InstalledExecutable::from_path(&link).is_err());

        InstalledExecutable::from_path(&installed).unwrap();
        let entries = fs::read_dir(fixture.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 2);
        assert!(entries.contains(&installed.file_name().unwrap().to_owned()));
        assert!(entries.contains(&link.file_name().unwrap().to_owned()));
    }

    #[cfg(unix)]
    #[test]
    fn atomically_replaces_only_the_preflighted_path_and_preserves_mode() {
        use std::os::unix::fs::PermissionsExt;

        let fixture = tempfile::tempdir().unwrap();
        let installed_path = fixture.path().join("truespec");
        let other = fixture.path().join("other");
        fs::write(&installed_path, "old").unwrap();
        fs::set_permissions(&installed_path, fs::Permissions::from_mode(0o751)).unwrap();
        fs::write(&other, "other").unwrap();
        let installed = InstalledExecutable::from_path(&installed_path).unwrap();
        let staged_path = fixture.path().join(".staged");
        fs::write(&staged_path, "new").unwrap();
        fs::set_permissions(&staged_path, fs::Permissions::from_mode(0o751)).unwrap();
        let staged = StagedExecutable {
            path: Some(staged_path),
        };

        assert!(staged.install(&installed).unwrap().is_none());

        assert_eq!(fs::read_to_string(&installed_path).unwrap(), "new");
        assert_eq!(fs::read_to_string(&other).unwrap(), "other");
        assert_eq!(
            fs::metadata(&installed_path).unwrap().permissions().mode() & 0o777,
            0o751
        );
    }

    #[test]
    fn replacement_refuses_an_installed_path_changed_after_preflight() {
        let fixture = tempfile::tempdir().unwrap();
        let installed_path = fixture.path().join("truespec");
        fs::write(&installed_path, "old").unwrap();
        let installed = InstalledExecutable::from_path(&installed_path).unwrap();
        fs::write(&installed_path, "changed").unwrap();
        let staged_path = fixture.path().join(".staged");
        fs::write(&staged_path, "new").unwrap();
        let staged = StagedExecutable {
            path: Some(staged_path.clone()),
        };

        assert!(staged.install(&installed).is_err());
        assert_eq!(fs::read_to_string(&installed_path).unwrap(), "changed");
        assert!(!staged_path.exists());
    }
}
