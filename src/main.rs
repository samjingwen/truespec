mod anchor;
mod inbox;
mod initialize;
mod integration;
mod markdown;
mod project;
mod review;
mod service;
mod service_registry;
mod source;
mod tailnet;
mod update;
mod web;

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use inbox::PROTOCOL_VERSION;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Initialize this repository and install coding integrations.
    Init {
        /// Document source adapter. Detected when omitted.
        #[arg(long)]
        source: Option<String>,
        /// Source directory relative to the repository root.
        #[arg(long)]
        source_path: Option<PathBuf>,
        /// Coding integration to install. Repeat to install several.
        #[arg(long = "integration", conflicts_with = "all")]
        integration: Vec<String>,
        /// Install every supported integration.
        #[arg(long, conflicts_with = "integration")]
        all: bool,
        /// Replace differing generated integration files.
        #[arg(long)]
        force: bool,
        /// Create or update a repository source override.
        #[arg(long)]
        repo: bool,
        /// Permanently discard local review state and create a new workspace identity.
        #[arg(long)]
        reset_state: bool,
    },
    /// Update to the latest stable TrueSpec release.
    Update,
    /// Start the shared TrueSpec background service.
    Up {
        /// Expose browser review routes privately through Tailscale Serve.
        #[arg(long)]
        tailnet: bool,
        /// Dedicated Tailscale Serve HTTPS port.
        #[arg(long, requires = "tailnet")]
        tailnet_port: Option<u16>,
        /// Emit machine-readable status.
        #[arg(long)]
        json: bool,
    },
    /// Show shared TrueSpec background service status.
    Status {
        /// Emit machine-readable status.
        #[arg(long)]
        json: bool,
    },
    /// Stop the shared TrueSpec background service.
    Down {
        /// Emit machine-readable status.
        #[arg(long)]
        json: bool,
    },
    #[command(hide = true)]
    Service {
        #[command(subcommand)]
        command: ServiceCommand,
    },
    #[command(hide = true)]
    Connector {
        #[arg(long)]
        root: Option<PathBuf>,
        #[arg(long, default_value_t = PROTOCOL_VERSION)]
        protocol: u8,
        #[command(subcommand)]
        command: ConnectorCommand,
    },
    #[command(hide = true)]
    UpdateHandoff {
        #[arg(long)]
        protocol: u8,
        #[arg(long)]
        installed_binary: PathBuf,
        #[arg(long)]
        plan: PathBuf,
        #[command(subcommand)]
        command: UpdateHandoffCommand,
    },
}

#[derive(Subcommand)]
enum ServiceCommand {
    Run,
}

#[derive(Subcommand)]
enum ConnectorCommand {
    /// Pair with the open review or start a new review if the previous one ended.
    Attach {
        #[arg(long)]
        kind: String,
        #[arg(long)]
        destination: String,
        #[arg(long)]
        label: String,
    },
    /// Lease the oldest undelivered batch for this connection.
    Poll {
        #[arg(long)]
        connection: String,
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(0..=300))]
        wait: u64,
    },
    /// Record that the paired conversation accepted a batch.
    Delivered {
        batch_id: String,
        #[arg(long)]
        connection: String,
        #[arg(long)]
        lease: String,
        #[arg(long)]
        receipt: String,
    },
    /// Release a lease and retry delivery after a delay.
    Defer {
        batch_id: String,
        #[arg(long)]
        connection: String,
        #[arg(long)]
        lease: String,
        #[arg(long, default_value_t = 5, value_parser = clap::value_parser!(u32).range(1..=300))]
        retry_after: u32,
    },
    /// Store one completed harness reply for a delivered batch.
    Respond {
        batch_id: String,
        #[arg(long)]
        connection: String,
        #[arg(long)]
        reply_id: String,
        /// Read Markdown from this file, or use - for stdin.
        #[arg(long)]
        body_file: PathBuf,
    },
}

#[derive(Subcommand)]
enum UpdateHandoffCommand {
    Preflight,
    Activate,
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Init {
            source,
            source_path,
            integration,
            all,
            force,
            repo,
            reset_state,
        } => {
            let root = project::ProjectConfig::repository_root()?;
            let paths = service::ServicePaths::resolve()?;
            let global_path = paths.user_config();
            let mut global = project::GlobalConfig::load(&global_path)?;
            let source_requested = source.is_some() || source_path.is_some();
            let repository_override = project::ProjectConfig::path(&root).is_file();
            let config = if repo {
                if source_requested {
                    project::ProjectConfig::initialize(
                        &root,
                        source.as_deref(),
                        source_path.as_deref(),
                    )?
                } else {
                    project::ProjectConfig::resolve(&root, &global)?
                }
            } else {
                if source_requested {
                    let resolved =
                        global.resolve_source(&root, source.as_deref(), source_path.as_deref())?;
                    global.set_resolved_source(&resolved);
                }
                project::ProjectConfig::resolve(&root, &global)?
            };
            let integrations =
                initialize::select_integrations(&integration, all, global.integrations())?;
            if all || !integration.is_empty() || global.integrations().is_empty() {
                global.set_integrations(integrations.iter().map(|integration| integration.id()));
            }
            let context = integration::InstallContext {
                binary: std::env::current_exe()?.canonicalize()?,
                config_dir: integration::config_dir()?,
            };
            let plan = initialize::InitPlan::build(
                &root,
                initialize::InitConfiguration {
                    effective: &config,
                    write_repository: repo,
                    global: &global,
                    global_path: &global_path,
                },
                &integrations,
                &context,
                force,
            )?;
            let mut client = service::ServiceClient::open()?;
            client.up()?;
            let changed = plan.apply()?;
            let state_reset = if reset_state {
                eprintln!(
                    "Resetting local TrueSpec review state. Drafts, reviews, batches, replies, and connector bindings will be permanently deleted."
                );
                let maintenance = service::MaintenanceLock::acquire()?;
                client.pause_for_maintenance()?;
                let reset = service::reset_stopped_workspace(&root, &maintenance);
                drop(maintenance);
                let reset = match reset {
                    Ok(reset) => reset,
                    Err(error) => {
                        let _ = client.up();
                        return Err(error);
                    }
                };
                if reset.cleanup_incomplete {
                    eprintln!(
                        "Fresh review state is active, but quarantined old state could not be fully deleted. Inspect `truespec/` for a `.state-reset-*` directory."
                    );
                }
                client.up()?;
                reset.reset
            } else {
                false
            };
            let registered = client.register(&root).context(
                "TrueSpec initialized the repository files, but workspace registration did not complete. Re-run `truespec init` after fixing the service error.",
            )?;
            println!("Initialized TrueSpec in {}", root.display());
            println!(
                "Document source: {} ({})",
                config.adapter().label(),
                config.source_path().display()
            );
            if source_requested && !repo && repository_override {
                println!(
                    "Repository source override remains active; global source defaults were updated."
                );
            }
            for path in changed {
                println!("Installed {}", path.display());
            }
            if state_reset {
                println!("Reset local review state.");
            }
            println!("Workspace: {}", registered.workspace_id);
            Ok(())
        }
        Command::Update => update::run(),
        Command::Up {
            tailnet,
            tailnet_port,
            json,
        } => {
            let mut client = service::ServiceClient::open()?;
            let status = if tailnet {
                client.up_tailnet(tailnet_port.unwrap_or(service::DEFAULT_TAILNET_PORT))?
            } else {
                client.up()?
            };
            print_service_status(&status, json)
        }
        Command::Status { json } => {
            let status = service::ServiceClient::open()?.status()?;
            print_service_status(&status, json)
        }
        Command::Down { json } => {
            let mut client = service::ServiceClient::open()?;
            let stopped = client.down()?;
            let status = client.status()?;
            if !json {
                println!(
                    "{}",
                    if stopped {
                        "TrueSpec service stopped."
                    } else {
                        "TrueSpec service is already stopped."
                    }
                );
            }
            print_service_status(&status, json)
        }
        Command::Service {
            command: ServiceCommand::Run,
        } => service::run_daemon_entry(),
        Command::Connector {
            root,
            protocol,
            command,
        } => {
            ensure!(
                protocol == PROTOCOL_VERSION,
                "Unsupported connector protocol {protocol}; expected {PROTOCOL_VERSION}. Refresh the installed integration. For OpenCode, run `truespec init --integration opencode --force`."
            );
            connector(root.as_deref(), command)
        }
        Command::UpdateHandoff {
            protocol,
            installed_binary,
            plan,
            command,
        } => {
            ensure!(
                protocol == update::HANDOFF_PROTOCOL,
                "Unsupported update handoff protocol {protocol}; expected {}.",
                update::HANDOFF_PROTOCOL
            );
            match command {
                UpdateHandoffCommand::Preflight => {
                    update::handoff_preflight(&installed_binary, &plan)
                }
                UpdateHandoffCommand::Activate => {
                    update::handoff_activate(&installed_binary, &plan)
                }
            }
        }
    }
}

fn print_service_status(status: &service::Status, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string(status)?);
        return Ok(());
    }
    println!("TrueSpec service: {}", status.state);
    if let Some(version) = &status.version {
        println!("Version: {version}");
    }
    if let Some(pid) = status.pid {
        println!("PID: {pid}");
    }
    if let Some(endpoint) = &status.endpoint {
        println!("Endpoint: {endpoint}");
    }
    if let Some(projects) = status.projects {
        println!("Projects: {projects}");
    }
    if let Some(open_reviews) = status.open_reviews {
        println!("Open reviews: {open_reviews}");
    } else if matches!(status.state, "running" | "incompatible") {
        println!("Open reviews: unknown (workspace state is still loading)");
    }
    if status.tailnet.enabled {
        println!(
            "Tailnet: {}",
            if status.tailnet.verified {
                "verified"
            } else {
                "unverified"
            }
        );
        if let Some(origin) = &status.tailnet.origin {
            println!("Tailnet origin: {origin}");
        }
        println!("Tailnet HTTPS port: {}", status.tailnet.https_port);
    } else {
        println!("Tailnet: disabled");
    }
    if let Some(detail) = &status.detail {
        println!("Detail: {detail}");
    }
    Ok(())
}

fn connector(root: Option<&std::path::Path>, command: ConnectorCommand) -> Result<()> {
    let root = configured_root(root)?;
    let workspace_plan = if matches!(&command, ConnectorCommand::Attach { .. }) {
        let paths = service::ServicePaths::resolve()?;
        let global = project::GlobalConfig::load(&paths.user_config())?;
        let config = project::ProjectConfig::resolve(&root, &global)?;
        config.adapter().open(&root, config.source_path())?;
        review::Store::preflight_existing(&root)?;
        Some(initialize::WorkspacePlan::build(&root)?)
    } else {
        None
    };
    let mut client = service::ServiceClient::open()?;
    client.ensure_up()?;
    if let Some(plan) = workspace_plan {
        plan.apply()?;
        client.register(&root).context(
            "TrueSpec prepared this repository, but workspace registration did not complete. Retry the review command after fixing the service error.",
        )?;
    }
    let output = match command {
        ConnectorCommand::Attach {
            kind: name,
            destination,
            label,
        } => serde_json::to_value(client.attach(&service::AttachRequest {
            protocol: PROTOCOL_VERSION,
            root,
            kind: name,
            destination,
            label,
        })?)?,
        ConnectorCommand::Poll { connection, wait } => {
            let workspace = client.resolve(&root)?;
            client.poll(&service::PollRequest {
                protocol: PROTOCOL_VERSION,
                workspace_id: workspace.workspace_id,
                connection,
                wait_seconds: wait,
            })?
        }
        ConnectorCommand::Delivered {
            batch_id,
            connection,
            lease,
            receipt,
        } => {
            let workspace = client.resolve(&root)?;
            client.delivered(&service::DeliveryRequest {
                protocol: PROTOCOL_VERSION,
                workspace_id: workspace.workspace_id,
                connection,
                batch_id,
                lease,
                receipt,
            })?
        }
        ConnectorCommand::Defer {
            batch_id,
            connection,
            lease,
            retry_after,
        } => {
            let workspace = client.resolve(&root)?;
            client.defer(&service::DeferRequest {
                protocol: PROTOCOL_VERSION,
                workspace_id: workspace.workspace_id,
                connection,
                batch_id,
                lease,
                delay_seconds: retry_after,
            })?
        }
        ConnectorCommand::Respond {
            batch_id,
            connection,
            reply_id,
            body_file,
        } => {
            let body = read_reply_body(&body_file)?;
            let workspace = client.resolve(&root)?;
            client.respond(&service::RespondRequest {
                protocol: PROTOCOL_VERSION,
                workspace_id: workspace.workspace_id,
                connection,
                batch_id,
                reply_id,
                body,
            })?
        }
    };
    println!("{}", serde_json::to_string(&output)?);
    Ok(())
}

fn configured_root(root: Option<&Path>) -> Result<PathBuf> {
    Ok(match root {
        Some(root) => root.canonicalize()?,
        None => std::env::current_dir()?.canonicalize()?,
    })
}

fn read_reply_body(path: &Path) -> Result<String> {
    const LIMIT: u64 = 1024 * 1024;
    let mut bytes = Vec::new();
    if path == Path::new("-") {
        io::stdin().take(LIMIT + 1).read_to_end(&mut bytes)?;
    } else {
        File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
    }
    ensure!(bytes.len() as u64 <= LIMIT, "Agent reply exceeds 1 MiB");
    Ok(String::from_utf8(bytes)?)
}
