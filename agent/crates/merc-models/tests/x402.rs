//! Tests for x402 payments (spec: model-steps / Budget: every paid call is recorded).
//!
//! A local axum server plays the gateway: it answers 402 with a V2 `Payment-Required` header
//! and 200 once the request carries a `Payment-Signature`. The payer signs with a throwaway
//! key, offline. No network, no funds.
//!
//! Imports: `merc-models` (payer, log, budget), `axum`, `x402-types` (base64).
//! Functions: `pays_within_the_cap_and_records`, `refuses_above_the_cap`,
//! `refuses_a_foreign_asset`, `refuses_in_survival`, `ledger_batches_split_and_total`,
//! `a_payment_inherits_the_tick_of_the_enclosing_scope`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use merc_models::{
    BudgetConfig, BudgetMode, BudgetTracker, CallContext, Gateway, PayerConfig, PaymentKind,
    PaymentLog, X402Payer, ledger_batches, paid,
};
use serde_json::json;
use uuid::Uuid;
use x402_types::util::Base64Bytes;

/// USDC on Base.
const USDC: &str = "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913";
/// A throwaway key (the well-known Hardhat account 0). It never holds funds.
const KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";
const PAY_TO: &str = "0x00000000000000000000000000000000000000a1";

/// The 402 answer for `amount` units of `asset`.
fn challenge(amount: &str, asset: &str) -> Response {
    let body = json!({
        "x402Version": 2,
        "accepts": [{
            "scheme": "exact",
            "network": "eip155:8453",
            "amount": amount,
            "payTo": PAY_TO,
            "maxTimeoutSeconds": 60,
            "asset": asset,
            "extra": {"name": "USD Coin", "version": "2"}
        }]
    });
    let encoded = Base64Bytes::encode(serde_json::to_vec(&body).unwrap()).to_string();
    let mut res = StatusCode::PAYMENT_REQUIRED.into_response();
    res.headers_mut()
        .insert("payment-required", HeaderValue::from_str(&encoded).unwrap());
    res
}

/// A gateway: `/priced/{amount}` and `/foreign/{amount}` ask for `amount` units.
async fn serve() -> String {
    async fn priced(Path(amount): Path<String>, headers: HeaderMap) -> Response {
        if headers.contains_key("payment-signature") {
            return "paid".into_response();
        }
        challenge(&amount, USDC)
    }
    async fn foreign(Path(amount): Path<String>, headers: HeaderMap) -> Response {
        if headers.contains_key("payment-signature") {
            return "paid".into_response();
        }
        challenge(&amount, "0x00000000000000000000000000000000000000ff")
    }
    async fn priced_post(Path(amount): Path<String>, headers: HeaderMap) -> Response {
        if headers.contains_key("payment-signature") {
            return axum::Json(json!({"ok": true})).into_response();
        }
        challenge(&amount, USDC)
    }
    let app = Router::new()
        .route("/priced-post/{amount}", axum::routing::post(priced_post))
        .route("/priced/{amount}", get(priced))
        .route("/foreign/{amount}", get(foreign));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

/// Defaults of `deploy/.env.example`; 10 USD profit gives a 2.50 USD day.
fn budget() -> Arc<BudgetTracker> {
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

fn payer(log: &Arc<PaymentLog>, budget: &Arc<BudgetTracker>) -> X402Payer {
    let config = PayerConfig {
        max_micros_per_call: 50_000,
        asset: USDC.to_owned(),
        networks: vec!["eip155:8453".to_owned()],
        timeout_secs: 120,
    };
    X402Payer::new(KEY, config, Arc::clone(log), Arc::clone(budget)).unwrap()
}

fn ctx(model: &str) -> CallContext {
    CallContext {
        kind: PaymentKind::Llm,
        model: model.to_owned(),
        tick_id: None,
    }
}

#[tokio::test]
async fn pays_within_the_cap_and_records() {
    let url = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    let payer = payer(&log, &budget);
    let res = paid(ctx("@cf/openai/gpt-oss-120b"), async {
        payer
            .client()
            .get(format!("{url}/priced/1500"))
            .send()
            .await
    })
    .await
    .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap(), "paid");

    let rows = log.drain();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].usd_micros, 1_500);
    assert_eq!(rows[0].kind, "llm");
    assert_eq!(rows[0].model, "@cf/openai/gpt-oss-120b");
    assert_eq!(budget.state().spent_micros, 1_500);
    assert_eq!(log.drain().len(), 0);
}

/// A client without a tick of its own (Jev, the embedder) books its payment with the tick of the
/// enclosing `paid` scope. A tick set on the call wins.
#[tokio::test]
async fn a_payment_inherits_the_tick_of_the_enclosing_scope() {
    let url = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    let payer = payer(&log, &budget);
    let gateway = Gateway::new(payer.client().clone(), &url, None);
    let outer = Uuid::now_v7();
    let own = Uuid::now_v7();
    let scope = CallContext {
        kind: PaymentKind::Data,
        model: "tick".to_owned(),
        tick_id: Some(outer),
    };
    paid(scope.clone(), async {
        gateway
            .post("priced-post/100", &json!({}), ctx("jev"))
            .await
            .unwrap();
        let mut explicit = ctx("llm");
        explicit.tick_id = Some(own);
        gateway
            .post("priced-post/100", &json!({}), explicit)
            .await
            .unwrap();
    })
    .await;
    // Outside any scope the tick stays empty.
    gateway
        .post("priced-post/100", &json!({}), ctx("jev"))
        .await
        .unwrap();
    let rows = log.drain();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].tick_id, Some(outer));
    assert_eq!(rows[0].model, "jev");
    assert_eq!(rows[1].tick_id, Some(own));
    assert_eq!(rows[2].tick_id, None);
}

#[test]
fn network_names_map_to_usdc_and_chain() {
    let base = PayerConfig::for_network("base", 50_000).unwrap();
    assert_eq!(base.asset, USDC);
    assert_eq!(base.networks, vec!["eip155:8453".to_owned()]);
    let test = PayerConfig::for_network("base-sepolia", 1).unwrap();
    assert_eq!(test.networks, vec!["eip155:84532".to_owned()]);
    assert!(PayerConfig::for_network("mainnet", 1).is_err());
}

#[tokio::test]
async fn refuses_above_the_cap() {
    let url = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    let payer = payer(&log, &budget);
    // 0.90 USD against a cap of 0.05 USD.
    let res = paid(ctx("m"), async {
        payer
            .client()
            .get(format!("{url}/priced/900000"))
            .send()
            .await
    })
    .await;
    assert!(res.is_err());
    assert_eq!(log.drain().len(), 0);
    assert_eq!(budget.state().spent_micros, 0);
}

#[tokio::test]
async fn refuses_a_foreign_asset() {
    let url = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    let payer = payer(&log, &budget);
    let res = paid(ctx("m"), async {
        payer.client().get(format!("{url}/foreign/10")).send().await
    })
    .await;
    assert!(res.is_err());
    assert_eq!(log.drain().len(), 0);
}

#[tokio::test]
async fn refuses_in_survival() {
    let url = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    // Spend until Survival: 2.50 USD a day, 2.30 USD spent leaves 0.20 USD.
    budget.record_spend(2_300_000);
    assert_eq!(budget.state().mode, BudgetMode::Survival);
    let payer = payer(&log, &budget);
    let res = paid(ctx("m"), async {
        payer.client().get(format!("{url}/priced/10")).send().await
    })
    .await;
    assert!(res.is_err());
    assert_eq!(log.drain().len(), 0);
}

#[tokio::test]
async fn ledger_batches_split_and_total() {
    let url = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    let payer = payer(&log, &budget);
    for _ in 0..5 {
        paid(ctx("m"), async {
            payer.client().get(format!("{url}/priced/100")).send().await
        })
        .await
        .unwrap();
    }
    let rows = log.drain();
    assert_eq!(rows.len(), 5);
    let batches = ledger_batches(&rows, 2);
    assert_eq!(batches.len(), 3);
    assert_eq!(batches[0]["count"], 2);
    assert_eq!(batches[2]["count"], 1);
    assert_eq!(batches[0]["total_usd_micros"], 200);
    assert_eq!(batches[0]["schema"], "merc.payments.v1");
}
