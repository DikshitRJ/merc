//! lean-checker binary: reads the configuration, finds Lean and serves HTTP.
//!
//! Imports: [`lean_checker`] for the service, `tracing_subscriber` for JSON logs.
//! Functions: `main`, `shutdown`.

use std::sync::Arc;

use lean_checker::{Checker, Config, LeanRunner, router};

/// Starts the server and runs until SIGINT or SIGTERM.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .json()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
    let config = Config::from_env()?;
    let runner = LeanRunner::discover(&config.proofs_dir)?;
    tracing::info!(lean_version = %runner.version, addr = %config.addr, "lean-checker starting");
    let checker = Arc::new(Checker::new(runner, config.settings));
    let listener = tokio::net::TcpListener::bind(config.addr).await?;
    axum::serve(listener, router(checker))
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}

/// Resolves on SIGINT or SIGTERM.
async fn shutdown() {
    let ctrl_c = async {
        if let Err(e) = tokio::signal::ctrl_c().await {
            tracing::warn!(error = %e, "no ctrl-c handler");
            std::future::pending::<()>().await;
        }
    };
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(e) => {
                tracing::warn!(error = %e, "no SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! { () = ctrl_c => {}, () = term => {} }
}
