//! Mirror client against recorded fixtures served by a local axum server.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, RawQuery};
use axum::http::StatusCode;
use axum::routing::get;
use chrono::DateTime;
use merc_chain::mirror::MirrorClient;
use merc_chain::{ChainError, MirrorReader, RetryPolicy};

const TOKEN: &str = include_str!("fixtures/mirror/token.json");
const ACCOUNT: &str = include_str!("fixtures/mirror/account.json");
const TRANSACTIONS: &str = include_str!("fixtures/mirror/transactions.json");
const CONTRACT: &str = include_str!("fixtures/mirror/contract.json");
const LOGS: &str = include_str!("fixtures/mirror/logs.json");

/// Serves the fixtures. An unknown token id gets 404 and an unexpected query string gets 400.
async fn serve() -> String {
    let json = |s: &'static str| ([("content-type", "application/json")], s);
    let app = Router::new()
        .route(
            "/api/v1/tokens/{id}",
            get(move |Path(id): Path<String>| async move {
                if id == "0.0.834116" {
                    Ok(json(TOKEN))
                } else {
                    Err(StatusCode::NOT_FOUND)
                }
            }),
        )
        .route(
            "/api/v1/accounts/{id}",
            get(move |Path(_id): Path<String>| async move { json(ACCOUNT) }),
        )
        .route(
            "/api/v1/transactions",
            get(move |RawQuery(q): RawQuery| async move {
                let q = q.unwrap_or_default();
                if q == "account.id=0.0.4651&limit=10&order=desc" {
                    Ok(json(TRANSACTIONS))
                } else {
                    Err(StatusCode::BAD_REQUEST)
                }
            }),
        )
        .route(
            "/api/v1/contracts/{id}",
            get(move |Path(_id): Path<String>| async move { json(CONTRACT) }),
        )
        .route(
            "/api/v1/contracts/{id}/results/logs",
            get(move |RawQuery(q): RawQuery| async move {
                let q = q.unwrap_or_default();
                if q == "timestamp=gte:1733299000.000000000&limit=100&order=asc" {
                    Ok(json(LOGS))
                } else {
                    Err(StatusCode::BAD_REQUEST)
                }
            }),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

#[tokio::test]
async fn mirror_client_reads_fixtures() {
    let mirror = MirrorClient::new(&serve().await, Duration::from_secs(5)).unwrap();

    let token = mirror.token_info("0.0.834116").await.unwrap();
    assert_eq!((token.symbol.as_str(), token.decimals), ("HBARX", 8));
    assert_eq!(token.total_supply.get(), 5_123_456_789_012_345);
    assert!(token.keys.admin.is_some() && token.keys.supply.is_some());
    assert!(token.keys.pause.is_none() && !token.keys.paused);

    let account = mirror.account_info("0.0.4651").await.unwrap();
    assert_eq!(account.balance.get(), 1_250_000_000_000);
    assert_eq!(account.created_at.unwrap().timestamp(), 1_701_000_000);

    let txs = mirror.account_transactions("0.0.4651", 10).await.unwrap();
    assert_eq!(txs.len(), 2);
    assert_eq!(txs[0].senders, vec!["0.0.4651".to_owned()]);
    assert_eq!(
        txs[1].senders,
        vec!["0.0.7777".to_owned(), "0.0.8888".to_owned()]
    );
    assert_eq!(txs[0].at.timestamp_subsec_nanos(), 987_654_321);

    let contract = mirror.contract_info("0.0.5005").await.unwrap();
    assert_eq!(
        contract.bytecode_hash.to_string(),
        "0x12c1c6c1622ef139f7be5e75d22b0af0c26c294582e9a761716a7444d64bff39"
    );
    assert!(contract.admin_key.is_none());

    let since = DateTime::from_timestamp(1_733_299_000, 0).unwrap();
    let logs = mirror.contract_logs("0.0.5005", since, 500).await.unwrap();
    assert_eq!(logs.len(), 1);
    assert_eq!(logs[0].topics.len(), 2);

    match mirror.token_info("0.0.1").await {
        Err(ChainError::Mirror { status: 404, path }) => assert_eq!(path, "/tokens/0.0.1"),
        other => unreachable!("{other:?}"),
    }
    assert!(matches!(
        mirror.token_info("../x").await,
        Err(ChainError::InvalidInput(_))
    ));
}

const FAST: RetryPolicy = RetryPolicy {
    attempts: 3,
    base: Duration::from_millis(5),
    cap: Duration::from_millis(20),
};

/// Serves `/api/v1/tokens/0.0.834116`: first `fail` answers with `status`, then the fixture.
/// Returns the base URL and the request counter.
async fn flaky(fail: usize, status: StatusCode, stall: bool) -> (String, Arc<AtomicUsize>) {
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = hits.clone();
    let app = Router::new().route(
        "/api/v1/tokens/{id}",
        get(move |Path(_id): Path<String>| {
            let counter = counter.clone();
            async move {
                let n = counter.fetch_add(1, Ordering::SeqCst);
                if stall {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                }
                if n < fail {
                    Err(status)
                } else {
                    Ok(([("content-type", "application/json")], TOKEN))
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, hits)
}

#[tokio::test]
async fn mirror_retries_502_then_succeeds() {
    let (url, hits) = flaky(1, StatusCode::BAD_GATEWAY, false).await;
    let mirror = MirrorClient::new(&url, Duration::from_secs(5))
        .unwrap()
        .with_retry(FAST);
    let token = mirror.token_info("0.0.834116").await.unwrap();
    assert_eq!(token.symbol, "HBARX");
    assert_eq!(hits.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn mirror_does_not_retry_a_404() {
    let (url, hits) = flaky(9, StatusCode::NOT_FOUND, false).await;
    let mirror = MirrorClient::new(&url, Duration::from_secs(5))
        .unwrap()
        .with_retry(FAST);
    let r = mirror.token_info("0.0.834116").await;
    assert!(matches!(r, Err(ChainError::Mirror { status: 404, .. })));
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn mirror_times_out_on_a_stalled_node() {
    let (url, _hits) = flaky(0, StatusCode::OK, true).await;
    let mirror = MirrorClient::new(&url, Duration::from_millis(100))
        .unwrap()
        .with_retry(RetryPolicy::NONE);
    let r = mirror.token_info("0.0.834116").await;
    assert!(r.as_ref().is_err_and(ChainError::is_transient), "{r:?}");
}
