//! Integration tests for the real model clients against a mock gateway.
//!
//! Covers the LLM tool loop, budget modes at the client, plan retries, the Jev answers and the
//! embedder. The mock plays the Cloudflare AI Gateway and asks for x402 payment on request.
//!
//! Imports: `merc-models`, the shared mock in `tests/support`.
//! Functions: `investigate_runs_tools_and_pays`, `frugal_uses_the_cheap_model`,
//! `survival_makes_no_model_call`, `a_tool_round_rechecks_the_budget`, `tool_rounds_are_limited`, `plan_parses_and_retries_once`,
//! `jev_triage_and_judge_read_probabilities`, `ppm_reading_is_exact`, `embedder_checks_size`.
#![allow(
    clippy::unwrap_used,
    clippy::unused_async_trait_impl,
    clippy::unreadable_literal
)]

mod support;

use std::sync::Arc;

use merc_models::{
    BudgetMode, CloudflareEmbedder, CloudflareLlm, DecisionModel, Embedder, Gateway, JevClient,
    JevConfig, Llm, LlmConfig, LlmStep, ModelError, PaymentLog, Urgency, ppm_of,
};
use serde_json::{Value, json};
use support::{TestTools, budget, chat_text, chat_tool_call, payer, prompts, serve};

const TICK: &str = "0190a0a0-0000-7000-8000-000000000001";

fn llm_config() -> LlmConfig {
    LlmConfig {
        strong_model: "strong-model".to_owned(),
        cheap_model: "cheap-model".to_owned(),
        max_tool_rounds: 12,
        horizon_hours: 30,
    }
}

fn context() -> Value {
    json!({
        "tick_id": TICK,
        "snapshot": {"rates": {"HBARX": "1.28"}},
        "triage": {"reason": "big sell"},
        "evidence_so_far": null,
    })
}

struct Rig {
    mock: Arc<support::Mock>,
    llm: CloudflareLlm,
    log: Arc<PaymentLog>,
    budget: Arc<merc_models::BudgetTracker>,
    gateway: Gateway,
}

async fn rig(config: LlmConfig) -> Rig {
    let (mock, url) = serve().await;
    let (log, budget) = (Arc::new(PaymentLog::default()), budget());
    let payer = payer(&log, &budget);
    let gateway = Gateway::new(payer.client().clone(), &url, None);
    let llm = CloudflareLlm::new(gateway.clone(), config, prompts(), Arc::clone(&budget));
    Rig {
        mock,
        llm,
        log,
        budget,
        gateway,
    }
}

#[tokio::test]
async fn investigate_runs_tools_and_pays() {
    let rig = rig(llm_config()).await;
    *rig.mock.price.lock().unwrap() = Some("2000".to_owned());
    rig.mock.push(
        "chat/completions",
        chat_tool_call("c1", "get_rates", &json!({"token": "HBARX"})),
    );
    rig.mock.push(
        "chat/completions",
        chat_text("Seller sold 3 chunks. R=1.28 (t1)."),
    );
    let tools = TestTools::new(&["get_rates"], &json!({"rate": "1.28"}));

    let summary = rig
        .llm
        .investigate(LlmStep::Investigate, &context(), &tools)
        .await
        .unwrap();
    assert_eq!(summary, "Seller sold 3 chunks. R=1.28 (t1).");

    let calls = tools.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![("get_rates".to_owned(), json!({"token": "HBARX"}))]
    );

    let bodies = rig.mock.bodies("chat/completions");
    assert_eq!(bodies.len(), 2);
    let first = bodies.first().unwrap();
    assert_eq!(first["model"], "strong-model");
    assert_eq!(first["tools"][0]["function"]["name"], "get_rates");
    let system = first["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("big sell") && system.contains("investigator for Merc"));
    // The second request carries the tool result with its receipt id.
    let last = bodies.last().unwrap()["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(last["role"], "tool");
    assert!(
        last["content"]
            .as_str()
            .unwrap()
            .contains("\"receipt_id\":\"t1\"")
    );

    // Two paid requests are booked as llm payments of the tick.
    let rows = rig.log.drain();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|r| r.kind == "llm" && r.usd_micros == 2_000)
    );
    assert_eq!(rows.first().unwrap().tick_id.unwrap().to_string(), TICK);
    assert_eq!(rig.budget.state().spent_micros, 4_000);
}

#[tokio::test]
async fn frugal_uses_the_cheap_model() {
    let rig = rig(llm_config()).await;
    // 4 USD profit gives 1.30 USD a day: Frugal.
    rig.budget.set_net_profit_7d(4_000_000);
    assert_eq!(rig.budget.state().mode, BudgetMode::Frugal);
    rig.mock.push("chat/completions", chat_text("summary"));
    let tools = TestTools::new(&[], &Value::Null);
    rig.llm
        .investigate(LlmStep::Investigate, &context(), &tools)
        .await
        .unwrap();
    assert_eq!(
        rig.mock.bodies("chat/completions")[0]["model"],
        "cheap-model"
    );
}

/// Scenario: Survival. WHEN the budget left is below the survival line THEN no model call.
#[tokio::test]
async fn survival_makes_no_model_call() {
    let rig = rig(llm_config()).await;
    rig.budget.record_spend(2_300_000);
    assert_eq!(rig.budget.state().mode, BudgetMode::Survival);
    let tools = TestTools::new(&[], &Value::Null);
    let err = rig
        .llm
        .investigate(LlmStep::Investigate, &context(), &tools)
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::Budget(_)), "{err}");
    let plan_err = rig.llm.plan(&context(), &tools).await.unwrap_err();
    assert!(matches!(plan_err, ModelError::Budget(_)));
    let embedder = CloudflareEmbedder::new(rig.gateway.clone(), "bge", 3, Arc::clone(&rig.budget));
    assert!(matches!(
        embedder.embed("x").await,
        Err(ModelError::Budget(_))
    ));
    assert!(rig.mock.seen.lock().unwrap().is_empty());
}

/// Review of PR 28: a paid round can push the budget into Survival. The next round of the same
/// step must then make no request.
#[tokio::test]
async fn a_tool_round_rechecks_the_budget() {
    let rig = rig(llm_config()).await;
    // 2.50 USD a day: 0.26 USD left, Frugal. One 0.02 USD call leaves 0.24 USD, Survival.
    rig.budget.record_spend(2_240_000);
    *rig.mock.price.lock().unwrap() = Some("20000".to_owned());
    rig.mock.push(
        "chat/completions",
        chat_tool_call("c1", "get_rates", &json!({})),
    );
    rig.mock.push("chat/completions", chat_text("done"));
    let tools = TestTools::new(&["get_rates"], &json!({}));
    let err = rig
        .llm
        .investigate(LlmStep::Investigate, &context(), &tools)
        .await
        .unwrap_err();
    assert!(matches!(err, ModelError::Budget(_)), "{err}");
    assert_eq!(rig.log.drain().len(), 1, "only the first round was paid");
    assert_eq!(rig.budget.state().mode, BudgetMode::Survival);
}

#[tokio::test]
async fn tool_rounds_are_limited() {
    let mut config = llm_config();
    config.max_tool_rounds = 1;
    let rig = rig(config).await;
    rig.mock.push(
        "chat/completions",
        chat_tool_call("c1", "get_rates", &json!({})),
    );
    rig.mock.push("chat/completions", chat_text("done"));
    let tools = TestTools::new(&["get_rates"], &json!({}));
    let summary = rig
        .llm
        .investigate(LlmStep::SecondLook, &context(), &tools)
        .await
        .unwrap();
    assert_eq!(summary, "done");
    let bodies = rig.mock.bodies("chat/completions");
    assert!(bodies[0].get("tools").is_some());
    // After one round the tools are withdrawn.
    assert!(bodies[1].get("tools").is_none());
}

/// A plan in the shape of docs/TOOLS.md section 9.
fn plan_json() -> String {
    json!({
        "token": "HBARX",
        "pool": "0x00000000000000000000000000000000004a3b2c",
        "bands": [
            {"side": "buy",
             "lower": {"value": 127_000_000, "receipt": "t8"},
             "upper": {"value": 128_500_000, "receipt": "t8"},
             "amount": {"value": 1_277_500_000_000_u64, "receipt": "t11"}}
        ],
        "expected_profit": {"value": 22_522_010_000_u64, "receipt": "t8"},
        "loss_bound": {"value": 63_875_000_000_u64, "receipt": "t9"},
        "exit_route": "redeem",
        "notes": "",
        "proof": null
    })
    .to_string()
}

fn plan_context() -> Value {
    json!({
        "tick_id": TICK,
        "snapshot": {},
        "judgment": {"label": "forced_liquidation", "p_used": 970_000, "p_raw": 980_000},
        "gate": {"p_star_ppm": 700_000, "pass": true},
        "lean_error": "hR: band above rate",
    })
}

#[tokio::test]
async fn plan_parses_and_retries_once() {
    let rig = rig(llm_config()).await;
    let tools = TestTools::new(&["fill_profit"], &json!({}));
    // First answer is prose, the retry is a fenced plan.
    rig.mock
        .push("chat/completions", chat_text("Here you go, boss."));
    rig.mock.push(
        "chat/completions",
        chat_text(&format!("```json\n{}\n```", plan_json())),
    );
    let plan = rig.llm.plan(&plan_context(), &tools).await.unwrap();
    assert_eq!(plan.bands.len(), 1);
    let bodies = rig.mock.bodies("chat/completions");
    assert_eq!(bodies.len(), 2);
    let system = bodies[0]["messages"][0]["content"].as_str().unwrap();
    // The prompt carries the label policy, the Lean error and the plan schema.
    assert!(system.contains("full size, tight band"));
    assert!(system.contains("hR: band above rate"));
    assert!(system.contains("\"bands\""));
    // The retry told the model what was wrong.
    let retry = bodies[1]["messages"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .clone();
    assert_eq!(retry["role"], "user");

    // Two bad answers in a row fail the step.
    rig.mock.push("chat/completions", chat_text("no"));
    rig.mock.push("chat/completions", chat_text("still no"));
    let err = rig.llm.plan(&plan_context(), &tools).await.unwrap_err();
    assert!(matches!(err, ModelError::Decode(_)), "{err}");
}

fn jev(rig: &Rig) -> JevClient {
    JevClient::new(
        rig.gateway.clone(),
        JevConfig {
            model: "typesafe/jev".to_owned(),
            path: "/decide".to_owned(),
            horizon_hours: 30,
        },
        prompts(),
        Arc::clone(&rig.budget),
    )
}

#[tokio::test]
async fn jev_triage_and_judge_read_probabilities() {
    let rig = rig(llm_config()).await;
    let client = jev(&rig);
    rig.mock.push(
        "decide",
        json!({"answers": {
            "needs_decision": {"p": 0.9412345678},
            "urgency": {"probs": [0.0, 0.1, 0.2, 0.7]}}}),
    );
    let triage = client.triage(&json!({"gap_bps": 80})).await.unwrap();
    assert_eq!(triage.p.get(), 941_234);
    assert_eq!(triage.urgency, Urgency::High);
    let sent = &rig.mock.bodies("decide")[0];
    assert_eq!(sent["model"], "typesafe/jev");
    assert_eq!(sent["state"]["gap_bps"], 80);
    assert!(sent["questions"]["needs_decision"].is_object());

    rig.mock.push(
        "decide",
        json!({"answers": {
            "seller_label": {"probs": {
                "forced_liquidation": 0.91, "market_panic": 0.05, "exploit_pattern": 0.04}},
            "rate_holds": {"p": 0.55}}}),
    );
    let judge = client
        .judge(&json!({"r_min": "1.27"}), "evidence")
        .await
        .unwrap();
    assert_eq!(judge.label, merc_domain::Label::ForcedLiquidation);
    assert_eq!(judge.p_raw.get(), 550_000);
    let sent = &rig.mock.bodies("decide")[1];
    assert_eq!(sent["state"]["evidence"], "evidence");
    // The rate floor was written into the question text.
    assert!(
        sent["questions"]["rate_holds"]["instructions"]
            .as_str()
            .unwrap()
            .contains("1.27")
    );

    // An answer without the label table fails.
    rig.mock
        .push("decide", json!({"answers": {"rate_holds": {"p": 0.5}}}));
    assert!(client.judge(&json!({}), "e").await.is_err());
}

#[test]
fn ppm_reading_is_exact() {
    assert_eq!(ppm_of(&json!(0.55)).unwrap().get(), 550_000);
    assert_eq!(ppm_of(&json!(1)).unwrap().get(), 1_000_000);
    assert_eq!(ppm_of(&json!(1.0)).unwrap().get(), 1_000_000);
    assert_eq!(ppm_of(&json!(0)).unwrap().get(), 0);
    assert_eq!(ppm_of(&json!(0.000001)).unwrap().get(), 1);
    for bad in [json!(1.5), json!(-0.1), json!("0.5"), json!(2)] {
        assert!(ppm_of(&bad).is_err(), "{bad}");
    }
}

#[tokio::test]
async fn embedder_checks_size() {
    let rig = rig(llm_config()).await;
    let embedder =
        CloudflareEmbedder::new(rig.gateway.clone(), "bge-m3", 3, Arc::clone(&rig.budget));
    rig.mock.push(
        "embeddings",
        json!({"data": [{"embedding": [0.25, -0.5, 1.0]}]}),
    );
    assert_eq!(
        embedder.embed("lesson").await.unwrap(),
        vec![0.25, -0.5, 1.0]
    );
    assert_eq!(rig.mock.bodies("embeddings")[0]["model"], "bge-m3");
    rig.mock
        .push("embeddings", json!({"data": [{"embedding": [0.25]}]}));
    assert!(matches!(
        embedder.embed("x").await,
        Err(ModelError::Decode(_))
    ));
}
