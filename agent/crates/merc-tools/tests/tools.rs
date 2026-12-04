//! Integration tests for the tool box: scopes, snapshot binding, receipts, Guard, and every
//! read and learn tool through `ToolBox::call`.
//!
//! Store-backed tests use `#[sqlx::test]` with the workspace migrations and need
//! `DATABASE_URL`. The lean-checker tests serve a fake `/check` with axum.
#![allow(
    clippy::unused_async_trait_impl,
    clippy::unwrap_used,
    clippy::unreadable_literal,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

use std::collections::BTreeMap;
use std::time::Duration;

use axum::Json;
use axum::routing::post;
use chrono::{DateTime, TimeZone, Utc};
use merc_chain::fake::FakeChain;
use merc_chain::{AccountInfo, AccountTx, ContractInfo, TokenInfo};
use merc_domain::{
    Amount, Bps, Fill, FillSource, Hash32, Judgment, Label, Observation, Plan, PoolState, Price,
    Prob, Receipt, Side, SwapEvent, TickKind, Token, TokenKeys,
};
use merc_models::{Embedder, ModelError};
use merc_store::{EMBEDDING_DIM, NewFeedItem, Store};
use merc_tools::catalog::CATALOG;
use merc_tools::{
    GuardError, LeanClient, Session, ToolBox, ToolError, ToolScope, receipt_hash, verify_plan,
};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const POOL: &str = "0x00000000000000000000000000000000004a3b2c";
const VAULT_CONTRACT: &str = "0x000000000000000000000000000000000000138d";

/// Embeds every text as the same unit vector, so every lesson matches every query.
struct UnitEmbedder;

impl Embedder for UnitEmbedder {
    async fn embed(&self, _text: &str) -> Result<Vec<f32>, ModelError> {
        let mut v = vec![0.0; EMBEDDING_DIM];
        v[0] = 1.0;
        Ok(v)
    }
}

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 8, 14, 0, 0).unwrap()
}

fn observation(tick_id: Uuid, reserve_token: u128) -> Observation {
    Observation {
        id: Uuid::now_v7(),
        tick_id,
        at: t0(),
        token: Token::Hbarx,
        rate: Price::new(130_000_000),
        pool: PoolState {
            address: POOL.into(),
            price: Price::new(130_000_000),
            fee_bps: Bps::new(0).unwrap(),
            reserve_token: Amount::new(reserve_token),
            reserve_underlying: Amount::new(130_000_000_000_000),
        },
        gap_bps: 0,
        swaps: vec![SwapEvent {
            tx_id: "0.0.7@1.2".into(),
            account: "0.0.7".into(),
            side: Side::Sell,
            amount: Amount::new(5_000_000_000_000),
            price: Price::new(127_000_000),
            at: t0(),
        }],
        keys: TokenKeys::default(),
        code_hashes: BTreeMap::from([(
            VAULT_CONTRACT.to_owned(),
            format!("0x{}", "11".repeat(32)),
        )]),
    }
}

/// A scope that lists every catalog tool.
fn all_tools() -> ToolScope {
    ToolScope {
        name: "test".into(),
        tools: CATALOG.iter().map(|t| t.name.to_owned()).collect(),
    }
}

fn scope(tools: &[&str]) -> ToolScope {
    ToolScope {
        name: "plan".into(),
        tools: tools.iter().map(|t| (*t).to_owned()).collect(),
    }
}

/// A fake chain with one token, two linked accounts and the vault contract.
fn chain() -> FakeChain {
    let tx = |id: &str, sender: &str| AccountTx {
        tx_id: id.into(),
        at: t0(),
        name: "CRYPTOTRANSFER".into(),
        result: "SUCCESS".into(),
        senders: vec![sender.into()],
    };
    let account = |id: &str| AccountInfo {
        account: id.into(),
        evm_address: None,
        created_at: Some(t0()),
        balance: Amount::new(1_250_000_000_000),
    };
    FakeChain::new()
        .with_token(TokenInfo {
            token_id: "0.0.834116".into(),
            symbol: "HBARX".into(),
            decimals: 8,
            total_supply: Amount::new(5_123_456_789_012_345),
            keys: TokenKeys::default(),
        })
        .with_account(account("0.0.4651"), vec![tx("0.0.4651-1-1", "0.0.7777")])
        .with_account(account("0.0.7777"), vec![tx("0.0.7777-1-1", "0.0.7777")])
        .with_contract(
            ContractInfo {
                contract_id: "0.0.5005".into(),
                evm_address: VAULT_CONTRACT.into(),
                bytecode_hash: Hash32([0x22; 32]),
                admin_key: None,
            },
            vec![],
        )
}

/// Parses a decimal-string output field into a JSON integer for a plan.
fn plan_num(v: &Value) -> Value {
    json!(v.as_str().unwrap().parse::<u64>().unwrap())
}

/// Runs the calls a plan needs and returns the session, the receipts and the plan JSON.
async fn planned_session() -> (Session, Vec<Receipt>, Value) {
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder);
    let tick = Uuid::now_v7();
    let session = Session::new(tick, vec![observation(tick, 100_000_000_000_000)]);
    let s = all_tools();
    let buy = tools
        .call(
            &session,
            &s,
            "fill_profit",
            json!({"side": "buy", "lower": 127_000_000, "upper": 128_500_000,
            "value": 130_000_000, "filled": 1_000_000_000_000_u64}),
        )
        .await
        .unwrap();
    let sell = tools
        .call(
            &session,
            &s,
            "fill_profit",
            json!({"side": "sell", "lower": 130_500_000, "upper": 132_000_000,
            "value": 130_000_000, "filled": 500_000_000_000_u64}),
        )
        .await
        .unwrap();
    let exit = tools
        .call(
            &session,
            &s,
            "exit_loss_bound",
            json!({"pool": POOL, "amount": 1_000_000_000_000_u64}),
        )
        .await
        .unwrap();
    let pool = tools
        .call(&session, &s, "get_pool", json!({"pool": POOL}))
        .await
        .unwrap();
    assert_eq!(
        (
            buy.id.as_str(),
            sell.id.as_str(),
            exit.id.as_str(),
            pool.id.as_str()
        ),
        ("t1", "t2", "t3", "t4")
    );
    let plan = json!({
        "token": "HBARX",
        "pool": POOL,
        "bands": [
            {"side": "buy", "lower": {"value": 127_000_000, "receipt": "t1"},
             "upper": {"value": 128_500_000, "receipt": "t1"},
             "amount": {"value": 1_000_000_000_000_u64, "receipt": "t1"}},
            {"side": "sell", "lower": {"value": 130_500_000, "receipt": "t2"},
             "upper": {"value": 132_000_000, "receipt": "t2"},
             "amount": {"value": 500_000_000_000_u64, "receipt": "t2"}}
        ],
        "expected_profit": {"value": plan_num(&buy.output["profit"]), "receipt": "t1"},
        "loss_bound": {"value": plan_num(&exit.output["loss"]), "receipt": "t3"},
        "exit_route": "redeem",
        "notes": "",
        "proof": null
    });
    let receipts = session.receipts();
    (session, receipts, plan)
}

#[tokio::test]
async fn receipted_plan_passes_guard() {
    let (session, receipts, plan) = planned_session().await;
    let plan: Plan = serde_json::from_value(plan).unwrap();
    verify_plan(&plan, &receipts, session.snapshot()).unwrap();
}

/// Scenario: Unreceipted number. Guard rejects a number whose receipt id does not exist.
#[tokio::test]
async fn unreceipted_number_is_rejected() {
    let (session, receipts, mut plan) = planned_session().await;
    plan["loss_bound"]["receipt"] = json!("t99");
    let plan: Plan = serde_json::from_value(plan).unwrap();
    assert!(matches!(
        verify_plan(&plan, &receipts, session.snapshot()),
        Err(GuardError::UnknownReceipt { receipt, .. }) if receipt == "t99"
    ));
}

#[tokio::test]
async fn number_not_in_its_receipt_is_rejected() {
    let (session, receipts, mut plan) = planned_session().await;
    plan["bands"][0]["amount"]["value"] = json!(2_000_000_000_000_u64);
    let plan: Plan = serde_json::from_value(plan).unwrap();
    assert!(matches!(
        verify_plan(&plan, &receipts, session.snapshot()),
        Err(GuardError::ValueMismatch { .. })
    ));
}

#[tokio::test]
async fn edited_receipts_are_caught() {
    let (session, receipts, plan) = planned_session().await;
    let plan: Plan = serde_json::from_value(plan).unwrap();

    // Output changed, hash left alone.
    let mut tampered = receipts.clone();
    tampered[0].output["profit"] = json!("99");
    assert!(matches!(
        verify_plan(&plan, &tampered, session.snapshot()),
        Err(GuardError::Tampered(id)) if id == "t1"
    ));

    // Output and hash both changed: the re-run catches it.
    let mut forged = receipts;
    forged[0].output["avg"] = json!("127000000");
    let r = &forged[0];
    forged[0].hash = receipt_hash(&r.tool, &r.input, &r.output, r.snapshot);
    assert!(matches!(
        verify_plan(&plan, &forged, session.snapshot()),
        Err(GuardError::RerunMismatch(id)) if id == "t1"
    ));
}

/// Read and simulate receipts must match the session's stored snapshot (TOOLS.md §2).
#[tokio::test]
async fn receipts_bound_to_another_snapshot_are_rejected() {
    let (session, receipts, plan) = planned_session().await;
    let plan: Plan = serde_json::from_value(plan).unwrap();

    // The same pool observed with other reserves: the simulate inputs no longer match.
    let other = vec![observation(session.tick_id(), 90_000_000_000_000)];
    assert!(matches!(
        verify_plan(&plan, &receipts, &other),
        Err(GuardError::SnapshotMismatch { receipt, .. }) if receipt == "t3"
    ));

    // A simulate receipt rebound to an unknown observation id, hash recomputed.
    let mut rebound = receipts.clone();
    rebound[2].snapshot = Some(Uuid::now_v7());
    let r = &rebound[2];
    rebound[2].hash = receipt_hash(&r.tool, &r.input, &r.output, r.snapshot);
    assert!(matches!(
        verify_plan(&plan, &rebound, session.snapshot()),
        Err(GuardError::SnapshotMismatch { receipt, .. }) if receipt == "t3"
    ));

    // A read receipt whose output does not match the snapshot, hash recomputed.
    let mut faked = receipts;
    faked[3].output["rate"] = json!("140000000");
    let r = &faked[3];
    faked[3].hash = receipt_hash(&r.tool, &r.input, &r.output, r.snapshot);
    assert!(matches!(
        verify_plan(&plan, &faked, session.snapshot()),
        Err(GuardError::SnapshotMismatch { receipt, .. }) if receipt == "t4"
    ));
}

#[tokio::test]
async fn scope_and_snapshot_rules() {
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder);
    let tick = Uuid::now_v7();
    let session = Session::new(tick, vec![observation(tick, 100_000_000_000_000)]);
    let investigate = scope(&["get_pool"]);

    let r = tools
        .call(&session, &investigate, "fill_profit", json!({}))
        .await;
    assert!(matches!(r, Err(ToolError::NotInScope { .. })));
    let r = tools
        .call(&session, &investigate, "set_bands", json!({}))
        .await;
    assert!(matches!(r, Err(ToolError::NotInScope { .. })));

    let pool = tools
        .call(&session, &investigate, "get_pool", json!({"pool": POOL}))
        .await
        .unwrap();
    assert_eq!(pool.snapshot, Some(session.snapshot()[0].id));
    assert!(pool.mentions(130_000_000));

    let s = all_tools();
    let swap = tools
        .call(
            &session,
            &s,
            "simulate_swap",
            json!({"pool": POOL, "side": "sell", "amount_in": 5_000_000_000_000_u64}),
        )
        .await
        .unwrap();
    assert_eq!(swap.input["reserves"]["token"], "100000000000000");
    assert_eq!(swap.output["price_after"], "117913832");

    let forged = tools
        .call(
            &session,
            &s,
            "simulate_swap",
            json!({"pool": POOL, "side": "sell", "amount_in": 1,
            "reserves": {"token": 1, "underlying": 1_000_000}, "fee_bps": 0}),
        )
        .await;
    assert!(matches!(forged, Err(ToolError::BadInput { .. })));
    let unknown = tools
        .call(
            &session,
            &s,
            "simulate_swap",
            json!({"pool": "0xdead", "side": "sell", "amount_in": 1}),
        )
        .await;
    assert!(matches!(unknown, Err(ToolError::MissingContext(_))));
    assert_eq!(session.receipts().len(), 2);
}

/// Money above `u64::MAX` is a decimal string in the receipt, and `mentions` finds it.
#[tokio::test]
async fn large_outputs_are_strings_and_citable() {
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder);
    let session = Session::new(Uuid::now_v7(), vec![]);
    let r = tools
        .call(&session, &all_tools(), "range_amounts",
            json!({"liquidity": "10000000000000000000000", "lower": 127_000_000, "upper": 128_500_000}))
        .await
        .unwrap();
    let underlying: u128 = r.output["underlying"].as_str().unwrap().parse().unwrap();
    assert!(underlying > u128::from(u64::MAX));
    assert!(r.mentions(underlying));
    assert!(r.mentions(10_000_000_000_000_000_000_000));
}

#[tokio::test]
async fn snapshot_and_mirror_reads() {
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder);
    let tick = Uuid::now_v7();
    let session = Session::new(tick, vec![observation(tick, 100_000_000_000_000)]);
    let obs = session.snapshot()[0].id;
    let s = all_tools();

    let rates = tools
        .call(&session, &s, "get_rates", json!({}))
        .await
        .unwrap();
    assert_eq!(rates.output["rates"][0]["rate"], "130000000");
    assert_eq!(rates.snapshot, Some(obs));

    let swaps = tools
        .call(
            &session,
            &s,
            "recent_swaps",
            json!({"pool": POOL, "limit": 5}),
        )
        .await
        .unwrap();
    assert_eq!(swaps.output["swaps"][0]["amount"], "5000000000000");
    assert_eq!(swaps.output["swaps"][0]["side"], "sell");

    let trace = tools
        .call(
            &session,
            &s,
            "trace_wallet",
            json!({"account": "0.0.4651", "hops": 2}),
        )
        .await
        .unwrap();
    let accounts = trace.output["accounts"].as_array().unwrap();
    assert_eq!(accounts.len(), 2);
    assert_eq!(accounts[1]["info"]["account"], "0.0.7777");
    assert_eq!(accounts[1]["depth"], 1);
    assert_eq!(trace.snapshot, Some(obs));
    let r = tools
        .call(
            &session,
            &s,
            "trace_wallet",
            json!({"account": "0.0.4651", "hops": 4}),
        )
        .await;
    assert!(matches!(r, Err(ToolError::BadInput { .. })));

    let token = tools
        .call(
            &session,
            &s,
            "token_info",
            json!({"token_id": "0.0.834116"}),
        )
        .await
        .unwrap();
    assert_eq!(token.output["total_supply"], "5123456789012345");
    assert_eq!(token.output["symbol"], "HBARX");

    let code = tools
        .call(
            &session,
            &s,
            "contract_changes",
            json!({"contract": "0.0.5005"}),
        )
        .await
        .unwrap();
    assert_eq!(code.output["changed"], true);
    assert_eq!(
        code.output["snapshot_hash"],
        format!("0x{}", "11".repeat(32))
    );

    let r = tools
        .call(&session, &s, "token_info", json!({"token_id": "0.0.1"}))
        .await;
    assert!(matches!(r, Err(ToolError::Chain(_))));
}

#[tokio::test]
async fn unavailable_tools_say_so() {
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder);
    let session = Session::new(Uuid::now_v7(), vec![]);
    for name in ["backtest", "ratio_forecast_inputs"] {
        let r = tools.call(&session, &all_tools(), name, json!({})).await;
        assert!(
            matches!(r, Err(ToolError::Unavailable(n)) if n == name),
            "{name}"
        );
    }
}

fn fill(at: DateTime<Utc>) -> Fill {
    Fill {
        id: Uuid::now_v7(),
        source: FillSource::Band,
        action_id: None,
        quote_id: None,
        token: Token::Hbarx,
        side: Side::Buy,
        amount: Amount::new(1_000_000_000_000),
        avg_price: Price::new(130_000_000),
        tx_id: format!("0.0.1@{}", Uuid::now_v7()),
        label: Some(Label::ForcedLiquidation),
        pnl: None,
        at,
        closed_at: None,
    }
}

#[sqlx::test(migrations = "../../migrations")]
async fn calibrate_uses_history_kappa_and_receipts_are_stored(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder).with_store(store.clone());
    let session = Session::new(tick, vec![]);
    let s = all_tools();

    // No resolved history: kappa is the default 0.8, so 0.97 becomes 0.876.
    let r = tools
        .call(&session, &s, "calibrate", json!({"p_ppm": 970_000}))
        .await
        .unwrap();
    assert_eq!(r.input["kappa_ppm"], 800_000);
    assert_eq!(r.output["p_used_ppm"], 876_000);
    let forged = tools
        .call(
            &session,
            &s,
            "calibrate",
            json!({"p_ppm": 970_000, "kappa_ppm": 1_000_000}),
        )
        .await;
    assert!(matches!(forged, Err(ToolError::BadInput { .. })));

    let stored = store.receipts_for_tick(tick).await.unwrap();
    assert_eq!(stored, vec![r]);
}

#[sqlx::test(migrations = "../../migrations")]
async fn learn_tools_through_the_tool_box(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder).with_store(store.clone());
    let session = Session::new(tick, vec![]);
    let s = all_tools();

    // markout: the pool is 1% above the fill price 5 minutes later.
    let closed = fill(t0());
    store.insert_fill(&closed).await.unwrap();
    let mut later = observation(tick, 100_000_000_000_000);
    later.at = t0() + chrono::Duration::seconds(301);
    later.pool.price = Price::new(131_300_000);
    store.insert_observation(&later).await.unwrap();
    let m = tools
        .call(
            &session,
            &s,
            "markout",
            json!({"fill_id": closed.id, "horizon_s": 300}),
        )
        .await
        .unwrap();
    assert_eq!(m.output["markout_bps"], 100);
    assert_eq!(store.markouts(closed.id).await.unwrap().len(), 1);
    let r = tools
        .call(
            &session,
            &s,
            "markout",
            json!({"fill_id": closed.id, "horizon_s": 60}),
        )
        .await;
    assert!(matches!(r, Err(ToolError::BadInput { .. })));

    // pnl after the fill closes.
    store
        .close_fill(
            closed.id,
            merc_domain::Pnl::new(22_522_010_000),
            t0() + chrono::Duration::days(1),
        )
        .await
        .unwrap();
    let p = tools
        .call(&session, &s, "pnl", json!({"token": "HBARX"}))
        .await
        .unwrap();
    assert_eq!(p.output["rows"][0]["realized"], "22522010000");

    // brier over one resolved call.
    let judgment = Judgment {
        id: Uuid::now_v7(),
        tick_id: tick,
        label: Label::ForcedLiquidation,
        label_probs: [(Label::ForcedLiquidation, Prob::new(900_000).unwrap())].into(),
        p_raw: Prob::new(970_000).unwrap(),
        p_used: Prob::new(955_900).unwrap(),
        second_look: false,
    };
    store.insert_judgment(&judgment).await.unwrap();
    store.resolve_judgment(judgment.id, true).await.unwrap();
    let b = tools.call(&session, &s, "brier", json!({})).await.unwrap();
    assert_eq!(b.output["n"], 1);

    // propose_lesson needs closed fills; then playbook_search finds the lesson.
    let open = fill(t0());
    store.insert_fill(&open).await.unwrap();
    let r = tools
        .call(
            &session,
            &s,
            "propose_lesson",
            json!({"text": "big sellers", "evidence_fills": [open.id]}),
        )
        .await;
    assert!(r.is_err());
    let lesson = tools
        .call(
            &session,
            &s,
            "propose_lesson",
            json!({"text": "Forced sellers return within a day.", "evidence_fills": [closed.id]}),
        )
        .await
        .unwrap();
    assert_eq!(lesson.output["posted"], false);
    let hits = tools
        .call(
            &session,
            &s,
            "playbook_search",
            json!({"query": "forced seller", "k": 3}),
        )
        .await
        .unwrap();
    assert_eq!(
        hits.output["lessons"][0]["lesson"]["id"],
        lesson.output["lesson_id"]
    );

    // query_history sees both fills.
    let h = tools
        .call(&session, &s, "query_history", json!({"kind": "fill"}))
        .await
        .unwrap();
    assert_eq!(h.output["rows"].as_array().unwrap().len(), 2);
    let r = tools
        .call(
            &session,
            &s,
            "query_history",
            json!({"kind": "fill", "sql": "drop"}),
        )
        .await;
    assert!(matches!(r, Err(ToolError::BadInput { .. })));
}

#[sqlx::test(migrations = "../../migrations")]
async fn feed_tools_through_the_tool_box(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    store
        .upsert_feed("stader", "rss", true, &json!({}))
        .await
        .unwrap();
    let id = store
        .upsert_feed_item(&NewFeedItem {
            feed_id: "stader".into(),
            url: "https://example.com/post".into(),
            title: "Stader upgrade".into(),
            body: "Full text of the post.".into(),
            summary: "Upgrade next week.".into(),
            tags: vec!["hbarx".into()],
            published_at: t0(),
            embedding: None,
        })
        .await
        .unwrap();
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder).with_store(store);
    let session = Session::new(tick, vec![]);
    let s = all_tools();

    let since = t0() - chrono::Duration::days(1);
    let heads = tools
        .call(
            &session,
            &s,
            "protocol_feed",
            json!({"since": since, "tags": ["hbarx"]}),
        )
        .await
        .unwrap();
    assert_eq!(heads.output["items"].as_array().unwrap().len(), 1);
    let none = tools
        .call(
            &session,
            &s,
            "protocol_feed",
            json!({"since": since, "tags": ["sauce"]}),
        )
        .await
        .unwrap();
    assert_eq!(none.output["items"].as_array().unwrap().len(), 0);

    let page = tools
        .call(&session, &s, "read_feed_item", json!({"id": id}))
        .await
        .unwrap();
    assert!(page.output.to_string().contains("Full text of the post."));
}

/// Starts a fake lean-checker that passes when `params` holds exactly the expected strings.
async fn checker() -> String {
    let app = axum::Router::new().route(
        "/check",
        post(|Json(body): Json<Value>| async move {
            let p = &body["params"];
            let pass = p["rmin"] == "130000000" && p["cost"] == "128000000000000000000";
            Json(json!({
                "status": if pass { "pass" } else { "fail" },
                "theorems": ["merc_never_overpays"],
                "failed": if pass { Value::Null } else { json!({"theorem": "hgap", "detail": p.to_string()}) },
                "proof_hash": if pass { json!(format!("0x{}", "ab".repeat(32))) } else { Value::Null },
                "lean_version": "4.30.0",
                "elapsed_ms": 12
            }))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// Parameters above `u64::MAX` reach lean-checker as decimal strings (PROOFS.md §6).
#[tokio::test]
async fn lean_check_sends_params_as_decimal_strings() {
    let url = checker().await;
    let chain = chain();
    let tools = ToolBox::new(&chain, UnitEmbedder)
        .with_lean(LeanClient::new(&url, Duration::from_secs(5)).unwrap());
    let session = Session::new(Uuid::now_v7(), vec![]);
    let s = all_tools();
    let card = Uuid::now_v7();

    let ok = tools
        .call(
            &session,
            &s,
            "lean_check",
            json!({"kind": "buy_band", "card_id": card,
            "params": {"rmin": 130_000_000, "cost": "128000000000000000000"}}),
        )
        .await
        .unwrap();
    assert_eq!(ok.output["status"], "pass");
    assert_eq!(ok.input["params"]["cost"], "128000000000000000000");
    assert!(ok.mentions(128_000_000_000_000_000_000));

    let bad = tools
        .call(
            &session,
            &s,
            "lean_check",
            json!({"kind": "rfq", "card_id": card, "params": {"rmin": 1}}),
        )
        .await
        .unwrap();
    assert_eq!(bad.output["failed"]["theorem"], "hgap");

    let float = tools
        .call(
            &session,
            &s,
            "lean_check",
            json!({"kind": "rfq", "card_id": card, "params": {"cost": 1.28e20}}),
        )
        .await;
    assert!(matches!(float, Err(ToolError::BadInput { .. })));

    let down = ToolBox::new(&chain, UnitEmbedder)
        .with_lean(LeanClient::new("http://127.0.0.1:9", Duration::from_secs(1)).unwrap());
    let r = down
        .call(
            &session,
            &s,
            "lean_check",
            json!({"kind": "exit", "card_id": card, "params": {}}),
        )
        .await;
    assert!(matches!(r, Err(ToolError::Lean(_))));
}
