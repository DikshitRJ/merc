//! Tests of the paid read API, the UCP deposit checkout and the identity files over real HTTP.
//!
//! Scenarios: agent-identity / Paid read API / Unpaid books (402 without payment), and
//! agent-identity / UCP checkout / Checkout (a schedule id and an expiry for 20000 HBAR).
//! The chain is `FakeChain`, so no transaction is sent.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unnecessary_wraps,
    clippy::too_many_lines,
    clippy::indexing_slicing,
    clippy::unused_async_trait_impl,
    clippy::redundant_closure_for_method_calls
)]

use std::sync::{Arc, Mutex};

use merc_api::{
    ApiConfig, ApiError, PayConfig, PayNetwork, ReadQuery, Reads, Services, UcpDeposits, app,
};
use merc_chain::fake::{ChainCall, FakeChain};
use merc_domain::{Amount, Bps, EvmAddress, Price, RfqReply, Token};
use merc_graph::{Desk, DeskStatus, GraphError, RfqError, RfqRequest};
use serde_json::{Value, json};
use uuid::Uuid;

const VAULT: &str = "0x1111111111111111111111111111111111111111";
/// The account of the fake chain's operator (Merc's own account).
const OPERATOR: &str = "0.0.9999";
const PAY_TO: &str = "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045";

/// A desk that only knows its status.
struct StatusDesk;

impl Desk for StatusDesk {
    async fn request_quote(&self, _: RfqRequest) -> Result<RfqReply, GraphError> {
        Err(RfqError::NotFound.into())
    }

    async fn reply_quote(
        &self,
        _: Uuid,
        _: Option<Price>,
        _: Option<String>,
    ) -> Result<RfqReply, GraphError> {
        Err(RfqError::NotFound.into())
    }

    async fn get_quote(&self, _: Uuid) -> Result<RfqReply, GraphError> {
        Err(RfqError::NotFound.into())
    }

    async fn status(&self) -> Result<DeskStatus, GraphError> {
        Ok(DeskStatus {
            mode: "normal".to_owned(),
            tokens: vec![Token::Hbarx],
            rates: vec![(Token::Hbarx, Price::new(129_500_000))],
            nav: Amount::new(5_000_000_000_000),
        })
    }
}

/// Reads that record the query and answer with a marker row.
#[derive(Default)]
struct FakeReads {
    seen: Mutex<Vec<String>>,
}

impl FakeReads {
    fn note(&self, route: &str) -> Result<Value, ApiError> {
        self.seen.lock().unwrap().push(route.to_owned());
        Ok(json!({"route": route, "rows": []}))
    }
}

impl Reads for FakeReads {
    async fn books(&self, _: &ReadQuery) -> Result<Value, ApiError> {
        self.note("books")
    }

    async fn decisions(&self, _: &ReadQuery) -> Result<Value, ApiError> {
        self.note("decisions")
    }

    async fn fills(&self, _: &ReadQuery) -> Result<Value, ApiError> {
        self.note("fills")
    }

    async fn playbook(&self, _: &str) -> Result<Value, ApiError> {
        self.note("playbook")
    }

    async fn brier(&self) -> Result<Value, ApiError> {
        self.note("brier")
    }
}

fn limits() -> merc_chain::VaultLimits {
    let bps = |v| Bps::new(v).unwrap();
    merc_chain::VaultLimits {
        inventory_nav_bps: bps(3000),
        daily_loss_bps: bps(200),
        max_pool_discount_bps: bps(500),
        performance_fee_bps: bps(2000),
        min_margin: Price::new(100_000),
        guardian_above: Amount::new(100_000_000_000),
        deposit_cap: Amount::new(5_000_000_000_000),
        wind_down_floor: Amount::new(1_000_000_000_000),
        heartbeat_timeout: 900,
        dead_man_delay: 3600,
        watchdog_interval: 300,
    }
}

struct Stack {
    url: String,
    chain: Arc<FakeChain>,
    reads: Arc<FakeReads>,
}

/// Starts the full app on a free port. The facilitator URL points to a closed port, so no
/// payment can ever verify.
async fn serve() -> Stack {
    serve_with(
        FakeChain::new()
            .with_limits(limits())
            .with_nav(Amount::new(1_000_000_000_000))
            .with_share_price(Price::new(110_000_000))
            .with_operator(OPERATOR),
    )
    .await
}

/// Like [`serve`], on a given fake chain.
async fn serve_with(chain: FakeChain) -> Stack {
    let chain = Arc::new(chain);
    let reads = Arc::new(FakeReads::default());
    let deposits = Arc::new(UcpDeposits::new(
        chain.clone(),
        EvmAddress::parse(VAULT).unwrap(),
    ));
    let services = Services {
        desk: Arc::new(StatusDesk),
        reads: reads.clone(),
        deposits,
        registration: json!({"type": "registration-v1", "name": "Merc"}),
    };
    let pay = PayConfig {
        facilitator_url: "http://127.0.0.1:9".to_owned(),
        pay_to: PAY_TO.to_owned(),
        price_usd: "0.01".to_owned(),
        network: PayNetwork::BaseSepolia,
    };
    let router = app(services, &ApiConfig::default(), &pay).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    Stack { url, chain, reads }
}

async fn mcp_call(url: &str, name: &str, arguments: Value) -> Value {
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                      "params": {"name": name, "arguments": arguments}});
    let text = reqwest::Client::new()
        .post(format!("{url}/mcp"))
        .header("accept", "application/json, text/event-stream")
        .json(&body)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    let json: Value = serde_json::from_str(&text).unwrap_or_else(|_| {
        let line = text.lines().find_map(|l| l.strip_prefix("data:")).unwrap();
        serde_json::from_str(line.trim()).unwrap()
    });
    json["result"].clone()
}

#[tokio::test]
async fn unpaid_books_return_402_with_x402_details() {
    let stack = serve().await;
    let response = reqwest::get(format!("{}/v1/books?from=2026-12-01T00:00:00Z", stack.url))
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 402);
    let header = response.headers().get("payment-required").cloned();
    let body = response.text().await.unwrap();
    assert!(
        header.is_some() || body.contains("accepts"),
        "no x402 details: {body}"
    );
    assert!(
        stack.reads.seen.lock().unwrap().is_empty(),
        "the handler ran without payment"
    );
}

#[tokio::test]
async fn every_paid_route_is_gated() {
    let stack = serve().await;
    for route in [
        "/v1/books",
        "/v1/decisions",
        "/v1/fills",
        "/v1/playbook?q=panic",
        "/v1/brier",
    ] {
        let status = reqwest::get(format!("{}{route}", stack.url))
            .await
            .unwrap()
            .status()
            .as_u16();
        assert_eq!(status, 402, "{route}");
    }
    assert!(stack.reads.seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn status_and_openapi_are_free() {
    let stack = serve().await;
    let status: Value = reqwest::get(format!("{}/v1/status", stack.url))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(status["mode"], "normal");
    assert_eq!(status["nav"], "5000000000000");
    assert_eq!(status["share_price"], "110000000");

    let spec: Value = reqwest::get(format!("{}/openapi.json", stack.url))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(spec["openapi"].as_str().unwrap().starts_with("3."));
    for path in [
        "/v1/status",
        "/v1/books",
        "/v1/decisions",
        "/v1/fills",
        "/v1/playbook",
        "/v1/brier",
    ] {
        assert!(spec["paths"][path].is_object(), "missing {path}");
    }
    assert!(spec["paths"]["/v1/books"]["get"]["responses"]["402"].is_object());
}

#[tokio::test]
async fn ucp_manifest_holds_the_deposit_offer() {
    let stack = serve().await;
    let manifest: Value = reqwest::get(format!("{}/.well-known/ucp", stack.url))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(manifest["offer"]["share_price"], "110000000");
    assert_eq!(manifest["offer"]["performance_fee_bps"], 2000);
    assert_eq!(manifest["offer"]["deposit_cap"], "5000000000000");
    assert!(manifest["offer"]["risks"].as_array().unwrap().len() > 1);
    assert!(
        manifest["endpoints"]["checkout"]
            .as_str()
            .unwrap()
            .ends_with("/ucp/checkout")
    );
}

#[tokio::test]
async fn mcp_deposit_checkout_returns_a_schedule_id_and_an_expiry() {
    let stack = serve().await;
    let result = mcp_call(
        &stack.url,
        "deposit_checkout",
        json!({"depositor": "0.0.1234", "amount_hbar": "20000"}),
    )
    .await;
    assert_ne!(result["isError"], json!(true), "{result}");
    let checkout = &result["structuredContent"];
    assert!(
        checkout["schedule_id"]
            .as_str()
            .unwrap()
            .starts_with("0.0.")
    );
    let expires: chrono::DateTime<chrono::Utc> =
        checkout["expires_at"].as_str().unwrap().parse().unwrap();
    let ttl = (expires - chrono::Utc::now()).num_seconds();
    assert!(
        (590..=600).contains(&ttl),
        "expiry is 10 minutes out, got {ttl}s"
    );
    match stack.chain.calls().as_slice() {
        [
            ChainCall::ScheduleDeposit {
                vault,
                depositor,
                amount,
                expires_at,
            },
        ] => {
            assert_eq!(vault.as_str(), VAULT);
            assert_eq!(depositor, "0.0.1234");
            assert_eq!(amount.get(), 2_000_000_000_000, "20000 HBAR in tinybars");
            assert_eq!(*expires_at, expires);
        }
        other => panic!("unexpected calls: {other:?}"),
    }

    let offer = mcp_call(&stack.url, "deposit_offer", json!({})).await;
    assert_eq!(offer["structuredContent"]["share_price"], "110000000");
}

#[tokio::test]
async fn http_checkout_matches_the_mcp_tool() {
    let stack = serve().await;
    let response = reqwest::Client::new()
        .post(format!("{}/ucp/checkout", stack.url))
        .json(&json!({"depositor": "0.0.1234", "amount_hbar": "20000.5"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let body: Value = response.json().await.unwrap();
    assert!(body["schedule_id"].as_str().is_some());
    assert!(body["expires_at"].as_str().is_some());
    assert!(matches!(
        stack.chain.calls().as_slice(),
        [ChainCall::ScheduleDeposit { amount, .. }] if amount.get() == 2_000_050_000_000
    ));
}

#[tokio::test]
async fn checkout_refuses_bad_input_and_schedules_nothing() {
    let stack = serve().await;
    let cases = [
        json!({"depositor": "not-an-account", "amount_hbar": "100"}),
        json!({"depositor": "0.0.1234", "amount_hbar": "0"}),
        json!({"depositor": "0.0.1234", "amount_hbar": "-5"}),
        json!({"depositor": "0.0.1234", "amount_hbar": "1.123456789"}),
        json!({"depositor": "0.0.1234", "amount_hbar": "50001"}),
    ];
    for case in cases {
        let response = reqwest::Client::new()
            .post(format!("{}/ucp/checkout", stack.url))
            .json(&case)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status().as_u16(), 400, "{case}");
        let body: Value = response.json().await.unwrap();
        assert_eq!(body["error"], "bad_input", "{case}");
    }
    assert!(stack.chain.calls().is_empty(), "nothing may be scheduled");
}

/// Posts a checkout and returns the HTTP status and the error code.
async fn checkout_status(stack: &Stack, case: &Value) -> (u16, Value) {
    let response = reqwest::Client::new()
        .post(format!("{}/ucp/checkout", stack.url))
        .json(case)
        .send()
        .await
        .unwrap();
    (response.status().as_u16(), response.json().await.unwrap())
}

/// Review of PR 34, blocker: the operator signs the `ScheduleCreate`, so a schedule with the
/// operator as payer would run at once with Merc's HBAR. The checkout refuses it.
#[tokio::test]
async fn checkout_refuses_the_operator_account_as_payer() {
    let stack = serve().await;
    let (status, body) = checkout_status(
        &stack,
        &json!({"depositor": OPERATOR, "amount_hbar": "20000"}),
    )
    .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (400, Some("bad_input")),
        "{body}"
    );
    assert!(stack.chain.calls().is_empty(), "nothing may be scheduled");
}

/// Review of PR 34, major: `0.0.0` is no account, and an amount above the signed 64-bit range
/// is a client error, not a 500 from the chain layer.
#[tokio::test]
async fn checkout_refuses_a_zero_account_and_an_amount_beyond_i64() {
    let huge_cap = FakeChain::new()
        .with_limits(merc_chain::VaultLimits {
            deposit_cap: Amount::new(u128::MAX / 4),
            ..limits()
        })
        .with_nav(Amount::new(0))
        .with_share_price(Price::new(110_000_000));
    let stack = serve_with(huge_cap).await;
    for case in [
        json!({"depositor": "0.0.0", "amount_hbar": "100"}),
        json!({"depositor": "0.0.1234", "amount_hbar": "100000000000"}), // 1e19 tinybars
    ] {
        let (status, body) = checkout_status(&stack, &case).await;
        assert_eq!(
            (status, body["error"].as_str()),
            (400, Some("bad_input")),
            "{case}"
        );
    }
    assert!(stack.chain.calls().is_empty(), "nothing may be scheduled");
}

/// Review of PR 34, minor: no schedule for an amount that cannot fit under the cap, since Merc
/// pays the create fee and the vault would refuse the deposit.
#[tokio::test]
async fn checkout_refuses_an_amount_that_leaves_no_room_under_the_cap() {
    let full = FakeChain::new()
        .with_limits(limits())
        .with_nav(Amount::new(4_990_000_000_000)) // cap 5e12: room for 100 HBAR
        .with_share_price(Price::new(110_000_000));
    let stack = serve_with(full).await;
    let (status, _) = checkout_status(
        &stack,
        &json!({"depositor": "0.0.1234", "amount_hbar": "101"}),
    )
    .await;
    assert_eq!(status, 400);
    assert!(stack.chain.calls().is_empty(), "nothing may be scheduled");
    let (status, _) = checkout_status(
        &stack,
        &json!({"depositor": "0.0.1234", "amount_hbar": "100"}),
    )
    .await;
    assert_eq!(status, 200);
}

#[tokio::test]
async fn the_registration_file_and_the_card_are_served() {
    let stack = serve().await;
    let file: Value = reqwest::get(format!("{}/.well-known/agent-registration.json", stack.url))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(file["name"], "Merc");
    let card: Value = reqwest::get(format!("{}/.well-known/agent-card.json", stack.url))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ids: Vec<&str> = card["skills"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["rfq", "deposit"]);
}

/// Deposits whose checkout is slow, to hold a request open.
struct SlowDeposits {
    pause: std::time::Duration,
}

impl merc_api::Deposits for SlowDeposits {
    async fn offer(&self) -> Result<merc_api::Offer, ApiError> {
        Err(ApiError::Unavailable("deposits"))
    }

    async fn checkout(&self, _: merc_api::CheckoutArgs) -> Result<merc_api::Checkout, ApiError> {
        tokio::time::sleep(self.pause).await;
        Err(ApiError::Unavailable("deposits"))
    }
}

/// Starts the full app over slow deposits and the given limits.
async fn serve_slow(config: ApiConfig, pause: std::time::Duration) -> String {
    let services = Services {
        desk: Arc::new(StatusDesk),
        reads: Arc::new(FakeReads::default()),
        deposits: Arc::new(SlowDeposits { pause }),
        registration: json!({"type": "registration-v1"}),
    };
    let pay = PayConfig {
        facilitator_url: "http://127.0.0.1:9".to_owned(),
        pay_to: PAY_TO.to_owned(),
        price_usd: "0.01".to_owned(),
        network: PayNetwork::BaseSepolia,
    };
    let router = app(services, &config, &pay).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    url
}

/// Review of the API and binary crates, major: the in-flight limit covered the desk routes only.
/// The checkout and the read routes ran without it.
#[tokio::test]
async fn the_in_flight_limit_covers_the_checkout_and_the_read_routes() {
    let config = ApiConfig {
        max_in_flight: 1,
        ..ApiConfig::default()
    };
    let url = serve_slow(config, std::time::Duration::from_millis(600)).await;
    let slow = tokio::spawn({
        let url = url.clone();
        async move {
            reqwest::Client::new()
                .post(format!("{url}/ucp/checkout"))
                .json(&json!({"depositor": "0.0.1234", "amount_hbar": "1"}))
                .send()
                .await
                .unwrap()
                .status()
                .as_u16()
        }
    });
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    for route in [
        "/v1/status",
        "/v1/books",
        "/.well-known/ucp",
        "/openapi.json",
    ] {
        let status = reqwest::get(format!("{url}{route}"))
            .await
            .unwrap()
            .status();
        assert_eq!(status.as_u16(), 503, "{route} ran beside a full limit");
    }
    assert_eq!(
        slow.await.unwrap(),
        503,
        "the held request ends with unavailable"
    );
}

/// Review, major: the time limit covered the desk routes only.
#[tokio::test]
async fn the_time_limit_covers_the_checkout() {
    let config = ApiConfig {
        request_timeout: std::time::Duration::from_millis(100),
        ..ApiConfig::default()
    };
    let url = serve_slow(config, std::time::Duration::from_secs(5)).await;
    let status = reqwest::Client::new()
        .post(format!("{url}/ucp/checkout"))
        .json(&json!({"depositor": "0.0.1234", "amount_hbar": "1"}))
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status.as_u16(), 504);
}

/// Review, major: a free checkout made Merc pay a create fee for every call.
#[tokio::test]
async fn a_depositor_with_an_open_schedule_cannot_start_another() {
    let stack = serve().await;
    let case = json!({"depositor": "0.0.1234", "amount_hbar": "100"});
    assert_eq!(checkout_status(&stack, &case).await.0, 200);
    let (status, body) = checkout_status(&stack, &case).await;
    assert_eq!(
        (status, body["error"].as_str()),
        (429, Some("rate_limited")),
        "{body}"
    );
    let other = json!({"depositor": "0.0.1235", "amount_hbar": "100"});
    assert_eq!(checkout_status(&stack, &other).await.0, 200);
    assert_eq!(
        stack.chain.calls().len(),
        2,
        "the refused call made no schedule"
    );
}

/// Review, major: all callers together may start only a bounded number of checkouts an hour.
#[tokio::test]
async fn the_hourly_checkout_limit_stops_a_flood_from_many_accounts() {
    let chain = Arc::new(
        FakeChain::new()
            .with_limits(limits())
            .with_nav(Amount::new(1_000_000_000_000))
            .with_share_price(Price::new(110_000_000))
            .with_operator(OPERATOR),
    );
    let deposits = merc_api::Deposits::checkout(
        &UcpDeposits::new(chain.clone(), EvmAddress::parse(VAULT).unwrap()).with_hourly_limit(2),
        merc_api::CheckoutArgs {
            depositor: "0.0.2001".to_owned(),
            amount_hbar: "1".to_owned(),
        },
    )
    .await;
    assert!(deposits.is_ok());
    let limited =
        UcpDeposits::new(chain.clone(), EvmAddress::parse(VAULT).unwrap()).with_hourly_limit(2);
    let args = |n: u32| merc_api::CheckoutArgs {
        depositor: format!("0.0.{n}"),
        amount_hbar: "1".to_owned(),
    };
    assert!(
        merc_api::Deposits::checkout(&limited, args(3001))
            .await
            .is_ok()
    );
    assert!(
        merc_api::Deposits::checkout(&limited, args(3002))
            .await
            .is_ok()
    );
    assert!(matches!(
        merc_api::Deposits::checkout(&limited, args(3003)).await,
        Err(ApiError::RateLimited)
    ));
}

/// Review, minor: a body that is not JSON gets a JSON error, not axum's plain text.
#[tokio::test]
async fn bad_bodies_get_json_errors() {
    let stack = serve().await;
    let client = reqwest::Client::new();
    let response = client
        .post(format!("{}/ucp/checkout", stack.url))
        .body("not json")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status().as_u16(), 400);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["error"], "bad_input");
    let rpc: Value = client
        .post(format!("{}/a2a", stack.url))
        .body("not json")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(rpc["error"]["code"], -32700);
}

/// Review, minor: the MCP `get_status` tool returns the share price like `/v1/status`.
#[tokio::test]
async fn mcp_get_status_has_the_share_price() {
    let stack = serve().await;
    let result = mcp_call(&stack.url, "get_status", json!({})).await;
    assert_eq!(
        result["structuredContent"]["share_price"], "110000000",
        "{result}"
    );
}
