//! Runs a command: wires the dependencies and drives the engine.
//!
//! Imports: `merc-graph` (engine), `merc-store`, `crate::live`, `crate::demo`, `crate::models`,
//! `crate::front`, `crate::identity_cmd`.
//! Exports: [`Action`], [`run`].
//! Functions: [`run`], `run_real`, `make_front`, `sync_budget`, `budget_day_loop`, `drive`,
//! `build_app`, `serve_desk`, `stop_on_signal`, `tick_loop`, `heartbeat_loop`.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::{NaiveTime, Utc};
use merc_api::UcpDeposits;
use merc_chain::{PoolReader, VaultReader};
use merc_domain::Price;
use merc_graph::{Chain, Engine, Env};
use merc_models::fake::{FakeDecisionModel, FakeEmbedder, FakeLlm};
use merc_models::{BudgetTracker, DecisionModel, Embedder, Llm};
use merc_store::Store;
use merc_tools::{LeanClient, Scopes};
use tokio::sync::watch;

use crate::front::{self, AnyDeposits, AnyEmbedder, Front};
use crate::identity_cmd::{self, IdentityAction};
use crate::settings::Settings;
use crate::topics_cmd::TopicsAction;
use crate::{demo, live, models};

/// A command after parsing.
#[derive(Debug, Clone, Copy)]
pub enum Action {
    /// Apply migrations.
    Migrate,
    /// Check the settings.
    CheckConfig {
        /// Skip network calls.
        offline: bool,
    },
    /// Run ticks.
    Tick {
        /// One tick, then exit.
        once: bool,
    },
    /// Tick loop and heartbeat job.
    Run,
    /// One heartbeat.
    Heartbeat,
    /// Print or publish the identity records.
    Identity(IdentityAction),
    /// Create the HCS topics. `main` runs it before the settings load, so `run` never sees it.
    Topics(TopicsAction),
}

/// Runs `action` with `settings`.
///
/// # Errors
/// Returns the first error. A live tick without `--fake-models` needs the model settings.
pub async fn run(
    demo_mode: bool,
    fake_models: bool,
    action: Action,
    settings: Settings,
) -> Result<()> {
    if let Action::CheckConfig { offline: true } = action {
        println!("config ok");
        return Ok(());
    }
    if let Action::Identity(identity_action) = action {
        return identity_cmd::run(identity_action, &settings).await;
    }
    let store = Store::connect(&settings.database_url, 5)
        .await
        .context("cannot connect to Postgres")?;
    if matches!(action, Action::Migrate) || demo_mode {
        store.migrate().await.context("migration failed")?;
        if matches!(action, Action::Migrate) {
            println!("migrations applied");
            return Ok(());
        }
    }
    let scopes = Scopes::load(&settings.prompts_dir.join("tools/scopes.json"))
        .context("cannot load tools/scopes.json")?;

    if demo_mode {
        let lean = demo::lean_checker().await?;
        let (llm, decision, embedder) = demo::models();
        let front = make_front(
            action,
            &store,
            AnyEmbedder::Fake(FakeEmbedder::new(1024)),
            &settings,
        )?;
        let env = Env::new(
            store,
            demo::chain(),
            llm,
            decision,
            embedder,
            scopes,
            settings.graph.clone(),
        )
        .with_lean(LeanClient::new(&lean, Duration::from_secs(5))?);
        let engine = Arc::new(Engine::new(env, &settings.database_url).await?);
        return drive(&engine, action, &settings, front).await;
    }

    let live_settings = settings
        .live
        .as_ref()
        .context("live settings are missing")?;
    let chain = live::connect(&settings, live_settings)?;
    if let Action::CheckConfig { .. } = action {
        return check_live(&chain, &settings).await;
    }
    let lean = LeanClient::new(
        &settings.lean_url,
        Duration::from_secs(settings.lean_timeout_secs),
    )?;
    if matches!(action, Action::Tick { .. } | Action::Run) && !fake_models {
        return Box::pin(run_real(store, chain, lean, scopes, action, &settings)).await;
    }
    let (llm, decision) = live_test_models(&chain, &settings, &live_settings.network).await?;
    let front = make_front(
        action,
        &store,
        AnyEmbedder::Fake(FakeEmbedder::new(1024)),
        &settings,
    )?;
    let env = Env::new(
        store,
        chain,
        llm,
        decision,
        FakeEmbedder::new(1024),
        scopes,
        settings.graph.clone(),
    )
    .with_lean(lean);
    let engine = Arc::new(Engine::new(env, &settings.database_url).await?);
    Box::pin(drive(&engine, action, &settings, front)).await
}

/// Refuses `--fake-models` on mainnet: scripted models must never trade real money.
fn refuse_on_mainnet(network: &str) -> Result<()> {
    anyhow::ensure!(
        network != "mainnet",
        "--fake-models is for testnet only and never runs on mainnet"
    );
    Ok(())
}

/// The scripted models of a live test tick (`--fake-models`, testnet only). The plan buys just
/// below the live pool price, so Prove, Guard and Execute check real receipts.
async fn live_test_models<C: PoolReader + VaultReader>(
    chain: &C,
    settings: &Settings,
    network: &str,
) -> Result<(FakeLlm, FakeDecisionModel)> {
    refuse_on_mainnet(network)?;
    let target = settings.graph.targets.first().context("no target token")?;
    let pool = chain
        .pool_state(&target.pool)
        .await
        .context("pool read for the test plan")?;
    let rate = chain
        .rate_of(&target.evm)
        .await
        .context("rate read for the test plan")?;
    let (llm, decision, _) = demo::live_models(&target.pool, pool.price.get(), rate.get());
    Ok((llm, decision))
}

/// Builds the public server parts for `run`. Other actions need none.
///
/// Without live settings (`--demo`) the deposits run on a fake chain, so the checkout works
/// without a network.
fn make_front(
    action: Action,
    store: &Store,
    embedder: AnyEmbedder,
    settings: &Settings,
) -> Result<Option<Front>> {
    if !matches!(action, Action::Run) {
        return Ok(None);
    }
    let vault = settings.graph.vault_address.clone();
    let deposits = match &settings.live {
        Some(live_settings) => AnyDeposits::Live(UcpDeposits::new(
            Arc::new(live::deposit_side(settings, live_settings)?),
            vault,
        )),
        None => AnyDeposits::Fake(UcpDeposits::new(
            Arc::new(demo::chain().with_share_price(Price::new(100_000_000))),
            vault,
        )),
    };
    let address = front::agent_address(settings)?;
    Ok(Some(Front::new(
        store.clone(),
        embedder,
        deposits,
        settings,
        &address,
    )))
}

/// Runs ticks with the real models: builds the paying clients, syncs the budget and drives.
async fn run_real<C: Chain>(
    store: Store,
    chain: C,
    lean: LeanClient,
    scopes: Scopes,
    action: Action,
    settings: &Settings,
) -> Result<()> {
    let model_settings = models::ModelSettings::from_env(settings.graph.judge_horizon_h)?;
    let real = models::build(&model_settings, &settings.prompts_dir)?;
    let front = make_front(
        action,
        &store,
        AnyEmbedder::Real(real.embedder.clone()),
        settings,
    )?;
    tracing::info!(payer = %real.payer_address, "x402 payer ready: top it up with USDC on Base");
    sync_budget(&store, &real.budget).await?;
    tokio::spawn(budget_day_loop(store.clone(), Arc::clone(&real.budget)));
    #[cfg(unix)]
    let _reload = real.prompts.reload_on_sighup()?;
    let env = Env::new(
        store,
        chain,
        real.llm,
        real.decision,
        real.embedder,
        scopes,
        settings.graph.clone(),
    )
    .with_lean(lean)
    .with_budget(real.budget, real.payments)
    .with_prompts(real.prompts);
    let engine = Arc::new(Engine::new(env, &settings.database_url).await?);
    drive(&engine, action, settings, front).await
}

/// Starts today's budget from what the `payments` table says was spent since midnight UTC.
async fn sync_budget(store: &Store, budget: &BudgetTracker) -> Result<()> {
    let midnight = Utc::now().date_naive().and_time(NaiveTime::MIN).and_utc();
    budget.new_day();
    budget.record_spend(
        store
            .spent_since(midnight)
            .await
            .context("cannot read today's payments")?,
    );
    Ok(())
}

/// Resets the budget when the UTC day changes.
async fn budget_day_loop(store: Store, budget: Arc<BudgetTracker>) {
    let mut day = Utc::now().date_naive();
    loop {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let today = Utc::now().date_naive();
        if today != day {
            // Move on to the new day only after the sync worked, so a failed sync is retried
            // at the next check.
            match sync_budget(&store, &budget).await {
                Ok(()) => day = today,
                Err(error) => tracing::error!(%error, "budget day reset failed: will retry"),
            }
        }
    }
}

/// Reads the vault and the mirror node once, to prove the settings work.
async fn check_live<C: Chain>(chain: &C, settings: &Settings) -> Result<()> {
    let target = settings.graph.targets.first().context("no target")?;
    let rate = chain
        .rate_of(&target.evm)
        .await
        .context("vault rate read failed")?;
    let nav = chain.nav().await.context("vault NAV read failed")?;
    let info = chain
        .token_info(&target.token_id)
        .await
        .context("mirror node read failed")?;
    println!("config ok: {} rate {rate:?} nav {nav:?}", info.symbol);
    Ok(())
}

/// Runs the engine commands.
async fn drive<C, L, D, E>(
    engine: &Arc<Engine<C, L, D, E>>,
    action: Action,
    settings: &Settings,
    front: Option<Front>,
) -> Result<()>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    match action {
        Action::Tick { once } => {
            tick_loop(engine, settings.tick_secs, once, stop_on_signal()).await
        }
        Action::Run => {
            // Build the public server first: a bad pay-to address or URL must stop the process
            // before a tick starts.
            let app = build_app(engine.clone(), settings, front)?;
            let stop = stop_on_signal();
            tokio::try_join!(
                tick_loop(engine, settings.tick_secs, false, stop.clone()),
                heartbeat_loop(engine, settings.heartbeat_secs, stop.clone()),
                serve_desk(app, settings, stop)
            )?;
            Ok(())
        }
        Action::Heartbeat => {
            let tx = engine.heartbeat().await?;
            println!("heartbeat {}", tx.tx_id);
            Ok(())
        }
        Action::Migrate | Action::CheckConfig { .. } | Action::Identity(_) | Action::Topics(_) => {
            Ok(())
        }
    }
}

/// Returns a receiver that turns `true` when the process gets SIGINT or SIGTERM.
///
/// The loops finish the work in hand and then stop, and the server drains its requests.
fn stop_on_signal() -> watch::Receiver<bool> {
    let (tx, rx) = watch::channel(false);
    tokio::spawn(async move {
        shutdown_signal().await;
        tracing::info!("shutdown signal received: finishing the work in hand");
        let _ = tx.send(true);
    });
    rx
}

/// Waits for SIGINT (Ctrl-C) or, on unix, SIGTERM.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut term) = signal(SignalKind::terminate()) {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = term.recv() => {}
            }
            return;
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Sleeps `secs` or until `stop` turns true. Returns true when the process must stop.
async fn pause(secs: u64, stop: &mut watch::Receiver<bool>) -> bool {
    tokio::select! {
        () = tokio::time::sleep(Duration::from_secs(secs)) => *stop.borrow(),
        _ = stop.changed() => true,
    }
}

/// Builds the public router: the RFQ desk (MCP at `/mcp`, A2A at `/a2a`), the x402 read API at
/// `/v1/*`, the UCP checkout, the agent card and the registration file.
///
/// # Errors
/// Returns an error when the server settings are missing or bad (pay-to address, facilitator URL,
/// public URL).
fn build_app<C, L, D, E>(
    engine: Arc<Engine<C, L, D, E>>,
    settings: &Settings,
    front: Option<Front>,
) -> Result<axum::Router>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    let front = front.context("the public server settings are missing")?;
    let services = merc_api::Services {
        desk: engine,
        reads: front.reads,
        deposits: front.deposits,
        registration: front.registration,
    };
    merc_api::app(services, &settings.api, &front.pay)
        .context("cannot build the public server (check READ_API_PAY_TO and X402_FACILITATOR_URL)")
}

/// Serves `app` until `stop` turns true, then lets the running requests finish.
async fn serve_desk(
    app: axum::Router,
    settings: &Settings,
    mut stop: watch::Receiver<bool>,
) -> Result<()> {
    let listener = tokio::net::TcpListener::bind(&settings.api_bind)
        .await
        .with_context(|| format!("cannot listen on {}", settings.api_bind))?;
    tracing::info!(bind = %settings.api_bind, "RFQ desk is listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = stop.wait_for(|stopped| *stopped).await;
        })
        .await
        .context("the RFQ desk stopped")
}

/// Runs a tick now and then every `secs`. A failed tick is logged and the loop goes on, except
/// with `once`, where the error is the exit status. A stop signal ends the loop between ticks.
async fn tick_loop<C, L, D, E>(
    engine: &Engine<C, L, D, E>,
    secs: u64,
    once: bool,
    mut stop: watch::Receiver<bool>,
) -> Result<()>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    loop {
        match engine.run_tick().await {
            Ok(report) => println!(
                "tick={} outcome={}",
                report.tick_id,
                report.outcome.as_str()
            ),
            Err(error) if once => return Err(error.into()),
            Err(error) => tracing::error!(%error, "tick failed"),
        }
        if once || pause(secs, &mut stop).await {
            return Ok(());
        }
    }
}

/// Sends a heartbeat every `secs`. A failure is logged: the dead man's switch is the backstop.
async fn heartbeat_loop<C, L, D, E>(
    engine: &Engine<C, L, D, E>,
    secs: u64,
    mut stop: watch::Receiver<bool>,
) -> Result<()>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    loop {
        match engine.heartbeat().await {
            Ok(tx) => tracing::info!(tx = %tx.tx_id, "heartbeat sent"),
            Err(error) => tracing::error!(%error, "heartbeat failed"),
        }
        if pause(secs, &mut stop).await {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_models_refuse_mainnet() {
        assert!(refuse_on_mainnet("mainnet").is_err());
        assert!(refuse_on_mainnet("testnet").is_ok());
    }
}
