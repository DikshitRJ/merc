//! The Merc agent binary.
//!
//! Loads the settings from the environment, connects Postgres and runs one of the commands
//! below. `--demo` uses a fake chain, fake models and a fake lean-checker, so it needs only
//! Postgres. A live tick uses the real models (Cloudflare AI Gateway, paid with x402) unless
//! the test flag `--fake-models` is set.
//!
//! Commands: `migrate`, `check-config`, `tick`, `run`, `heartbeat`, `identity`, `topics`.
//! `topics` needs only the operator variables, so it runs before the full settings load.
//!
//! Imports: `settings`, `live`, `demo`, `models`, `front`, `identity_cmd`, `topics_cmd`, `runner`.
//! Functions: `main`.

mod demo;
mod front;
mod identity_cmd;
mod live;
mod models;
mod runner;
mod settings;
mod topics_cmd;

use anyhow::Result;
use clap::{Parser, Subcommand};

/// The command line.
#[derive(Debug, Parser)]
#[command(name = "merc", version, about = "The Merc agent")]
struct Cli {
    /// Use the fake chain, fake models and fake lean-checker. Needs only Postgres.
    #[arg(long, global = true)]
    demo: bool,
    /// Run live ticks with the fake models (test only). The default uses the real models.
    #[arg(long, global = true)]
    fake_models: bool,
    /// What to do.
    #[command(subcommand)]
    command: Command,
}

/// What `merc` can do.
#[derive(Debug, Subcommand)]
enum Command {
    /// Apply the database migrations.
    Migrate,
    /// Check the settings. `--offline` skips every network call.
    CheckConfig {
        /// Parse the settings only.
        #[arg(long)]
        offline: bool,
    },
    /// Run ticks. One tick with `--once`, else one every `TICK_SECS`.
    Tick {
        /// Run one tick and exit.
        #[arg(long)]
        once: bool,
    },
    /// Run the tick loop and the heartbeat job.
    Run,
    /// Send one vault heartbeat.
    Heartbeat,
    /// Print or publish the identity records (merc.eth, ERC-8004, HCS-11, HCS-14).
    Identity {
        /// What to do.
        #[command(subcommand)]
        action: IdentityCommand,
    },
    /// Create the HCS topics of `deploy/.env`. Needs only the operator account and key.
    Topics {
        /// What to do.
        #[command(subcommand)]
        action: TopicsCommand,
    },
}

/// What `merc identity` can do.
#[derive(Debug, Subcommand)]
enum IdentityCommand {
    /// Print every record as JSON. Sends nothing.
    Print,
    /// Send the records. Needs funded keys: the human runs it.
    Publish {
        /// Set the merc.eth text records on Sepolia.
        #[arg(long)]
        ens: bool,
        /// Register the agent in the ERC-8004 identity registry on Hedera.
        #[arg(long)]
        register: bool,
        /// Really send the transactions. Without it the command prints a dry run.
        #[arg(long)]
        confirm: bool,
    },
}

/// What `merc topics` can do.
#[derive(Debug, Subcommand)]
enum TopicsCommand {
    /// Create the five HCS topics and print their `HCS_TOPIC_*` lines. Costs HBAR: the human
    /// runs it.
    Create {
        /// Really send the transactions. Without it the command prints a dry run.
        #[arg(long)]
        confirm: bool,
    },
}

impl From<Command> for runner::Action {
    fn from(command: Command) -> Self {
        match command {
            Command::Migrate => Self::Migrate,
            Command::CheckConfig { offline } => Self::CheckConfig { offline },
            Command::Tick { once } => Self::Tick { once },
            Command::Run => Self::Run,
            Command::Heartbeat => Self::Heartbeat,
            Command::Identity { action } => Self::Identity(match action {
                IdentityCommand::Print => identity_cmd::IdentityAction::Print,
                IdentityCommand::Publish {
                    ens,
                    register,
                    confirm,
                } => identity_cmd::IdentityAction::Publish {
                    ens,
                    register,
                    confirm,
                },
            }),
            Command::Topics { action } => Self::Topics(match action {
                TopicsCommand::Create { confirm } => topics_cmd::TopicsAction::Create { confirm },
            }),
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    // A missing deploy/.env is normal in CI and in containers.
    let _ = dotenvy::from_filename("../deploy/.env");
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let cli = Cli::parse();
    let action: runner::Action = cli.command.into();
    // Topics come before the full settings: the topic ids are what the settings still lack.
    if let runner::Action::Topics(topics) = action {
        return topics_cmd::run(topics).await;
    }
    let settings = settings::Settings::from_env(cli.demo)?;
    Box::pin(runner::run(cli.demo, cli.fake_models, action, settings)).await
}
