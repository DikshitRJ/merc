//! `AlloyVault` reads against a local JSON-RPC relay: retries on 502 and a stalled relay.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use alloy::providers::ProviderBuilder;
use axum::Json;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::post;
use merc_chain::vault::AlloyVault;
use merc_chain::{ChainError, RetryPolicy, Timeouts, VaultReader};
use merc_domain::{Amount, EvmAddress, Price};
use serde_json::{Value, json};

/// A relay that fails the first `fail` requests with 502, then answers every `eth_call` with
/// `uint256(130_000_000)`. With `stall`, it never answers.
async fn relay(fail: usize, stall: bool) -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = Router::new().route(
        "/",
        post(move |Json(req): Json<Value>| {
            let counter = counter.clone();
            async move {
                let n = counter.fetch_add(1, Ordering::SeqCst);
                if stall {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
                if n < fail {
                    return Err(StatusCode::BAD_GATEWAY);
                }
                let result = format!("0x{:064x}", 130_000_000_u64);
                Ok(Json(
                    json!({"jsonrpc": "2.0", "id": req["id"], "result": result}),
                ))
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, hits)
}

fn vault(url: &str) -> AlloyVault<impl alloy::providers::Provider + Clone> {
    let provider = ProviderBuilder::new().connect_http(url.parse().unwrap());
    let address = EvmAddress::parse("0x00000000000000000000000000000000004a3b2d").unwrap();
    AlloyVault::new(&address, provider).unwrap()
}

fn token() -> EvmAddress {
    EvmAddress::parse("0x00000000000000000000000000000000000cba44").unwrap()
}

#[tokio::test]
async fn rate_of_retries_502_then_succeeds() {
    let (url, hits) = relay(1, false).await;
    let v = vault(&url).with_retry(RetryPolicy {
        attempts: 3,
        base: Duration::from_millis(5),
        cap: Duration::from_millis(20),
    });
    assert_eq!(v.rate_of(&token()).await.unwrap(), Price::new(130_000_000));
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

/// `nav()` decodes a `uint256` into base units (the relay answers `130_000_000`).
#[tokio::test]
async fn nav_reads_the_vault_value() {
    let (url, _hits) = relay(0, false).await;
    let v = vault(&url).with_retry(RetryPolicy::NONE);
    assert_eq!(v.nav().await.unwrap(), Amount::new(130_000_000));
}

#[tokio::test]
async fn rate_of_times_out_on_a_stalled_relay() {
    let (url, _hits) = relay(0, true).await;
    let v = vault(&url)
        .with_retry(RetryPolicy::NONE)
        .with_timeouts(Timeouts {
            read: Duration::from_millis(100),
            ..Timeouts::default()
        });
    let r = v.rate_of(&token()).await;
    assert!(matches!(r, Err(ChainError::Timeout(100))), "{r:?}");
}
