//! Integration tests for the tick graph with fake chain and fake models.
//!
//! Each test runs a whole tick through graph-flow with Postgres session storage
//! (`DATABASE_URL`, docs/TESTING.md §2). Scenarios are from the change `m3-tick-graph` (`OpenSpec`).

#![allow(
    clippy::assert_is_empty,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unreadable_literal,
    clippy::too_many_lines
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Json;
use axum::routing::post;
use chrono::Utc;
use merc_chain::fake::{ChainCall, FakeChain};
use merc_chain::{TokenInfo, VaultLimits};
use merc_domain::{
    ActionCall, ActionStatus, Amount, Bps, EvmAddress, HcsTopic, Label, Plan, PoolState, Price,
    Side, TickOutcome, Token, TokenKeys,
};
use merc_graph::{Engine, Env, GraphConfig, Target, Topics};
use merc_models::LlmStep;
use merc_models::fake::{FakeDecisionModel, FakeEmbedder, FakeLlm, PlanScript};
use merc_store::Store;
use merc_tools::{LeanClient, Scopes};
use serde_json::{Value, json};
use sha2::Digest;
use sqlx::{ConnectOptions, PgPool};

const TOKEN: &str = "0x00000000000000000000000000000000000cba44";
const POOL: &str = "0x00000000000000000000000000000000004a3b2c";
const VAULT: &str = "0x00000000000000000000000000000000004a3b2d";
/// The default buy band. The pool trades at 1.2350, so the band ends at the price.
const BUY_LOWER: u64 = 120_000_000;
const BUY_UPPER: u64 = 123_500_000;
const SCOPES: &str = include_str!("../../../../prompts/tools/scopes.json");

/// The fakes are leaked, so the engine owns \`&'static\` handles the test can still read.
type TestEngine =
    Engine<&'static FakeChain, &'static FakeLlm, &'static FakeDecisionModel, FakeEmbedder>;

fn addr(text: &str) -> EvmAddress {
    EvmAddress::parse(text).unwrap()
}

fn limits(guardian_above: u128) -> VaultLimits {
    VaultLimits {
        inventory_nav_bps: Bps::new(3000).unwrap(),
        daily_loss_bps: Bps::new(200).unwrap(),
        max_pool_discount_bps: Bps::new(1500).unwrap(),
        performance_fee_bps: Bps::new(1000).unwrap(),
        min_margin: Price::new(1_000_000),
        guardian_above: Amount::new(guardian_above),
        deposit_cap: Amount::new(u128::MAX / 4),
        wind_down_floor: Amount::new(0),
        heartbeat_timeout: 300,
        dead_man_delay: 900,
        watchdog_interval: 60,
    }
}

/// A chain where HBARX redeems at 1.30 and the pool trades at 1.2350 after a big seller.
fn chain(guardian_above: u128) -> &'static FakeChain {
    let token = addr(TOKEN);
    Box::leak(Box::new(
        FakeChain::new()
            .with_rate(&token, Price::new(130_000_000))
            .with_limits(limits(guardian_above))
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

/// A plan with numbers that cite real receipts. `bad_receipt` makes one number cite `t99`.
fn plan_script(bad_receipt: bool) -> PlanScript {
    plan_variant(bad_receipt, "1000000000000", "HBARX")
}

/// Like [`plan_script`], with the amount the exit loss is computed for and the plan token.
fn plan_variant(bad_receipt: bool, exit_amount: &'static str, token: &'static str) -> PlanScript {
    plan_full(
        bad_receipt,
        exit_amount,
        token,
        (BUY_LOWER, BUY_UPPER),
        None,
    )
}

/// A hook the plan script runs while the model "answers", after Plan read the pool price.
type Hook = Arc<dyn Fn() + Send + Sync>;

/// The full script: the buy band edges (1e8) and an optional hook for market moves.
fn plan_full(
    bad_receipt: bool,
    exit_amount: &'static str,
    token: &'static str,
    (lower, upper): (u64, u64),
    hook: Option<Hook>,
) -> PlanScript {
    PlanScript {
        calls: vec![
            (
                "fill_profit".to_owned(),
                json!({"side": "buy", "lower": lower.to_string(), "upper": upper.to_string(),
                       "value": "130000000", "filled": "1000000000000", "fees": "0"}),
            ),
            (
                "exit_loss_bound".to_owned(),
                json!({"pool": POOL, "amount": exit_amount, "fees": "0"}),
            ),
        ],
        build: Arc::new(move |r| {
            if let Some(hook) = &hook {
                hook();
            }
            let num = |v: &Value| -> u128 { v.as_str().unwrap().parse().unwrap() };
            let fp = &r[0];
            let exit = &r[1];
            let amount_receipt = if bad_receipt {
                "t99"
            } else {
                fp.receipt_id.as_str()
            };
            serde_json::from_value::<Plan>(json!({
                "token": token,
                "pool": POOL,
                "bands": [{
                    "side": "buy",
                    "lower": {"value": lower, "receipt": fp.receipt_id},
                    "upper": {"value": upper, "receipt": fp.receipt_id},
                    "amount": {"value": 1000000000000_u64, "receipt": amount_receipt}
                }],
                "expected_profit": {"value": num(&fp.output["profit"]), "receipt": fp.receipt_id},
                "loss_bound": {"value": num(&exit.output["loss"]), "receipt": exit.receipt_id},
                "exit_route": "redeem",
                "notes": "scripted",
                "proof": null
            }))
            .unwrap()
        }),
    }
}

/// A fake lean-checker. It passes unless `pass` is false, and counts the checks.
async fn checker(pass: bool) -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = axum::Router::new().route(
        "/check",
        post(move |Json(_req): Json<Value>| {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                let proof = format!("0x{}", "ab".repeat(32));
                Json(if pass {
                    json!({"status": "pass", "theorems": ["t1"], "proof_hash": proof,
                           "lean_version": "v4.36.0", "elapsed_ms": 1})
                } else {
                    json!({"status": "fail", "theorems": ["hgap"],
                           "failed": {"theorem": "hgap", "detail": "b + m > rmin"},
                           "lean_version": "v4.36.0", "elapsed_ms": 1})
                })
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, hits)
}

struct Rig {
    engine: TestEngine,
    chain: &'static FakeChain,
    llm: &'static FakeLlm,
    decision: &'static FakeDecisionModel,
    store: Store,
    pool: PgPool,
}

async fn rig(
    pool: PgPool,
    chain: &'static FakeChain,
    decision: FakeDecisionModel,
    plan: PlanScript,
    lean: &str,
) -> Rig {
    let store = Store::from_pool(pool.clone());
    let llm: &'static FakeLlm = Box::leak(Box::new(
        FakeLlm::new("A forced seller sold 50,000 HBARX; backing is intact.")
            .with_investigate_call("get_rates", json!({}))
            .with_plan(plan),
    ));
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
    .with_lean(LeanClient::new(lean, Duration::from_secs(5)).unwrap());
    let url = pool.connect_options().to_url_lossy().to_string();
    let engine = Engine::new(env, &url).await.unwrap();
    Rig {
        engine,
        chain,
        llm,
        decision,
        store,
        pool,
    }
}

fn big_seller_decision() -> FakeDecisionModel {
    FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000)
}

fn has_call(chain: &FakeChain, pred: impl Fn(&ChainCall) -> bool) -> bool {
    chain.calls().iter().any(pred)
}

fn position(chain: &FakeChain, pred: impl Fn(&ChainCall) -> bool) -> Option<usize> {
    chain.calls().iter().position(pred)
}

fn on_topic(call: &ChainCall, topic: &str) -> bool {
    matches!(call, ChainCall::HcsSubmit { topic: t, .. } if t == topic)
}

/// Scenario: Quiet market. WHEN the decision model returns p 0.05 THEN the session goes to
/// Learn and records no action.
#[sqlx::test(migrations = "../../migrations")]
async fn quiet_tick_skips_models(pool: PgPool) {
    let (url, hits) = checker(true).await;
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        FakeDecisionModel::new(50_000),
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Quiet);
    assert_eq!(r.decision.triage_calls(), 1);
    assert_eq!(r.decision.judge_calls(), 0);
    assert_eq!(r.llm.total_calls(), 0);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert!(r.chain.calls().is_empty(), "{:?}", r.chain.calls());
    assert!(
        r.store
            .actions_for_tick(report.tick_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        r.store.tick(report.tick_id).await.unwrap().outcome,
        TickOutcome::Quiet
    );
}

/// Scenario: Big seller tick. The HCS post happens before setBands and both are recorded.
#[sqlx::test(migrations = "../../migrations")]
async fn big_seller_tick_places_bands(pool: PgPool) {
    let (url, hits) = checker(true).await;
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        big_seller_decision(),
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Executed);

    let commit = position(r.chain, |c| on_topic(c, "0.0.1001")).expect("card on HCS");
    let bands = position(r.chain, |c| matches!(c, ChainCall::SetBands { .. })).expect("setBands");
    assert!(
        commit < bands,
        "commit {commit} must come before setBands {bands}"
    );
    let ChainCall::SetBands {
        buy,
        sell,
        proof_hash,
        ..
    } = r.chain.calls()[bands].clone()
    else {
        unreachable!()
    };
    assert_eq!(buy.lower, Price::new(BUY_LOWER.into()));
    assert_eq!(buy.upper, Price::new(BUY_UPPER.into()));
    assert_eq!(sell, merc_chain::BandArgs::EMPTY);
    // Two checks (buy band and exit) give SHA-256 over their two hashes.
    let one = [0xab_u8; 32];
    let expected = sha2::Sha256::digest([one, one].concat());
    assert_eq!(proof_hash.bytes().as_slice(), expected.as_slice());
    assert_eq!(hits.load(Ordering::SeqCst), 2, "buy band and exit checks");

    // Both are recorded: the message in hcs_messages, the action in actions.
    let messages = r.store.hcs_messages(HcsTopic::Decisions, 10).await.unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].body.schema, "merc.card.v1");
    let actions = r.store.actions_for_tick(report.tick_id).await.unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].call, ActionCall::SetBands);
    assert_eq!(actions[0].status, ActionStatus::Confirmed);
    let plan = r.store.plan(actions[0].plan_id.unwrap()).await.unwrap();
    let card = r.store.card(plan.card_id).await.unwrap();
    assert_eq!(card.hcs_seq, Some(messages[0].seq));
    assert_eq!(
        r.store
            .receipts_for_tick(report.tick_id)
            .await
            .unwrap()
            .len(),
        // get_rates, calibrate, min_confidence, fill_profit, exit_loss_bound, cap_band,
        // avg_fill and two lean_check calls.
        9
    );
}

/// Scenario: Unreceipted number. WHEN a plan has a number whose receipt id does not exist
/// THEN Guard rejects the plan and nothing executes.
#[sqlx::test(migrations = "../../migrations")]
async fn guard_rejects_unreceipted_number(pool: PgPool) {
    let (url, _) = checker(true).await;
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        big_seller_decision(),
        plan_script(true),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Rejected);
    assert!(
        !has_call(r.chain, |c| on_topic(c, "0.0.1001")),
        "no card posted"
    );
    assert!(!has_call(r.chain, |c| matches!(
        c,
        ChainCall::SetBands { .. } | ChainCall::ScheduleSetBands { .. }
    )));
    assert!(
        r.store
            .actions_for_tick(report.tick_id)
            .await
            .unwrap()
            .is_empty()
    );
}

/// A loss bound for a smaller position than the buy band, or a plan for another token, never
/// reaches lean-checker, HCS or the vault.
#[sqlx::test(migrations = "../../migrations")]
async fn mismatched_plans_are_not_proved(pool: PgPool) {
    for (exit_amount, token) in [("1", "HBARX"), ("1000000000000", "xSAUCE")] {
        let (url, hits) = checker(true).await;
        let r = rig(
            pool.clone(),
            chain(5_000_000_000_000),
            big_seller_decision(),
            plan_variant(false, exit_amount, token),
            &url,
        )
        .await;
        let report = r.engine.run_tick().await.unwrap();
        assert_eq!(
            report.outcome,
            TickOutcome::NoTrade,
            "{exit_amount} {token}"
        );
        assert_eq!(
            hits.load(Ordering::SeqCst),
            0,
            "lean-checker was not called"
        );
        assert!(!has_call(r.chain, |c| on_topic(c, "0.0.1001")), "no card");
        assert!(!has_call(r.chain, |c| matches!(
            c,
            ChainCall::SetBands { .. }
        )));
    }
}

/// A move above guardianAbove becomes a scheduled transaction, after the commit.
#[sqlx::test(migrations = "../../migrations")]
async fn guard_routes_big_size_to_guardian(pool: PgPool) {
    let (url, _) = checker(true).await;
    let r = rig(
        pool,
        chain(100_000_000_000),
        big_seller_decision(),
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::AwaitingGuardian);
    let commit = position(r.chain, |c| on_topic(c, "0.0.1001")).expect("card on HCS");
    let scheduled =
        position(r.chain, |c| matches!(c, ChainCall::ScheduleSetBands { .. })).expect("schedule");
    assert!(commit < scheduled);
    assert!(!has_call(r.chain, |c| matches!(
        c,
        ChainCall::SetBands { .. }
    )));
    let actions = r.store.actions_for_tick(report.tick_id).await.unwrap();
    assert_eq!(actions[0].call, ActionCall::ScheduleGuardian);
}

/// Three failed proofs stop the tick. Nothing executes and the failure is on the ops topic.
#[sqlx::test(migrations = "../../migrations")]
async fn lean_fail_retries_then_stops(pool: PgPool) {
    let (url, hits) = checker(false).await;
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        big_seller_decision(),
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::NoTrade);
    assert_eq!(r.llm.plan_attempts(), 3);
    assert_eq!(hits.load(Ordering::SeqCst), 3);
    let contexts = r.llm.plan_contexts();
    assert!(contexts[0]["lean_error"].is_null());
    assert!(contexts[1]["lean_error"].as_str().unwrap().contains("hgap"));
    assert!(
        has_call(r.chain, |c| on_topic(c, "0.0.1005")),
        "failure on the ops topic"
    );
    assert!(!has_call(r.chain, |c| on_topic(c, "0.0.1001")));
    assert!(!has_call(r.chain, |c| matches!(
        c,
        ChainCall::SetBands { .. }
    )));
}

/// p 0.55 is near 50/50: one second look, then the Gate pulls the buy side (p* is 0.559).
#[sqlx::test(migrations = "../../migrations")]
async fn second_look_runs_once_and_low_confidence_pulls_buy_side(pool: PgPool) {
    let (url, _) = checker(true).await;
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::HolderLeaving, 550_000);
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        decision,
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Pulled);
    assert_eq!(
        r.llm.investigations(),
        2,
        "investigate plus one second look"
    );
    assert_eq!(r.decision.judge_calls(), 2);
    assert_eq!(r.llm.plan_attempts(), 0);
    assert!(has_call(r.chain, |c| matches!(
        c,
        ChainCall::PullBuySide { .. }
    )));
    assert!(!has_call(r.chain, |c| matches!(
        c,
        ChainCall::SetBands { .. }
    )));
}

/// The exploit label pulls the buy side now, with no Plan.
#[sqlx::test(migrations = "../../migrations")]
async fn exploit_label_pulls_now(pool: PgPool) {
    let (url, _) = checker(true).await;
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::ExploitPattern, 990_000);
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        decision,
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Pulled);
    assert_eq!(r.decision.judge_calls(), 1);
    assert_eq!(r.llm.plan_attempts(), 0);
    let actions = r.store.actions_for_tick(report.tick_id).await.unwrap();
    assert_eq!(actions[0].call, ActionCall::PullBuySide);
}

/// Issue 75: a buy band that crosses the pool price is cut at the price. The pool trades at
/// 1.2350, so the model's band 1.200 to 1.285 goes on chain as 1.200 to 1.2350, and the plan
/// says so.
#[sqlx::test(migrations = "../../migrations")]
async fn plan_caps_a_buy_band_at_the_pool_price(pool: PgPool) {
    let (url, hits) = checker(true).await;
    let script = plan_full(
        false,
        "1000000000000",
        "HBARX",
        (120_000_000, 128_500_000),
        None,
    );
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        big_seller_decision(),
        script,
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Executed);
    let ChainCall::SetBands { buy, .. } = r
        .chain
        .calls()
        .into_iter()
        .find(|c| matches!(c, ChainCall::SetBands { .. }))
        .expect("setBands")
    else {
        unreachable!()
    };
    assert_eq!(buy.lower, Price::new(120_000_000));
    assert_eq!(buy.upper, Price::new(123_500_000));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        2,
        "the capped band is the one that is proved"
    );
    let actions = r.store.actions_for_tick(report.tick_id).await.unwrap();
    let plan = r.store.plan(actions[0].plan_id.unwrap()).await.unwrap();
    assert!(
        plan.plan.notes.contains("Capped at the pool price"),
        "{}",
        plan.plan.notes
    );
}

/// Issue 75: a band with no room on its side of the price is dropped, and the tick ends
/// without a trade. A pool that moves onto a proved band before Execute stops the tick, and
/// nothing is sent.
#[sqlx::test(migrations = "../../migrations")]
async fn bands_that_cross_the_pool_price_do_not_trade(pool: PgPool) {
    // The whole buy band 1.270 to 1.285 is above the pool price 1.2350: nothing is left.
    let (url, hits) = checker(true).await;
    let script = plan_full(
        false,
        "1000000000000",
        "HBARX",
        (127_000_000, 128_500_000),
        None,
    );
    let r = rig(
        pool.clone(),
        chain(5_000_000_000_000),
        big_seller_decision(),
        script,
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::NoTrade);
    assert!(!has_call(r.chain, |c| matches!(
        c,
        ChainCall::SetBands { .. }
    )));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        0,
        "an empty plan is not proved"
    );

    // The model plans at 1.2350. Then the pool falls to 1.2200, below the band top.
    let moving = chain(5_000_000_000_000);
    let falls: Hook = Arc::new(move || {
        moving.set_pool(
            PoolState {
                address: POOL.to_owned(),
                price: Price::new(122_000_000),
                fee_bps: Bps::new(30).unwrap(),
                reserve_token: Amount::new(100_000_000_000_000),
                reserve_underlying: Amount::new(122_000_000_000_000),
            },
            vec![],
        );
    });
    let script = plan_full(
        false,
        "1000000000000",
        "HBARX",
        (BUY_LOWER, BUY_UPPER),
        Some(falls),
    );
    let r = rig(pool, moving, big_seller_decision(), script, &url).await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Rejected);
    assert!(!has_call(r.chain, |c| matches!(
        c,
        ChainCall::SetBands { .. }
    )));
    assert!(
        !has_call(r.chain, |c| on_topic(c, "0.0.1001")),
        "nothing is posted before the check"
    );
}

/// A resumed session finds the confirmed action and the stored card, and sends nothing twice.
#[sqlx::test(migrations = "../../migrations")]
async fn resumed_execute_does_not_send_twice(pool: PgPool) {
    let (url, _) = checker(true).await;
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        big_seller_decision(),
        plan_script(false),
        &url,
    )
    .await;
    let report = r.engine.run_tick().await.unwrap();
    assert_eq!(report.outcome, TickOutcome::Executed);
    let before = r.chain.calls().len();

    sqlx::query("update sessions set current_task_id = 'execute' where id = $1")
        .bind(report.tick_id.to_string())
        .execute(&r.pool)
        .await
        .unwrap();
    let again = r.engine.resume_tick(report.tick_id).await.unwrap();
    assert_eq!(again.outcome, TickOutcome::Executed);
    assert_eq!(
        r.chain.calls().len(),
        before,
        "no second HCS post and no second setBands"
    );
}

/// Only `execute.rs` builds `LockedTools`, so no other step can reach a locked tool.
#[test]
fn locked_tools_are_built_only_in_execute() {
    let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut users = vec![];
    for entry in std::fs::read_dir(src).unwrap().flatten() {
        let text = std::fs::read_to_string(entry.path()).unwrap();
        if text.contains("LockedTools::new(") {
            users.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    assert_eq!(users, ["execute.rs"]);
    let _ = Utc::now();
    let _ = Side::Buy;
}

/// Review of PR 28: Jev and the LLM steps must get `r_min` and the judgment in their context,
/// or the prompts render "(not provided)".
#[sqlx::test(migrations = "../../migrations")]
async fn models_receive_r_min_and_the_judgment(pool: PgPool) {
    let (url, _) = checker(true).await;
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        big_seller_decision(),
        plan_script(false),
        &url,
    )
    .await;
    r.engine.run_tick().await.unwrap();
    // Judge: the redemption value is at the top of the state, as decimal text.
    let snapshots = r.decision.judge_snapshots();
    assert_eq!(snapshots[0]["r_min"], "1.300", "{:?}", snapshots[0]);
    assert!(snapshots[0]["snapshot"].is_array());
    // Investigate: r_min is there, and no judgment exists yet.
    let looks = r.llm.look_contexts();
    assert_eq!(looks[0].0, LlmStep::Investigate);
    assert_eq!(looks[0].1["r_min"], "1.300");
    // Plan: r_min and the judgment are at the top of the context.
    let plans = r.llm.plan_contexts();
    assert_eq!(plans[0]["r_min"], "1.300");
    assert!(plans[0]["judgment"]["p_raw"].is_number() || plans[0]["judgment"]["p_raw"].is_string());
}

/// The second look gets the judgment it is asked to re-check.
#[sqlx::test(migrations = "../../migrations")]
async fn second_look_receives_the_judgment(pool: PgPool) {
    let (url, _) = checker(true).await;
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::HolderLeaving, 550_000);
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        decision,
        plan_script(false),
        &url,
    )
    .await;
    r.engine.run_tick().await.unwrap();
    let looks = r.llm.look_contexts();
    assert_eq!(looks.len(), 2);
    assert_eq!(looks[1].0, LlmStep::SecondLook);
    assert_eq!(looks[1].1["r_min"], "1.300");
    assert_eq!(looks[1].1["judgment"]["label"], "holder_leaving");
    assert!(!looks[1].1["judgment"]["p_raw"].is_null());
}

/// Spec: the second look runs when the RAW probability is within the band of 0.5. Calibration
/// pulls p toward 0.5, so `p_raw` 0.68 (outside 0.5 +- 0.15) must not start one.
#[sqlx::test(migrations = "../../migrations")]
async fn second_look_follows_the_raw_p_not_the_calibrated_p(pool: PgPool) {
    let (url, _) = checker(true).await;
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 680_000);
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        decision,
        plan_script(false),
        &url,
    )
    .await;
    r.engine.run_tick().await.unwrap();
    assert_eq!(r.decision.judge_calls(), 1, "no second look for p_raw 0.68");
    assert_eq!(r.llm.investigations(), 1);
}

/// Spec (docs/MODELS.md): a top label below 0.5 confidence earns a second look, even when p
/// is far from 0.5.
#[sqlx::test(migrations = "../../migrations")]
async fn low_label_confidence_earns_a_second_look(pool: PgPool) {
    let (url, _) = checker(true).await;
    let decision = FakeDecisionModel::new(940_000).with_judge_confidence(
        Label::ForcedLiquidation,
        900_000,
        400_000,
    );
    let r = rig(
        pool,
        chain(5_000_000_000_000),
        decision,
        plan_script(false),
        &url,
    )
    .await;
    r.engine.run_tick().await.unwrap();
    assert_eq!(r.decision.judge_calls(), 2);
    assert_eq!(
        r.llm.investigations(),
        2,
        "investigate plus one second look"
    );
}
