//! The Merc agent binary.
//!
//! Loads the settings from the environment, connects Postgres and runs one of the commands
//! below. `--demo` uses a fake chain, fake models and a fake lean-checker, so it needs only
//! Postgres. A live tick uses the real models (Cloudflare AI Gateway, paid with x402) unless
//! the test flag `--fake-models` is set.
//!
//! Commands: `migrate`, `check-config`, `tick`, `run`, `heartbeat`.
//!
//! Imports: `settings`, `live`, `demo`, `models`, `runner`.
//! Functions: `main`.

mod demo;
mod live;
mod models;
mod runner;
mod settings;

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
}

impl From<Command> for runner::Action {
    fn from(command: Command) -> Self {
        match command {
            Command::Migrate => Self::Migrate,
            Command::CheckConfig { offline } => Self::CheckConfig { offline },
            Command::Tick { once } => Self::Tick { once },
            Command::Run => Self::Run,
            Command::Heartbeat => Self::Heartbeat,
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
    let settings = settings::Settings::from_env(cli.demo)?;
    runner::run(cli.demo, cli.fake_models, cli.command.into(), settings).await
}
