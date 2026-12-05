//! The read API: `/v1/*` behind x402, plus the free `/v1/status` and `/openapi.json`
//! (docs/INTERFACES.md §3).
//!
//! Every paid route sits behind the x402 layer. An unpaid request gets 402 with the payment
//! details (USDC on Base, `READ_API_PAY_TO`) and the handler never runs. The routes read through
//! the [`Reads`] trait; `StoreReads` answers it from Postgres.
//!
//! Imports: `x402-axum` (payment layer), `x402-chain-eip155` (USDC price tag), `utoipa` (`OpenAPI`),
//! `merc-graph` (`Desk`), `merc-domain` (`Token`, `Label`), `axum`, `chrono`.
//! Exports: [`Reads`], [`ReadQuery`], [`PayConfig`], [`PayNetwork`], [`BuildError`], and the
//! crate functions `routes`, `openapi`.
//! Functions: `routes`, `openapi`, `price_tag`, `parse_query`, and one handler for each route.

use std::future::Future;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chrono::{DateTime, Utc};
use merc_domain::{Label, Token};
use merc_graph::Desk;
use serde::Deserialize;
use serde_json::{Value, json};
use utoipa::OpenApi;
use x402_axum::X402Middleware;
use x402_axum::facilitator_client::FacilitatorClient;
use x402_chain_eip155::chain::ChecksummedAddress;
use x402_chain_eip155::{KnownNetworkEip155, V2Eip155Exact};
use x402_types::networks::USDC;
use x402_types::proto::v2;

use crate::ApiConfig;
use crate::ucp::{Deposits, error_response};
use crate::wire::{self, ApiError};

/// Highest page number of a list route. A larger page would scan a huge `OFFSET`.
const MAX_PAGE: u32 = 10_000;
/// Longest playbook query, in characters. It goes to a paid embedding call.
const MAX_QUERY_CHARS: usize = 512;
/// Time limit of one call to the x402 facilitator (`/supported`, `/verify`, `/settle`).
const FACILITATOR_TIMEOUT: Duration = Duration::from_secs(15);

/// Why the router could not be built.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// The facilitator URL is not a URL.
    #[error("X402_FACILITATOR_URL is not a valid URL")]
    Facilitator,
    /// The pay-to address is not an EVM address.
    #[error("READ_API_PAY_TO is not a valid EVM address")]
    PayTo,
    /// The price is not a USD amount with at most 6 decimals.
    #[error("READ_API_PRICE_USD is not a valid USD amount")]
    Price,
    /// The public URL is not a URL.
    #[error("API_PUBLIC_URL is not a valid URL")]
    PublicUrl,
}

/// The network that takes the read API fees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayNetwork {
    /// Base mainnet, USDC.
    Base,
    /// Base Sepolia, test USDC.
    BaseSepolia,
}

impl FromStr for PayNetwork {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        match text.trim() {
            "base" => Ok(Self::Base),
            "base-sepolia" => Ok(Self::BaseSepolia),
            _ => Err(()),
        }
    }
}

/// How the read API charges.
#[derive(Debug, Clone)]
pub struct PayConfig {
    /// The x402 facilitator that verifies and settles payments.
    pub facilitator_url: String,
    /// The address that receives the fees.
    pub pay_to: String,
    /// The price of one call in USD, for example `0.01`.
    pub price_usd: String,
    /// The network of the fees.
    pub network: PayNetwork,
}

/// The filters of the list routes, parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadQuery {
    /// From time, inclusive.
    pub from: Option<DateTime<Utc>>,
    /// To time, exclusive.
    pub to: Option<DateTime<Utc>>,
    /// Token filter.
    pub token: Option<Token>,
    /// Label filter.
    pub label: Option<Label>,
    /// Page number from 0.
    pub page: u32,
    /// Page size, 1 to 50.
    pub limit: u32,
}

/// What the read routes need from the data side of Merc.
pub trait Reads: Send + Sync {
    /// Daily ledger entries with P&L.
    fn books(&self, query: &ReadQuery) -> impl Future<Output = Result<Value, ApiError>> + Send;

    /// Decision cards with labels, probabilities and proof hashes.
    fn decisions(&self, query: &ReadQuery) -> impl Future<Output = Result<Value, ApiError>> + Send;

    /// Fills.
    fn fills(&self, query: &ReadQuery) -> impl Future<Output = Result<Value, ApiError>> + Send;

    /// Lessons that match `text`.
    fn playbook(&self, text: &str) -> impl Future<Output = Result<Value, ApiError>> + Send;

    /// Calibration: the Brier score of the last resolved calls.
    fn brier(&self) -> impl Future<Output = Result<Value, ApiError>> + Send;
}

/// The query string of the list routes.
#[derive(Debug, Deserialize)]
struct Params {
    from: Option<String>,
    to: Option<String>,
    token: Option<String>,
    label: Option<String>,
    page: Option<u32>,
    limit: Option<u32>,
    q: Option<String>,
}

/// Parses the query string.
fn parse_query(params: Params) -> Result<ReadQuery, ApiError> {
    let time = |name: &str, text: Option<String>| -> Result<Option<DateTime<Utc>>, ApiError> {
        text.map(|t| {
            DateTime::parse_from_rfc3339(t.trim())
                .map(|d| d.with_timezone(&Utc))
                .map_err(|_| ApiError::BadInput(format!("{name} must be an RFC 3339 time")))
        })
        .transpose()
    };
    let token = params
        .token
        .map(|t| {
            serde_json::from_value::<Token>(Value::String(t.trim().to_owned()))
                .map_err(|_| ApiError::BadInput("unknown token".to_owned()))
        })
        .transpose()?;
    let label = params
        .label
        .map(|l| {
            Label::parse(l.trim()).ok_or_else(|| ApiError::BadInput("unknown label".to_owned()))
        })
        .transpose()?;
    let limit = params.limit.unwrap_or(20);
    if !(1..=50).contains(&limit) {
        return Err(ApiError::BadInput("limit must be 1 to 50".to_owned()));
    }
    let page = params.page.unwrap_or(0);
    if page > MAX_PAGE {
        return Err(ApiError::BadInput(format!(
            "page must be at most {MAX_PAGE}"
        )));
    }
    let (from, to) = (time("from", params.from)?, time("to", params.to)?);
    if let (Some(from), Some(to)) = (from, to)
        && from >= to
    {
        return Err(ApiError::BadInput("from must be before to".to_owned()));
    }
    Ok(ReadQuery {
        from,
        to,
        token,
        label,
        page,
        limit,
    })
}

/// Reads the query string; a malformed one is a `bad_input` JSON error, not axum's plain text.
fn query_params(query: Result<Query<Params>, QueryRejection>) -> Result<Params, ApiError> {
    query.map(|Query(p)| p).map_err(|_| {
        ApiError::BadInput(
            "the query string is malformed: limit and page are whole numbers".to_owned(),
        )
    })
}

/// State of the read routes.
struct ReadState<D, R, U> {
    desk: Arc<D>,
    reads: Arc<R>,
    deposits: Arc<U>,
}

/// Turns a read result into an HTTP reply.
fn reply(outcome: Result<Value, ApiError>) -> Response {
    match outcome {
        Ok(value) => Json(value).into_response(),
        Err(error) => error_response(&error),
    }
}

/// `GET /v1/status` (free).
async fn status<D: Desk + 'static, R: Reads + 'static, U: Deposits + 'static>(
    State(state): State<Arc<ReadState<D, R, U>>>,
) -> Response {
    let mut body = match wire::status(state.desk.as_ref()).await {
        Ok(body) => body,
        Err(error) => return error_response(&error),
    };
    // The share price is absent when deposits are not configured.
    let share_price = state.deposits.offer().await.ok().map(|o| o.share_price);
    if let Value::Object(map) = &mut body {
        map.insert(
            "share_price".to_owned(),
            share_price.map_or(Value::Null, Value::String),
        );
    }
    Json(body).into_response()
}

/// `GET /v1/books`.
async fn books<D: Desk + 'static, R: Reads + 'static, U: Deposits + 'static>(
    State(state): State<Arc<ReadState<D, R, U>>>,
    query: Result<Query<Params>, QueryRejection>,
) -> Response {
    match query_params(query).and_then(parse_query) {
        Ok(query) => reply(state.reads.books(&query).await),
        Err(error) => error_response(&error),
    }
}

/// `GET /v1/decisions`.
async fn decisions<D: Desk + 'static, R: Reads + 'static, U: Deposits + 'static>(
    State(state): State<Arc<ReadState<D, R, U>>>,
    query: Result<Query<Params>, QueryRejection>,
) -> Response {
    match query_params(query).and_then(parse_query) {
        Ok(query) => reply(state.reads.decisions(&query).await),
        Err(error) => error_response(&error),
    }
}

/// `GET /v1/fills`.
async fn fills<D: Desk + 'static, R: Reads + 'static, U: Deposits + 'static>(
    State(state): State<Arc<ReadState<D, R, U>>>,
    query: Result<Query<Params>, QueryRejection>,
) -> Response {
    match query_params(query).and_then(parse_query) {
        Ok(query) => reply(state.reads.fills(&query).await),
        Err(error) => error_response(&error),
    }
}

/// `GET /v1/playbook?q`.
async fn playbook<D: Desk + 'static, R: Reads + 'static, U: Deposits + 'static>(
    State(state): State<Arc<ReadState<D, R, U>>>,
    query: Result<Query<Params>, QueryRejection>,
) -> Response {
    let text = match query_params(query) {
        Ok(p) => p.q.unwrap_or_default(),
        Err(error) => return error_response(&error),
    };
    let text = text.trim();
    if text.is_empty() {
        return error_response(&ApiError::BadInput("q is required".to_owned()));
    }
    if text.chars().count() > MAX_QUERY_CHARS {
        return error_response(&ApiError::BadInput(format!(
            "q must be at most {MAX_QUERY_CHARS} characters"
        )));
    }
    reply(state.reads.playbook(text).await)
}

/// `GET /v1/brier`.
async fn brier<D: Desk + 'static, R: Reads + 'static, U: Deposits + 'static>(
    State(state): State<Arc<ReadState<D, R, U>>>,
) -> Response {
    reply(state.reads.brier().await)
}

/// The `OpenAPI` document of the read API.
#[derive(OpenApi)]
#[openapi(
    info(
        title = "Merc read API",
        version = "0.1.0",
        description = "Books, decisions, fills, playbook and calibration of the Merc vault. Paid routes use x402 (USDC on Base)."
    ),
    paths(
        doc_status,
        doc_books,
        doc_decisions,
        doc_fills,
        doc_playbook,
        doc_brier
    )
)]
struct ApiDoc;

/// Mode, rates, NAV and share price. Free.
#[utoipa::path(get, path = "/v1/status", responses((status = 200, description = "Desk status", body = Object)))]
#[allow(dead_code)]
fn doc_status() {}

/// Daily ledger entries with P&L. Paid.
#[utoipa::path(
    get, path = "/v1/books",
    params(
        ("from" = Option<String>, Query, description = "From time, RFC 3339, inclusive"),
        ("to" = Option<String>, Query, description = "To time, RFC 3339, exclusive"),
        ("token" = Option<String>, Query, description = "HBARX or xSAUCE")
    ),
    responses(
        (status = 200, description = "Ledger rows", body = Object),
        (status = 402, description = "x402 payment required")
    )
)]
#[allow(dead_code)]
fn doc_books() {}

/// Decision cards, labels and proof hashes. Paid.
#[utoipa::path(
    get, path = "/v1/decisions",
    params(
        ("from" = Option<String>, Query, description = "From time, RFC 3339, inclusive"),
        ("to" = Option<String>, Query, description = "To time, RFC 3339, exclusive"),
        ("token" = Option<String>, Query, description = "HBARX or xSAUCE"),
        ("label" = Option<String>, Query, description = "Decision label"),
        ("page" = Option<u32>, Query, description = "Page from 0, at most 10000"),
        ("limit" = Option<u32>, Query, description = "Page size, 1 to 50")
    ),
    responses(
        (status = 200, description = "Cards", body = Object),
        (status = 400, description = "Bad query, for example from is not before to"),
        (status = 402, description = "x402 payment required")
    )
)]
#[allow(dead_code)]
fn doc_decisions() {}

/// Fills. Paid.
#[utoipa::path(
    get, path = "/v1/fills",
    params(
        ("from" = Option<String>, Query, description = "From time, RFC 3339, inclusive"),
        ("to" = Option<String>, Query, description = "To time, RFC 3339, exclusive"),
        ("token" = Option<String>, Query, description = "HBARX or xSAUCE"),
        ("label" = Option<String>, Query, description = "Seller label"),
        ("page" = Option<u32>, Query, description = "Page from 0, at most 10000"),
        ("limit" = Option<u32>, Query, description = "Page size, 1 to 50")
    ),
    responses(
        (status = 200, description = "Fills", body = Object),
        (status = 400, description = "Bad query, for example from is not before to"),
        (status = 402, description = "x402 payment required")
    )
)]
#[allow(dead_code)]
fn doc_fills() {}

/// Lessons that match a query. Paid.
#[utoipa::path(
    get, path = "/v1/playbook",
    params(("q" = String, Query, description = "Free text, at most 512 characters; Merc embeds it and searches the lessons")),
    responses(
        (status = 200, description = "Lessons", body = Object),
        (status = 402, description = "x402 payment required")
    )
)]
#[allow(dead_code)]
fn doc_playbook() {}

/// Calibration of the decision model. Paid.
#[utoipa::path(
    get, path = "/v1/brier",
    responses(
        (status = 200, description = "Brier score", body = Object),
        (status = 402, description = "x402 payment required")
    )
)]
#[allow(dead_code)]
fn doc_brier() {}

/// The `OpenAPI` document as JSON.
pub(crate) fn openapi() -> Value {
    serde_json::to_value(ApiDoc::openapi()).unwrap_or_else(|_| json!({}))
}

/// The price tag of one paid call.
fn price_tag(pay: &PayConfig) -> Result<v2::PriceTag, BuildError> {
    let pay_to = ChecksummedAddress::from_str(pay.pay_to.trim()).map_err(|_| BuildError::PayTo)?;
    let usdc = match pay.network {
        PayNetwork::Base => USDC::base(),
        PayNetwork::BaseSepolia => USDC::base_sepolia(),
    };
    let amount = usdc
        .parse(pay.price_usd.trim())
        .map_err(|_| BuildError::Price)?;
    Ok(V2Eip155Exact::price_tag(pay_to, amount))
}

/// The read routes. Paid routes carry the x402 layer; `/v1/status` and `/openapi.json` do not.
///
/// # Errors
/// Returns [`BuildError`] for a bad facilitator URL, address, price or public URL.
pub(crate) fn routes<D, R, U>(
    desk: Arc<D>,
    reads: Arc<R>,
    deposits: Arc<U>,
    config: &ApiConfig,
    pay: &PayConfig,
) -> Result<Router, BuildError>
where
    D: Desk + 'static,
    R: Reads + 'static,
    U: Deposits + 'static,
{
    let base = url::Url::parse(&config.public_url).map_err(|_| BuildError::PublicUrl)?;
    // The client has no timeout by default, so a stalled facilitator would hang every paid route.
    let facilitator = FacilitatorClient::try_from(pay.facilitator_url.as_str())
        .map_err(|_| BuildError::Facilitator)?
        .with_timeout(FACILITATOR_TIMEOUT);
    let x402 = X402Middleware::from_facilitator(Arc::new(facilitator)).with_base_url(base);
    // The playbook costs Merc money (an embedding call), so it settles before the handler runs.
    // One signed payment then cannot buy two calls.
    let prepaid = x402.settle_before_execution();
    let paid =
        |tag: v2::PriceTag, what: &str| x402.with_price_tag(tag).with_description(what.to_owned());
    let state = Arc::new(ReadState {
        desk,
        reads,
        deposits,
    });
    let spec = Arc::new(openapi());
    Ok(Router::new()
        .route(
            "/v1/books",
            get(books::<D, R, U>).layer(paid(price_tag(pay)?, "Merc daily books")),
        )
        .route(
            "/v1/decisions",
            get(decisions::<D, R, U>).layer(paid(price_tag(pay)?, "Merc decision cards")),
        )
        .route(
            "/v1/fills",
            get(fills::<D, R, U>).layer(paid(price_tag(pay)?, "Merc fills")),
        )
        .route(
            "/v1/playbook",
            get(playbook::<D, R, U>).layer(
                prepaid
                    .with_price_tag(price_tag(pay)?)
                    .with_description("Merc playbook search".to_owned()),
            ),
        )
        .route(
            "/v1/brier",
            get(brier::<D, R, U>).layer(paid(price_tag(pay)?, "Merc calibration history")),
        )
        .route("/v1/status", get(status::<D, R, U>))
        .with_state(state)
        .route(
            "/openapi.json",
            get(move || {
                let spec = spec.clone();
                async move { Json(spec.as_ref().clone()) }
            }),
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(from: Option<&str>, token: Option<&str>, limit: Option<u32>) -> Params {
        Params {
            from: from.map(str::to_owned),
            to: None,
            token: token.map(str::to_owned),
            label: None,
            page: None,
            limit,
            q: None,
        }
    }

    #[test]
    fn query_parses_times_tokens_and_limits() {
        let q = parse_query(params(Some("2026-12-01T00:00:00Z"), Some("HBARX"), Some(5))).unwrap();
        assert_eq!(q.token, Some(Token::Hbarx));
        assert_eq!(q.limit, 5);
        assert!(q.from.is_some());
        assert_eq!(parse_query(params(None, None, None)).unwrap().limit, 20);
    }

    fn times(from: &str, to: &str) -> Params {
        Params {
            from: Some(from.to_owned()),
            to: Some(to.to_owned()),
            ..params_none()
        }
    }

    fn params_none() -> Params {
        params(None, None, None)
    }

    #[test]
    fn query_rejects_from_at_or_after_to() {
        let (a, b) = ("2026-12-01T00:00:00Z", "2026-12-02T00:00:00Z");
        assert!(parse_query(times(a, b)).is_ok());
        assert!(matches!(
            parse_query(times(b, a)),
            Err(ApiError::BadInput(_))
        ));
        assert!(matches!(
            parse_query(times(a, a)),
            Err(ApiError::BadInput(_))
        ));
    }

    #[test]
    fn query_rejects_a_huge_page() {
        let mut p = params_none();
        p.page = Some(MAX_PAGE);
        assert!(parse_query(p).is_ok());
        let mut p = params_none();
        p.page = Some(MAX_PAGE + 1);
        assert!(matches!(parse_query(p), Err(ApiError::BadInput(_))));
    }

    #[test]
    fn a_malformed_query_string_is_bad_input_not_plain_text() {
        let uri: axum::http::Uri = "/v1/decisions?limit=abc".parse().unwrap();
        let rejected = Query::<Params>::try_from_uri(&uri);
        assert!(matches!(query_params(rejected), Err(ApiError::BadInput(_))));
    }

    #[test]
    fn query_rejects_bad_values() {
        assert!(parse_query(params(Some("yesterday"), None, None)).is_err());
        assert!(parse_query(params(None, Some("DOGE"), None)).is_err());
        assert!(parse_query(params(None, None, Some(0))).is_err());
        assert!(parse_query(params(None, None, Some(51))).is_err());
    }

    #[test]
    fn price_tags_need_a_valid_address_and_price() {
        let mut pay = PayConfig {
            facilitator_url: "http://127.0.0.1:9".to_owned(),
            pay_to: "0xd8dA6BF26964aF9D7eEd9e03E53415D37aA96045".to_owned(),
            price_usd: "0.01".to_owned(),
            network: PayNetwork::Base,
        };
        assert!(price_tag(&pay).is_ok());
        pay.price_usd = "free".to_owned();
        assert!(matches!(price_tag(&pay), Err(BuildError::Price)));
        pay.price_usd = "0.01".to_owned();
        pay.pay_to = "0x".to_owned();
        assert!(matches!(price_tag(&pay), Err(BuildError::PayTo)));
    }
}
