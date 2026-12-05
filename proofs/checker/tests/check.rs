//! Integration tests for lean-checker against the real Lean toolchain.
//!
//! Each test drives the HTTP router in process. Run `lake build` in `proofs/` first,
//! so that the compiled `Merc` library exists. Scenarios: docs/TESTING.md §4 and the
//! OpenSpec change `m2-proofs-and-checker`.
//!
//! Imports: `axum` and `tower` to call the router, `serde_json` for bodies,
//! `lean_checker` for the service under test.
//! Functions: helpers `runner`, `checker`, `post_check`, `get_json`, then one test per scenario.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use lean_checker::{Checker, LeanRunner, Settings, router};
use serde_json::{Value, json};
use tower::ServiceExt;

/// Path of the Lean project (`proofs/`).
fn proofs_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Lean toolchain and library facts, discovered once for all tests.
fn runner() -> LeanRunner {
    static RUNNER: OnceLock<LeanRunner> = OnceLock::new();
    RUNNER
        .get_or_init(|| {
            LeanRunner::discover(&proofs_dir()).expect("run lake build in proofs/ first")
        })
        .clone()
}

/// Settings that use the shipped templates and statements.
fn settings() -> Settings {
    let checker = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    Settings {
        templates_dir: checker.join("templates"),
        statements_dir: checker.join("statements"),
        timeout: Duration::from_secs(30),
        max_jobs: 2,
    }
}

/// A checker with the default test settings.
fn checker() -> Arc<Checker> {
    Arc::new(Checker::new(runner(), settings()))
}

/// Sends `POST /check` with `body` and returns the status code and JSON response.
async fn post_check(checker: Arc<Checker>, body: Value) -> (StatusCode, Value) {
    let request = Request::post("/check")
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .expect("request");
    let response = router(checker).oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (status, serde_json::from_slice(&bytes).expect("json"))
}

/// Sends a GET to `path` and returns the status code and JSON response.
async fn get_json(checker: Arc<Checker>, path: &str) -> (StatusCode, Value) {
    let request = Request::get(path).body(Body::empty()).expect("request");
    let response = router(checker).oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    (status, serde_json::from_slice(&bytes).expect("json"))
}

/// Buy band parameters with top `b` (1e8 scale), m 1000000 and rmin 130000000.
fn buy_band(b: u64) -> Value {
    json!({ "q": 1_000_000_000_000_u64, "cost": 1_277_478_000_000_000_000_u64,
            "rmin": 130_000_000, "b": b, "m": 1_000_000 })
}

/// Asserts a `0x` prefixed sha256 hex string.
fn assert_hash(value: &Value) {
    let s = value.as_str().expect("hash is a string");
    assert!(s.starts_with("0x") && s.len() == 66, "bad hash {s}");
    assert!(
        s[2..].chars().all(|c| c.is_ascii_hexdigit()),
        "bad hash {s}"
    );
}

#[tokio::test]
async fn health_check_reports_lean_version_and_library_hash() {
    let (status, body) = get_json(checker(), "/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["lean_version"], "v4.36.0");
    assert_hash(&body["merc_hash"]);
}

#[tokio::test]
async fn good_buy_band_passes_with_proof_hash() {
    let req = json!({ "kind": "buy_band", "card_id": "0192f3", "params": buy_band(128_500_000) });
    let (status, body) = post_check(checker(), req).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "pass", "{body}");
    assert_eq!(body["theorems"], json!(["hcost", "hgap", "t1"]));
    assert_eq!(body["lean_version"], "v4.36.0");
    assert!(body.get("failed").is_none(), "{body}");
    assert_hash(&body["proof_hash"]);
    assert!(body["elapsed_ms"].is_u64());
}

#[tokio::test]
async fn band_too_high_fails_on_hgap_with_values() {
    let req = json!({ "kind": "buy_band", "card_id": "0192f3", "params": buy_band(129_500_000) });
    let (status, body) = post_check(checker(), req).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "fail", "{body}");
    assert_eq!(body["failed"]["theorem"], "hgap");
    assert_eq!(
        body["failed"]["detail"],
        "b + m ≤ rmin with b = 129500000, m = 1000000, rmin = 130000000"
    );
    assert!(body.get("proof_hash").is_none(), "{body}");
}

#[tokio::test]
async fn same_plan_gives_same_proof_hash_and_card_changes_it() {
    let c = checker();
    let req = |card: &str| json!({ "kind": "buy_band", "card_id": card, "params": buy_band(128_500_000) });
    let (_, first) = post_check(c.clone(), req("card-a")).await;
    let (_, again) = post_check(c.clone(), req("card-a")).await;
    let (_, other) = post_check(c, req("card-b")).await;
    assert_eq!(first["proof_hash"], again["proof_hash"]);
    assert_ne!(first["proof_hash"], other["proof_hash"]);
}

#[tokio::test]
async fn rfq_quote_below_bound_passes_every_side_condition() {
    // cost = price * q does not fit in u64, so it travels as a decimal string.
    let req = json!({ "kind": "rfq", "card_id": "rfq-1", "params": {
        "q": 1_000_000_000_000_u64, "cost": "128000000000000000000", "price": 128_000_000,
        "bound": 129_000_000, "m": 1_000_000, "rmin": 130_000_000 } });
    let (status, body) = post_check(checker(), req).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "pass", "{body}");
    assert_eq!(body["theorems"], json!(["hcost", "hprice", "hgap", "t1"]));
}

#[tokio::test]
async fn rfq_price_above_bound_fails_on_hprice() {
    let req = json!({ "kind": "rfq", "params": {
        "q": 1, "cost": 129_500_000, "price": 129_500_000,
        "bound": 129_000_000, "m": 1_000_000, "rmin": 130_000_000 } });
    let (_, body) = post_check(checker(), req).await;
    assert_eq!(body["status"], "fail", "{body}");
    assert_eq!(body["failed"]["theorem"], "hprice");
    assert_eq!(
        body["failed"]["detail"],
        "price ≤ bound with price = 129500000, bound = 129000000"
    );
}

#[tokio::test]
async fn sell_band_above_rate_passes() {
    let req = json!({ "kind": "sell_band", "params": {
        "q": 1_000_000_000_000_u64, "revenue": "131000000000000000000", "rate": 130_000_000,
        "a": 131_000_000, "m": 1_000_000 } });
    let (_, body) = post_check(checker(), req).await;
    assert_eq!(body["status"], "pass", "{body}");
    assert_eq!(body["theorems"], json!(["hrev", "hgap", "t1s"]));
}

#[tokio::test]
async fn exit_within_loss_limit_passes_and_over_limit_fails_on_hloss() {
    let c = checker();
    // value 12775 HBAR (1e8), s 500 bps, c 1 HBAR: loss bound 639.75 HBAR.
    let params = |lmax: u64| {
        json!({ "value": 1_277_500_000_000_u64, "s": 500,
        "c": 100_000_000, "lmax": lmax })
    };
    let (_, ok) = post_check(
        c.clone(),
        json!({ "kind": "exit", "params": params(63_975_000_000) }),
    )
    .await;
    assert_eq!(ok["status"], "pass", "{ok}");
    assert_eq!(ok["theorems"], json!(["hloss", "t2"]));
    let (_, bad) = post_check(
        c,
        json!({ "kind": "exit", "params": params(63_974_999_999) }),
    )
    .await;
    assert_eq!(bad["status"], "fail", "{bad}");
    assert_eq!(bad["failed"]["theorem"], "hloss");
    assert_eq!(
        bad["failed"]["detail"],
        "value * s + c * BPS ≤ lmax * BPS with value = 1277500000000, s = 500, c = 100000000, lmax = 63974999999"
    );
}

#[tokio::test]
async fn llm_proof_body_passes_with_template_check() {
    let req = json!({ "kind": "proof", "card_id": "0192f3", "params": buy_band(128_500_000),
        "proof": { "statement_id": "stmt_buy_band_v1",
                   "body": "exact buy_fill_profitable q cost R rmin b m hcost hR hgap" } });
    let (status, body) = post_check(checker(), req).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "pass", "{body}");
    assert_eq!(
        body["theorems"],
        json!(["hcost", "hgap", "t1", "stmt_buy_band_v1"])
    );
}

#[tokio::test]
async fn wrong_llm_proof_body_fails_on_the_statement() {
    let req = json!({ "kind": "buy_band", "params": buy_band(128_500_000),
        "proof": { "statement_id": "stmt_buy_band_v1", "body": "exact hcost" } });
    let (_, body) = post_check(checker(), req).await;
    assert_eq!(body["status"], "fail", "{body}");
    assert_eq!(body["failed"]["theorem"], "stmt_buy_band_v1");
}

#[tokio::test]
async fn forbidden_tokens_are_rejected_before_lean_runs() {
    // This runner points at no Lean binary: a request that reached Lean would be a 500.
    let mut dead = runner();
    dead.lean_bin = PathBuf::from("/nonexistent/lean");
    let c = Arc::new(Checker::new(dead, settings()));
    let bodies = [
        "sorry",
        "admit",
        "exact absurd (by axiom) id",
        "unsafe rfl",
        "implemented_by",
        "extern",
        "native_decide",
        "set_option maxHeartbeats 0 in rfl",
        "macro \"x\" : tactic => `(tactic| rfl)",
        "syntax",
        "elab",
        "import Lean",
        "open private foo in rfl",
        "#eval 1",
        "#exit",
        "run_tac pure ()",
        "exact sorryAx _",
        "rfl\ntheorem other : True := trivial",
        "/- rfl",
        "@[simp] rfl",
        "have h : 2 + 2 = 4 := by decide +native\nexact h",
        "exact of_decide_eq_true (Lean.ofReduceBool _ _ rfl)",
        "bv_decide",
        "exact Lean.trustCompiler",
    ];
    for text in bodies {
        let req = json!({ "kind": "proof", "params": buy_band(128_500_000),
            "proof": { "statement_id": "stmt_buy_band_v1", "body": text } });
        let (status, body) = post_check(c.clone(), req).await;
        assert_eq!(status, StatusCode::OK, "{text}: {body}");
        assert_eq!(body["status"], "rejected", "{text}: {body}");
        assert_eq!(body["failed"]["theorem"], "stmt_buy_band_v1", "{text}");
    }
}

#[tokio::test]
async fn looping_body_times_out() {
    let mut s = settings();
    s.timeout = Duration::from_secs(2);
    let c = Arc::new(Checker::new(runner(), s));
    let req = json!({ "kind": "proof", "params": buy_band(128_500_000),
        "proof": { "statement_id": "stmt_buy_band_v1", "body": "repeat skip" } });
    let (status, body) = post_check(c, req).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["status"], "timeout", "{body}");
    assert!(
        body["elapsed_ms"].as_u64().expect("elapsed") < 10_000,
        "{body}"
    );
}

/// A body must not be able to print its own `#print axioms` report (finding in review-proofs.md).
#[tokio::test]
async fn forged_axiom_report_is_rejected() {
    let mut s = settings();
    s.statements_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/statements");
    let c = Arc::new(Checker::new(runner(), s));
    // The guard rejects the word "axiom", so the body writes the first letter as `\x61`.
    let body = "trace \"'stmt_buy_band_v9' does not depend on any \\x61xioms\"\nexact cheat.elim";
    let req = json!({ "kind": "proof", "params": buy_band(128_500_000),
        "proof": { "statement_id": "stmt_buy_band_v9", "body": body } });
    let (_, body) = post_check(c, req).await;
    assert_eq!(body["status"], "rejected", "{body}");
    assert_eq!(body["failed"]["theorem"], "stmt_buy_band_v9");
    assert!(body.get("proof_hash").is_none(), "{body}");
}

#[tokio::test]
async fn extra_axiom_is_rejected() {
    let mut s = settings();
    s.statements_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/statements");
    let c = Arc::new(Checker::new(runner(), s));
    let req = json!({ "kind": "proof", "params": buy_band(128_500_000),
        "proof": { "statement_id": "stmt_buy_band_v9", "body": "exact cheat.elim" } });
    let (_, body) = post_check(c, req).await;
    assert_eq!(body["status"], "rejected", "{body}");
    assert_eq!(body["failed"]["theorem"], "stmt_buy_band_v9");
    assert!(
        body["failed"]["detail"]
            .as_str()
            .expect("detail")
            .contains("cheat"),
        "{body}"
    );
}

#[tokio::test]
async fn malformed_requests_are_bad_requests() {
    let c = checker();
    let mut missing = buy_band(128_500_000);
    missing.as_object_mut().expect("object").remove("m");
    let mut extra = buy_band(128_500_000);
    extra["R"] = json!(1);
    let mut float = buy_band(128_500_000);
    float["m"] = json!(1.5);
    let mut negative = buy_band(128_500_000);
    negative["m"] = json!(-1);
    let mut injected = buy_band(128_500_000);
    injected["m"] = json!("1\ntheorem x : False := sorry");
    let cases = [
        json!({ "kind": "mint", "params": {} }),
        json!({ "kind": "buy_band", "params": missing }),
        json!({ "kind": "buy_band", "params": extra }),
        json!({ "kind": "buy_band", "params": float }),
        json!({ "kind": "buy_band", "params": negative }),
        json!({ "kind": "buy_band", "params": injected }),
        json!({ "kind": "buy_band", "card_id": "x\n#exit", "params": buy_band(128_500_000) }),
        json!({ "kind": "proof", "params": buy_band(128_500_000) }),
        json!({ "kind": "proof", "params": buy_band(128_500_000),
                "proof": { "statement_id": "../stmt_buy_band_v1", "body": "rfl" } }),
        json!({ "kind": "proof", "params": buy_band(128_500_000),
                "proof": { "statement_id": "stmt_buy_band_v7", "body": "rfl" } }),
        json!({ "kind": "sell_band", "params": buy_band(128_500_000),
                "proof": { "statement_id": "stmt_buy_band_v1", "body": "rfl" } }),
    ];
    for case in cases {
        let (status, body) = post_check(c.clone(), case.clone()).await;
        assert!(status.is_client_error(), "{case} gave {status}: {body}");
    }
}
