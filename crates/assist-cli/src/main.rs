//! `assist`: the command-line entry point (PLAN.md section 7.1).

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::{Parser, Subcommand};

mod autostart;
mod client;
mod commands;
mod daemon;
mod display;
#[cfg(feature = "voice")]
mod enroll;
mod keystore;
#[cfg(feature = "voice")]
mod listen;
#[cfg(feature = "voice")]
mod models;
mod proactive;
mod repl;
mod setup;
mod shutdown;
mod triggers;

/// Offline-first personal automation and voice assistant.
#[derive(Parser)]
#[command(name = "assist", version, about)]
struct Cli {
    /// Config file [default: config.toml in the user config directory].
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    /// Data directory for the audit log, job history and token [default: the user data
    /// directory].
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start the daemon on the loopback address from [server] bind.
    Serve {
        /// Also open the dashboard in the default browser, signed in; with a daemon already
        /// running, only that.
        #[arg(long)]
        open: bool,
    },
    /// Say something to the daemon and follow the jobs it starts, e.g. assist run open firefox.
    Run {
        /// Show what the sentence would do, without doing it (before the text).
        #[arg(long)]
        explain: bool,
        /// What to say.
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
    },
    /// List active and recent jobs, or show, stop, pause or resume one.
    Job {
        #[command(subcommand)]
        action: Option<JobCommand>,
    },
    /// Show device facts (battery, ...) for writing `if` conditions in [pipes].
    Fact,
    /// Your own Telegram account: login (asks for the API id and hash from my.telegram.org,
    /// your number, the code and your password), logout or status (default).
    Telegram {
        /// `login`, `logout` or `status`.
        action: Option<String>,
    },
    /// Autopilot goals: list, on, off, pause <goal> or resume <goal>.
    Autopilot {
        /// `list` (default), `on`, `off`, `pause` or `resume`.
        action: Option<String>,
        /// The goal for pause and resume.
        goal: Option<String>,
    },
    /// List paired devices, pair a phone or unpair a device.
    Node {
        #[command(subcommand)]
        action: Option<NodeCommand>,
    },
    /// List what the assistant remembers, or forget a record (`forget <id>` or `forget all`).
    Memory {
        /// `forget`.
        action: Option<String>,
        /// A record id, or `all`.
        target: Option<String>,
    },
    /// Manage secrets (API keys). Values are never shown.
    #[command(subcommand)]
    Secret(SecretCommand),
    /// Start the daemon at login (Windows Startup folder, no window; Linux systemd user
    /// service), with the same config and data directory.
    InstallAutostart {
        /// Remove the login entry instead.
        #[arg(long)]
        remove: bool,
    },
    /// Interactive shell without a daemon: type commands, "$ cmd" for the system shell,
    /// "help" for more.
    Shell,
    /// Speak commands to the daemon and hear the replies. Asks before downloading the voice
    /// models the first time.
    #[cfg(feature = "voice")]
    Listen {
        /// Microphone whose name contains this text [default: a connected headset, else the
        /// system default].
        #[arg(long)]
        device: Option<String>,
        /// Record your voiceprint instead, so a spoken "yes" can confirm calls and messages.
        #[arg(long)]
        enroll: bool,
        /// With --enroll: delete the voiceprint.
        #[arg(long, requires = "enroll")]
        forget: bool,
    },
}

#[derive(Subcommand)]
enum JobCommand {
    /// Show the last output of a job.
    Log {
        /// Job id.
        id: u64,
    },
    /// Stop a job by id, or every job with "all".
    Stop {
        /// Job id or "all".
        target: String,
    },
    /// Pause a running job (its whole pipe); resume continues it.
    Pause {
        /// Job id.
        id: String,
    },
    /// Resume a paused job.
    Resume {
        /// Job id.
        id: String,
    },
}

#[derive(Subcommand)]
enum NodeCommand {
    /// Pair a phone: shows a code to scan in the Assist app (works once, for 5 minutes).
    Pair,
    /// Unpair a device by name or key; asks first.
    Remove {
        /// The device's name or key.
        device: String,
    },
}

#[derive(Subcommand)]
enum SecretCommand {
    /// List secret names.
    List,
    /// Store or replace a secret; the value is read from stdin.
    Set {
        /// Name: a-z, 0-9, _ and -.
        name: String,
    },
    /// Delete a secret.
    Delete {
        /// Name.
        name: String,
    },
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let paths = setup::Paths::resolve(cli.config, cli.data_dir)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    runtime.block_on(async {
        match cli.command {
            Command::Serve { open } => daemon::run(paths, open).await?,
            Command::Run {
                explain: true,
                text,
            } => commands::explain(&paths, &text.join(" ")).await?,
            Command::Run { text, .. } => return commands::run(&paths, &text.join(" ")).await,
            Command::Job { action: None } => commands::jobs(&paths).await?,
            Command::Job {
                action: Some(JobCommand::Log { id }),
            } => commands::log(&paths, id).await?,
            Command::Job {
                action: Some(JobCommand::Stop { target }),
            } => commands::stop(&paths, &target).await?,
            Command::Job {
                action: Some(JobCommand::Pause { id }),
            } => commands::hold(&paths, &id, true).await?,
            Command::Job {
                action: Some(JobCommand::Resume { id }),
            } => commands::hold(&paths, &id, false).await?,
            Command::Fact => commands::facts(&paths).await?,
            Command::Autopilot { action, goal } => {
                commands::autopilot(&paths, action.as_deref(), goal).await?;
            }
            Command::Node { action: None } => commands::nodes(&paths, None).await?,
            Command::Node {
                action: Some(NodeCommand::Pair),
            } => commands::pair(&paths).await?,
            Command::Node {
                action: Some(NodeCommand::Remove { device }),
            } => commands::nodes(&paths, Some(&device)).await?,
            Command::Memory { action, target } => {
                commands::memory(&paths, action.as_deref(), target.as_deref()).await?;
            }
            Command::Telegram { action } => commands::telegram(&paths, action.as_deref()).await?,
            Command::Secret(SecretCommand::List) => commands::secret_list(&paths).await?,
            Command::Secret(SecretCommand::Set { name }) => {
                commands::secret_set(&paths, &name).await?;
            }
            Command::Secret(SecretCommand::Delete { name }) => {
                commands::secret_delete(&paths, &name).await?;
            }
            Command::Shell => repl::run(paths).await?,
            Command::InstallAutostart { remove } => autostart::run(&paths, remove)?,
            #[cfg(feature = "voice")]
            Command::Listen {
                device,
                enroll: true,
                forget,
            } => enroll::run(&paths, device, forget).await?,
            #[cfg(feature = "voice")]
            Command::Listen { device, .. } => listen::run(&paths, device).await?,
        }
        Ok(ExitCode::SUCCESS)
    })
}
