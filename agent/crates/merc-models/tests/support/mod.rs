//! Shared test support: a mock OpenAI-compatible and Jev gateway, and a scripted tool host.
//!
//! The mock records every request that carries payment (or needs none), answers from a script
//! per path, and asks for an x402 payment when a price is set.
//!
//! Imports: `axum`, `merc-models`, `x402-types` (base64).
//! Exports: `Mock`, `serve`, `TestTools`, `payer`, `budget`, `prompts`, `chat_text`,
//! `chat_tool_call`.
#![allow(dead_code, clippy::unwrap_used, clippy::unused_async_trait_impl)]

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use merc_models::{
    BudgetConfig, BudgetTracker, ModelError, PayerConfig, PaymentLog, PromptStore, ToolCaller,
    ToolDef, ToolReply, X402Payer,
};
use serde_json::{Value, json};
use x402_types::util::Base64Bytes;

/// USDC on Base.
pub const USDC: &str = "0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913";
/// A throwaway key (Hardhat account 0). It never holds funds.
pub const KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";

/// The mock gateway state.
#[derive(Default)]
pub struct Mock {
    /// (path, JSON body) of every served request, oldest first.
    pub seen: Mutex<Vec<(String, Value)>>,
    /// Scripted answers by path, popped in order.
    pub script: Mutex<HashMap<String, VecDeque<Value>>>,
    /// Price in USDC base units; when set, a request without payment gets a 402.
    pub price: Mutex<Option<String>>,
    /// Authorization headers of served requests.
    pub auth: Mutex<Vec<Option<String>>>,
    /// `cf-aig-gateway-id` headers of served requests.
    pub gateway_ids: Mutex<Vec<Option<String>>>,
    /// Scripted error statuses by path, served before the scripted answers.
    pub failures: Mutex<HashMap<String, VecDeque<u16>>>,
}

impl Mock {
    /// Queues an answer for `path`.
    pub fn push(&self, path: &str, answer: Value) {
        self.script
            .lock()
            .unwrap()
            .entry(path.to_owned())
            .or_default()
            .push_back(answer);
    }

    /// Queues an error status for `path`, served before any queued answer.
    pub fn fail(&self, path: &str, status: u16) {
        self.failures
            .lock()
            .unwrap()
            .entry(path.to_owned())
            .or_default()
            .push_back(status);
    }

    /// Bodies served for `path`.
    pub fn bodies(&self, path: &str) -> Vec<Value> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .filter(|(p, _)| p == path)
            .map(|(_, b)| b.clone())
            .collect()
    }
}

async fn handle(
    State(mock): State<Arc<Mock>>,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let price = mock.price.lock().unwrap().clone();
    if let Some(amount) = price
        && !headers.contains_key("payment-signature")
    {
        {
            let challenge = json!({
                "x402Version": 2,
                "accepts": [{
                    "scheme": "exact", "network": "eip155:8453", "amount": amount,
                    "payTo": "0x00000000000000000000000000000000000000a1",
                    "maxTimeoutSeconds": 60, "asset": USDC,
                    "extra": {"name": "USD Coin", "version": "2"}
                }]
            });
            let encoded = Base64Bytes::encode(serde_json::to_vec(&challenge).unwrap()).to_string();
            let mut res = StatusCode::PAYMENT_REQUIRED.into_response();
            res.headers_mut()
                .insert("payment-required", HeaderValue::from_str(&encoded).unwrap());
            return res;
        }
    }
    let path = uri.path().trim_start_matches('/').to_owned();
    let parsed: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    mock.seen.lock().unwrap().push((path.clone(), parsed));
    mock.auth.lock().unwrap().push(
        headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned),
    );
    mock.gateway_ids.lock().unwrap().push(
        headers
            .get("cf-aig-gateway-id")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned),
    );
    let failure = mock
        .failures
        .lock()
        .unwrap()
        .get_mut(&path)
        .and_then(VecDeque::pop_front);
    if let Some(code) = failure {
        return (StatusCode::from_u16(code).unwrap(), "scripted failure").into_response();
    }
    let next = mock
        .script
        .lock()
        .unwrap()
        .get_mut(&path)
        .and_then(VecDeque::pop_front);
    match next {
        Some(answer) => axum::Json(answer).into_response(),
        None => (StatusCode::INTERNAL_SERVER_ERROR, "script empty").into_response(),
    }
}

/// Starts the mock and returns it with its base URL.
pub async fn serve() -> (Arc<Mock>, String) {
    let mock = Arc::new(Mock::default());
    let app = Router::new().fallback(handle).with_state(Arc::clone(&mock));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (mock, url)
}

/// Defaults of `deploy/.env.example`; a 10 USD profit gives a 2.50 USD day.
pub fn budget() -> Arc<BudgetTracker> {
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

/// A paying client with a 0.05 USD cap.
pub fn payer(log: &Arc<PaymentLog>, budget: &Arc<BudgetTracker>) -> X402Payer {
    let config = PayerConfig {
        max_micros_per_call: 50_000,
        asset: USDC.to_owned(),
        networks: vec!["eip155:8453".to_owned()],
        timeout_secs: 120,
    };
    X402Payer::new(KEY, config, Arc::clone(log), Arc::clone(budget)).unwrap()
}

/// The repository's prompts.
pub fn prompts() -> Arc<PromptStore> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../prompts");
    Arc::new(PromptStore::load(&dir).unwrap())
}

/// A chat answer with text.
pub fn chat_text(text: &str) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": text}}]})
}

/// A chat answer that calls one tool.
pub fn chat_tool_call(id: &str, name: &str, args: &Value) -> Value {
    json!({"choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [{
        "id": id, "type": "function",
        "function": {"name": name, "arguments": args.to_string()}}]}}]})
}

/// A tool host with an allow-list, like a scoped toolbox: other names are refused.
pub struct TestTools {
    /// Tools the scope allows, with the output each returns.
    pub allowed: Vec<(String, Value)>,
    /// Every call made, allowed or not.
    pub calls: Mutex<Vec<(String, Value)>>,
}

impl TestTools {
    /// A host that allows `names` and answers each with `output`.
    pub fn new(names: &[&str], output: &Value) -> Self {
        Self {
            allowed: names
                .iter()
                .map(|n| ((*n).to_owned(), output.clone()))
                .collect(),
            calls: Mutex::new(Vec::new()),
        }
    }
}

impl ToolCaller for TestTools {
    async fn call(&self, name: &str, input: Value) -> Result<ToolReply, ModelError> {
        let mut calls = self.calls.lock().unwrap();
        calls.push((name.to_owned(), input));
        let n = calls.len();
        match self.allowed.iter().find(|(t, _)| t == name) {
            Some((_, output)) => Ok(ToolReply {
                receipt_id: format!("t{n}"),
                output: output.clone(),
            }),
            None => Err(ModelError::Provider(format!(
                "tool {name} is not in this scope"
            ))),
        }
    }

    fn specs(&self) -> Vec<ToolDef> {
        self.allowed
            .iter()
            .map(|(name, _)| ToolDef {
                name: name.clone(),
                description: "test tool".to_owned(),
                parameters: json!({"type": "object"}),
            })
            .collect()
    }
}
