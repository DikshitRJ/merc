//! Budget tests for the tick graph (spec: model-steps / Budget).
//!
//! `budget_survival_skips_llm`: in Survival a tick makes no model call and the heartbeat still
//! runs. `payments_are_stored_and_posted_after_a_tick`: every paid call becomes a `payments`
//! row and a message on the HCS ledger topic. `wind_down_when_nav_is_below_the_floor`: NAV under
//! the vault's floor stops model calls. All need Postgres (`DATABASE_URL`).
//!
//! Imports: `merc-graph`, `merc-models` (fakes, budget), `merc-store`, `merc-chain` (fake).

#![allow(
    clippy::assert_is_empty,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::unreadable_literal,
    clippy::too_many_lines
)]

use std::sync::Arc;

use chrono::Utc;
use merc_chain::fake::{ChainCall, FakeChain};
use merc_chain::{TokenInfo, VaultLimits};
use merc_domain::{
    Amount, Bps, EvmAddress, Label, Payment, PoolState, Price, RfqStatus, TickOutcome, Token,
    TokenKeys,
};
use merc_graph::{Engine, Env, GraphConfig, RfqRequest, Target, Topics};
use merc_models::fake::{FakeDecisionModel, FakeEmbedder, FakeLlm};
use merc_models::{
    BudgetConfig, BudgetMode, BudgetTracker, DecisionModel, JudgeAnswer, ModelError, PaymentLog,
    TriageAnswer,
};
use merc_store::Store;
use merc_tools::Scopes;
use serde_json::Value;
use sqlx::{ConnectOptions, PgPool};
use uuid::Uuid;

const TOKEN: &str = "0x00000000000000000000000000000000000cba44";
const POOL: &str = "0x00000000000000000000000000000000004a3b2c";
const VAULT: &str = "0x00000000000000000000000000000000004a3b2d";
const SCOPES: &str = include_str!("../../../../prompts/tools/scopes.json");

type TestEngine =
    Engine<&'static FakeChain, &'static FakeLlm, &'static FakeDecisionModel, FakeEmbedder>;

fn addr(text: &str) -> EvmAddress {
    EvmAddress::parse(text).unwrap()
}

/// A chain where HBARX redeems at 1.30 and the pool trades at 1.2350.
fn chain() -> &'static FakeChain {
    chain_with_floor(0)
}

/// The same chain with a vault wind-down floor of `floor` tinybars.
fn chain_with_floor(floor: u128) -> &'static FakeChain {
    let token = addr(TOKEN);
    let limits = VaultLimits {
        inventory_nav_bps: Bps::new(3000).unwrap(),
        daily_loss_bps: Bps::new(200).unwrap(),
        max_pool_discount_bps: Bps::new(1500).unwrap(),
        performance_fee_bps: Bps::new(1000).unwrap(),
        min_margin: Price::new(1_000_000),
        guardian_above: Amount::new(5_000_000_000_000),
        deposit_cap: Amount::new(u128::MAX / 4),
        wind_down_floor: Amount::new(floor),
        heartbeat_timeout: 300,
        dead_man_delay: 900,
        watchdog_interval: 60,
    };
    Box::leak(Box::new(
        FakeChain::new()
            .with_rate(&token, Price::new(130_000_000))
            .with_limits(limits)
            .with_nav(Amount::new(12_120_000_000_000))
            .with_pool(
                PoolState {
                    address: POOL.to_owned(),
                    price: Price::new(123_500_000),
                    fee_bps: Bps::new(30).unwrap(),
                    reserve_token: Amount::new(100_000_000_000_000),
                    reserve_underlying: Amount::new(123_500_000_000_000),
                },
                vec![],
            )
            .with_token(TokenInfo {
                token_id: "0.0.834116".to_owned(),
                symbol: "HBARX".to_owned(),
                decimals: 8,
                total_supply: Amount::new(1),
                keys: TokenKeys::default(),
            }),
    ))
}

fn config() -> GraphConfig {
    let topics = Topics {
        decisions: "0.0.1001".to_owned(),
        judgments: "0.0.1002".to_owned(),
        ledger: "0.0.1003".to_owned(),
        playbook: "0.0.1004".to_owned(),
        ops: "0.0.1005".to_owned(),
    };
    let target = Target {
        token: Token::Hbarx,
        evm: addr(TOKEN),
        token_id: "0.0.834116".to_owned(),
        pool: POOL.to_owned(),
        contracts: vec![],
    };
    GraphConfig::new(vec![target], topics, addr(VAULT), 296)
}

struct Rig {
    engine: TestEngine,
    chain: &'static FakeChain,
    llm: &'static FakeLlm,
    decision: &'static FakeDecisionModel,
    store: Store,
}

async fn rig(
    pool: PgPool,
    decision: FakeDecisionModel,
    budget: Arc<BudgetTracker>,
    payments: Arc<PaymentLog>,
) -> Rig {
    rig_on(pool, decision, budget, payments, chain()).await
}

async fn rig_on(
    pool: PgPool,
    decision: FakeDecisionModel,
    budget: Arc<BudgetTracker>,
    payments: Arc<PaymentLog>,
    chain: &'static FakeChain,
) -> Rig {
    let store = Store::from_pool(pool.clone());
    let llm: &'static FakeLlm = Box::leak(Box::new(FakeLlm::new("summary")));
    let decision: &'static FakeDecisionModel = Box::leak(Box::new(decision));
    let env = Env::new(
        store.clone(),
        chain,
        llm,
        decision,
        FakeEmbedder::new(1024),
        Scopes::parse(SCOPES).unwrap(),
        config(),
    )
    .with_budget(budget, payments);
    let url = pool.connect_options().to_url_lossy().to_string();
    let engine = Engine::new(env, &url).await.unwrap();
    Rig {
        engine,
        chain,
        llm,
        decision,
        store,
    }
}

/// The defaults of `deploy/.env.example`; a 10 USD profit gives a 2.50 USD day.
fn tracker() -> Arc<BudgetTracker> {
    let tracker = BudgetTracker::new(BudgetConfig {
        max_micros_day: 5_000_000,
        floor_micros_day: 500_000,
        alpha_bps: 2_000,
        frugal_below_micros: 2_000_000,
        survival_below_micros: 250_000,
    });
    tracker.set_net_profit_7d(10_000_000);
    Arc::new(tracker)
}

/// Scenario: Survival. WHEN the budget left is below `MODE_SURVIVAL_BELOW_USD` THEN a tick
/// makes no model call and the heartbeat still runs.
#[sqlx::test(migrations = "../../migrations")]
async fn budget_survival_skips_llm(pool: PgPool) {
    let budget = tracker();
    // 2.50 USD a day, 2.30 USD spent: 0.20 USD left, below the 0.25 USD line.
    budget.record_spend(2_300_000);
    assert_eq!(budget.state().mode, BudgetMode::Survival);
    // A decision model that would say "go" at once, if it were asked.
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000);
    let r = rig(pool, decision, budget, Arc::new(PaymentLog::default())).await;

    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::NoTrade);
    assert_eq!(r.decision.triage_calls(), 0);
    assert_eq!(r.decision.judge_calls(), 0);
    assert_eq!(r.llm.total_calls(), 0);
    assert!(r.chain.calls().is_empty(), "{:?}", r.chain.calls());
    assert!(
        r.store
            .actions_for_tick(report.tick_id)
            .await
            .unwrap()
            .is_empty()
    );

    // The safety job does not use models, so it still runs.
    r.engine.heartbeat().await.unwrap();
    assert!(
        r.chain
            .calls()
            .iter()
            .any(|c| matches!(c, ChainCall::Heartbeat))
    );
}

/// Scenario: Wind-down. WHEN NAV is below the vault's `windDownFloor` THEN a tick makes no model
/// call and the shared tracker says Wind-down.
#[sqlx::test(migrations = "../../migrations")]
async fn wind_down_when_nav_is_below_the_floor(pool: PgPool) {
    let budget = tracker();
    assert_ne!(budget.state().mode, BudgetMode::WindDown);
    // NAV is 12.12e12 tinybars; the floor is higher.
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000);
    let r = rig_on(
        pool,
        decision,
        Arc::clone(&budget),
        Arc::new(PaymentLog::default()),
        chain_with_floor(20_000_000_000_000),
    )
    .await;

    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(budget.state().mode, BudgetMode::WindDown);
    assert_eq!(report.outcome, TickOutcome::NoTrade);
    assert_eq!(r.decision.triage_calls(), 0);
    assert_eq!(r.llm.total_calls(), 0);
}

/// Every paid call is a `payments` row and a ledger message.
#[sqlx::test(migrations = "../../migrations")]
async fn payments_are_stored_and_posted_after_a_tick(pool: PgPool) {
    let payments = Arc::new(PaymentLog::default());
    payments.push(Payment {
        id: Uuid::now_v7(),
        tick_id: None,
        kind: "llm".to_owned(),
        model: "strong-model".to_owned(),
        usd_micros: 1_500,
        base_tx: None,
        at: Utc::now(),
    });
    let r = rig(
        pool,
        FakeDecisionModel::new(50_000),
        tracker(),
        Arc::clone(&payments),
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Quiet);

    let day_ago = Utc::now() - chrono::Duration::days(1);
    assert_eq!(r.store.spent_since(day_ago).await.unwrap(), 1_500);
    assert_eq!(payments.drain().len(), 0);
    let posted = r.chain.calls().iter().any(|c| match c {
        ChainCall::HcsSubmit { topic, message, .. } => {
            topic == "0.0.1003" && String::from_utf8_lossy(message).contains("merc.payments.v1")
        }
        _ => false,
    });
    assert!(posted, "{:?}", r.chain.calls());
}

/// A decision model that pays for its Triage call, as the real client does, and can fail Judge.
struct SpendingDecision {
    inner: &'static FakeDecisionModel,
    budget: Arc<BudgetTracker>,
    payments: Arc<PaymentLog>,
    micros: u64,
    fail_judge: bool,
}

impl DecisionModel for SpendingDecision {
    async fn triage(&self, snapshot: &Value) -> Result<TriageAnswer, ModelError> {
        self.budget.record_spend(self.micros);
        self.payments.push(Payment {
            id: Uuid::now_v7(),
            tick_id: None,
            kind: "decision".to_owned(),
            model: "jev".to_owned(),
            usd_micros: self.micros,
            base_tx: None,
            at: Utc::now(),
        });
        self.inner.triage(snapshot).await
    }

    async fn judge(&self, snapshot: &Value, evidence: &str) -> Result<JudgeAnswer, ModelError> {
        if self.fail_judge {
            return Err(ModelError::Provider("gateway answered 500".to_owned()));
        }
        self.inner.judge(snapshot, evidence).await
    }
}

type SpendEngine = Engine<&'static FakeChain, &'static FakeLlm, SpendingDecision, FakeEmbedder>;

/// An engine whose decision model pays `micros` in Triage. 0.26 USD of the day are left, so
/// a payment of 0.02 USD or more enters Survival.
async fn spend_rig(
    pool: PgPool,
    micros: u64,
    fail_judge: bool,
) -> (
    SpendEngine,
    &'static FakeLlm,
    &'static FakeDecisionModel,
    Store,
) {
    let budget = tracker();
    budget.record_spend(2_240_000);
    let payments = Arc::new(PaymentLog::default());
    let inner: &'static FakeDecisionModel = Box::leak(Box::new(
        FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000),
    ));
    let decision = SpendingDecision {
        inner,
        budget: Arc::clone(&budget),
        payments: Arc::clone(&payments),
        micros,
        fail_judge,
    };
    let store = Store::from_pool(pool.clone());
    let llm: &'static FakeLlm = Box::leak(Box::new(FakeLlm::new("summary")));
    let env = Env::new(
        store.clone(),
        chain(),
        llm,
        decision,
        FakeEmbedder::new(1024),
        Scopes::parse(SCOPES).unwrap(),
        config(),
    )
    .with_budget(budget, payments);
    let url = pool.connect_options().to_url_lossy().to_string();
    (Engine::new(env, &url).await.unwrap(), llm, inner, store)
}

/// Review of PR 28 (major): a tick that enters Survival after Triage must stop before the next
/// model call, with no trade, instead of failing in Investigate. Its payment is still stored.
#[sqlx::test(migrations = "../../migrations")]
async fn survival_after_triage_ends_the_tick_cleanly(pool: PgPool) {
    let (engine, llm, decision, store) = spend_rig(pool, 20_000, false).await;
    let report = engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::NoTrade);
    assert_eq!(llm.total_calls(), 0, "no LLM call in Survival");
    assert_eq!(decision.judge_calls(), 0);
    let day_ago = Utc::now() - chrono::Duration::days(1);
    assert_eq!(store.spent_since(day_ago).await.unwrap(), 20_000);
}

/// Review of PR 28 (major): payments made before a failed tick are still stored.
#[sqlx::test(migrations = "../../migrations")]
async fn a_failed_tick_still_stores_its_payments(pool: PgPool) {
    // 5,000 micro-USD leaves 0.255 USD: still above the Survival line, so Judge runs and fails.
    let (engine, _llm, _decision, store) = spend_rig(pool, 5_000, true).await;
    assert!(engine.run_tick().await.is_err());
    let day_ago = Utc::now() - chrono::Duration::days(1);
    assert_eq!(store.spent_since(day_ago).await.unwrap(), 5_000);
}

fn rfq_request() -> RfqRequest {
    RfqRequest {
        token: Token::Hbarx,
        amount: Amount::new(2_500_000_000_000),
        seller: addr("0x00000000000000000000000000000000000a11ce"),
        ask_price: None,
        message: None,
    }
}

/// Review of PR 28 and 29: in Survival an RFQ is declined without a model call, not failed, and
/// the desk reports the budget mode in `get_status`.
#[sqlx::test(migrations = "../../migrations")]
async fn survival_declines_an_rfq_and_status_shows_the_mode(pool: PgPool) {
    let budget = tracker();
    budget.record_spend(2_300_000);
    let payments = Arc::new(PaymentLog::default());
    payments.push(Payment {
        id: Uuid::now_v7(),
        tick_id: None,
        kind: "llm".to_owned(),
        model: "strong-model".to_owned(),
        usd_micros: 1_500,
        base_tx: None,
        at: Utc::now(),
    });
    let r = rig(
        pool,
        FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000),
        budget,
        Arc::clone(&payments),
    )
    .await;
    let reply = r.engine.start_rfq(rfq_request()).await.unwrap();
    assert_eq!(reply.status, RfqStatus::Declined, "{reply:?}");
    assert!(reply.quote.is_none());
    assert_eq!(r.llm.total_calls(), 0);
    assert_eq!(r.decision.judge_calls(), 0);
    // The RFQ session flushed the payments it found.
    assert_eq!(payments.drain().len(), 0);
    let day_ago = Utc::now() - chrono::Duration::days(1);
    assert_eq!(r.store.spent_since(day_ago).await.unwrap(), 1_500);
    assert_eq!(r.engine.desk_status().await.unwrap().mode, "survival");
}
