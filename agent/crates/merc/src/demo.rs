//! The demo world for `--demo`: a fake chain, fake models and a fake lean-checker.
//!
//! The chain is the `FakeChain` of `merc-chain` set up after a big seller: HBARX redeems at
//! 1.30 and the pool trades at 1.2350. The models are scripted. The lean-checker is a local
//! HTTP server that passes every check. Nothing here touches Hedera or a model provider.
//!
//! Imports: `merc-chain` (`FakeChain`), `merc-models` (fakes), `axum` (fake lean-checker).
//! Exports: [`graph_config`], [`chain`], [`models`], [`lean_checker`].

#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unreadable_literal,
    clippy::unwrap_used
)]

use std::sync::Arc;

use axum::Json;
use axum::routing::post;
use merc_chain::fake::FakeChain;
use merc_chain::{TokenInfo, VaultLimits};
use merc_domain::{Amount, Bps, EvmAddress, Label, Plan, PoolState, Price, Token, TokenKeys};
use merc_graph::{GraphConfig, Target, Topics};
use merc_models::fake::{FakeDecisionModel, FakeEmbedder, FakeLlm, PlanScript};
use serde_json::{Value, json};

const TOKEN: &str = "0x00000000000000000000000000000000000cba44";
const POOL: &str = "0x00000000000000000000000000000000004a3b2c";
const VAULT: &str = "0x00000000000000000000000000000000004a3b2d";

/// The graph settings of the demo.
#[must_use]
pub fn graph_config() -> GraphConfig {
    let topics = Topics {
        decisions: "0.0.1001".to_owned(),
        judgments: "0.0.1002".to_owned(),
        ledger: "0.0.1003".to_owned(),
        playbook: "0.0.1004".to_owned(),
        ops: "0.0.1005".to_owned(),
    };
    let target = Target {
        token: Token::Hbarx,
        evm: EvmAddress::parse(TOKEN).expect("demo token"),
        token_id: "0.0.834116".to_owned(),
        pool: POOL.to_owned(),
        contracts: vec![],
    };
    GraphConfig::new(
        vec![target],
        topics,
        EvmAddress::parse(VAULT).expect("demo vault"),
        296,
    )
}

/// The fake chain after a big seller.
#[must_use]
pub fn chain() -> FakeChain {
    FakeChain::new()
        .with_rate(
            &EvmAddress::parse(TOKEN).expect("demo token"),
            Price::new(130_000_000),
        )
        .with_limits(VaultLimits {
            inventory_nav_bps: Bps::new(3000).expect("bps"),
            daily_loss_bps: Bps::new(200).expect("bps"),
            max_pool_discount_bps: Bps::new(1500).expect("bps"),
            performance_fee_bps: Bps::new(1000).expect("bps"),
            min_margin: Price::new(1_000_000),
            guardian_above: Amount::new(5_000_000_000_000),
            deposit_cap: Amount::new(u128::MAX / 4),
            wind_down_floor: Amount::new(0),
            heartbeat_timeout: 300,
            dead_man_delay: 900,
            watchdog_interval: 60,
        })
        .with_nav(Amount::new(12_120_000_000_000))
        .with_pool(
            PoolState {
                address: POOL.to_owned(),
                price: Price::new(123_500_000),
                fee_bps: Bps::new(30).expect("bps"),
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
        })
}

/// The scripted models: a forced seller, high confidence, a plan with real receipts.
#[must_use]
pub fn models() -> (FakeLlm, FakeDecisionModel, FakeEmbedder) {
    let llm = FakeLlm::new("A forced seller sold 50,000 HBARX; backing is intact.")
        .with_investigate_call("get_rates", json!({}))
        .with_plan(plan_script());
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000);
    (llm, decision, FakeEmbedder::new(1024))
}

/// A plan whose numbers cite the receipts of its own tool calls.
fn plan_script() -> PlanScript {
    script_for(
        POOL,
        120_000_000,
        123_500_000,
        130_000_000,
        1_000_000_000_000,
    )
}

/// The size of the live test band: 10 HBAR in tinybars.
pub const LIVE_TEST_AMOUNT: u128 = 1_000_000_000;

/// Scripted models for `--fake-models` on a live chain: a sure judgment and one small buy band
/// from 2% below `pool_price` up to it, on `pool`. The tool calls run on the live chain, so Prove,
/// Guard and Execute check real receipts.
#[must_use]
pub fn live_models(
    pool: &str,
    pool_price: u128,
    rate: u128,
) -> (FakeLlm, FakeDecisionModel, FakeEmbedder) {
    let (lower, upper) = live_band(pool_price);
    let llm = FakeLlm::new("Test tick: a forced seller; backing is intact.")
        .with_investigate_call("get_rates", json!({}))
        .with_plan(script_for(pool, lower, upper, rate, LIVE_TEST_AMOUNT));
    let decision = FakeDecisionModel::new(940_000).with_judge(Label::ForcedLiquidation, 970_000);
    (llm, decision, FakeEmbedder::new(1024))
}

/// The live test band: from 2% below the pool price up to it, so it never crosses the price.
fn live_band(pool_price: u128) -> (u128, u128) {
    (pool_price.saturating_sub(pool_price / 50), pool_price)
}

/// One buy band from `lower` to `upper` (1e8) spending `amount`, valued at `value`, on `pool`.
fn script_for(pool: &str, lower: u128, upper: u128, value: u128, amount: u128) -> PlanScript {
    let pool_owned = pool.to_owned();
    PlanScript {
        calls: vec![
            (
                "fill_profit".to_owned(),
                json!({"side": "buy", "lower": lower.to_string(), "upper": upper.to_string(),
                       "value": value.to_string(), "filled": amount.to_string(), "fees": "0"}),
            ),
            (
                "exit_loss_bound".to_owned(),
                json!({"pool": pool, "amount": amount.to_string(), "fees": "0"}),
            ),
        ],
        build: Arc::new(move |r| {
            let num = |v: &Value| -> u128 { v.as_str().unwrap().parse().unwrap() };
            let (fp, exit) = (&r[0], &r[1]);
            serde_json::from_value::<Plan>(json!({
                "token": "HBARX",
                "pool": pool_owned,
                "bands": [{
                    "side": "buy",
                    "lower": {"value": lower, "receipt": fp.receipt_id},
                    "upper": {"value": upper, "receipt": fp.receipt_id},
                    "amount": {"value": amount, "receipt": fp.receipt_id}
                }],
                "expected_profit": {"value": num(&fp.output["profit"]), "receipt": fp.receipt_id},
                "loss_bound": {"value": num(&exit.output["loss"]), "receipt": exit.receipt_id},
                "exit_route": "redeem",
                "notes": "demo",
                "proof": null
            }))
            .unwrap()
        }),
    }
}

/// Starts a lean-checker that passes every check. Returns its base URL.
///
/// # Errors
/// Returns an error when no local port can be bound.
pub async fn lean_checker() -> anyhow::Result<String> {
    let app = axum::Router::new().route(
        "/check",
        post(|Json(_req): Json<Value>| async {
            Json(json!({"status": "pass", "theorems": ["demo"],
                        "proof_hash": format!("0x{}", "ab".repeat(32)),
                        "lean_version": "demo", "elapsed_ms": 1}))
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}", listener.local_addr()?);
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            tracing::error!(%error, "demo lean-checker stopped");
        }
    });
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_live_test_plan_buys_just_below_the_live_pool_price() {
        assert_eq!(live_band(117_000_000), (114_660_000, 117_000_000));
        let script = script_for(
            "0xpool",
            114_660_000,
            117_000_000,
            130_000_000,
            LIVE_TEST_AMOUNT,
        );
        assert_eq!(script.calls[0].0, "fill_profit");
        assert_eq!(script.calls[0].1["upper"], "117000000");
        assert_eq!(script.calls[0].1["filled"], "1000000000");
        assert_eq!(script.calls[1].0, "exit_loss_bound");
        assert_eq!(script.calls[1].1["pool"], "0xpool");
    }
}
