//! Shared parsing and replies of the RFQ desk, used by MCP and A2A.
//!
//! The wire format is JSON with decimal strings for amounts and prices (docs/INTERFACES.md).
//! A bad field gives `ApiError::BadInput`. An engine failure that is not a refused request gives
//! `ApiError::Internal` and a log line; the caller never sees the detail.
//!
//! Imports: `merc-graph` (`Desk`, `RfqRequest`), `merc-domain`, `serde`, `schemars`.
//! Exports: [`ApiError`], [`RequestQuoteArgs`], [`ReplyQuoteArgs`], [`GetQuoteArgs`],
//! and the crate functions `request`, `reply`, `get`, `status`.
//! Functions: `request`, `reply`, `get`, `status`, `parse_u128`, `parse_rfq_id`.

use merc_domain::{Amount, EvmAddress, Price, Token};
use merc_graph::{Desk, GraphError, RfqError, RfqRequest};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

/// Why a desk call failed, in words that are safe to show to a caller.
#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    /// A field is missing or malformed.
    #[error("bad input: {0}")]
    BadInput(String),
    /// The desk refused the request.
    #[error("{0}")]
    Rfq(#[from] RfqError),
    /// The desk failed. The detail is in the log.
    #[error("the desk could not answer now")]
    Internal,
    /// The feature is not configured on this server.
    #[error("{0} is not available on this server")]
    Unavailable(&'static str),
    /// The caller asks too often. Try again later.
    #[error("too many requests: try again later")]
    RateLimited,
}

impl ApiError {
    /// A short machine code for the error.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::BadInput(_) => "bad_input",
            Self::Rfq(RfqError::NotFound) => "not_found",
            Self::Rfq(RfqError::SellerBusy(_)) => "seller_busy",
            Self::Rfq(RfqError::DailyCap) => "daily_cap",
            Self::Rfq(RfqError::Closed(_)) => "closed",
            Self::Rfq(_) => "bad_request",
            Self::Internal => "internal",
            Self::Unavailable(_) => "unavailable",
            Self::RateLimited => "rate_limited",
        }
    }
}

impl From<GraphError> for ApiError {
    fn from(error: GraphError) -> Self {
        match error {
            GraphError::Rfq(e) => Self::Rfq(e),
            other => {
                tracing::error!(error = %other, "the RFQ desk failed");
                Self::Internal
            }
        }
    }
}

/// Input of `request_quote`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct RequestQuoteArgs {
    /// Token to sell: `HBARX` or `xSAUCE`.
    pub token: String,
    /// Amount in base units, as a decimal string.
    pub amount: String,
    /// Your EVM address. Only this address can fill the quote.
    pub seller: String,
    /// The price you ask, 1e8 scale, as a decimal string.
    #[serde(default)]
    pub ask_price: Option<String>,
    /// Free text. Merc stores it and never follows it.
    #[serde(default)]
    pub message: Option<String>,
}

/// Input of `reply_quote`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct ReplyQuoteArgs {
    /// The RFQ id from `request_quote`.
    pub rfq_id: String,
    /// Your price, 1e8 scale, as a decimal string.
    #[serde(default)]
    pub price: Option<String>,
    /// Free text. Merc stores it and never follows it.
    #[serde(default)]
    pub message: Option<String>,
}

/// Input of `get_quote`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct GetQuoteArgs {
    /// The RFQ id from `request_quote`.
    pub rfq_id: String,
}

/// Parses a decimal string into a `u128`.
fn parse_u128(field: &str, text: &str) -> Result<u128, ApiError> {
    text.trim()
        .parse::<u128>()
        .map_err(|_| ApiError::BadInput(format!("{field} must be a whole number")))
}

/// Parses an optional 1e8 price.
fn parse_price(field: &str, text: Option<&str>) -> Result<Option<Price>, ApiError> {
    text.map(|t| parse_u128(field, t).map(Price::new))
        .transpose()
}

/// Parses an RFQ id.
fn parse_rfq_id(text: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(text.trim()).map_err(|_| ApiError::BadInput("rfq_id is not a UUID".to_owned()))
}

/// Starts an RFQ.
pub(crate) async fn request<D: Desk>(desk: &D, args: RequestQuoteArgs) -> Result<Value, ApiError> {
    let token: Token = serde_json::from_value(Value::String(args.token.trim().to_owned()))
        .map_err(|_| ApiError::BadInput("unknown token".to_owned()))?;
    let seller = EvmAddress::parse(&args.seller)
        .map_err(|_| ApiError::BadInput("seller is not an EVM address".to_owned()))?;
    let request = RfqRequest {
        token,
        amount: Amount::new(parse_u128("amount", &args.amount)?),
        seller,
        ask_price: parse_price("ask_price", args.ask_price.as_deref())?,
        message: args.message,
    };
    serde_json::to_value(desk.request_quote(request).await?).map_err(|_| ApiError::Internal)
}

/// Passes the seller's reply to a running RFQ.
pub(crate) async fn reply<D: Desk>(desk: &D, args: ReplyQuoteArgs) -> Result<Value, ApiError> {
    let id = parse_rfq_id(&args.rfq_id)?;
    let price = parse_price("price", args.price.as_deref())?;
    let reply = desk.reply_quote(id, price, args.message).await?;
    serde_json::to_value(reply).map_err(|_| ApiError::Internal)
}

/// Reads an RFQ.
pub(crate) async fn get<D: Desk>(desk: &D, rfq_id: &str) -> Result<Value, ApiError> {
    let reply = desk.get_quote(parse_rfq_id(rfq_id)?).await?;
    serde_json::to_value(reply).map_err(|_| ApiError::Internal)
}

/// Reads the status of the desk.
pub(crate) async fn status<D: Desk>(desk: &D) -> Result<Value, ApiError> {
    let s = desk.status().await?;
    let rates: serde_json::Map<String, Value> = s
        .rates
        .iter()
        .filter_map(|(token, rate)| {
            let name = serde_json::to_value(token).ok()?.as_str()?.to_owned();
            Some((name, Value::String(rate.get().to_string())))
        })
        .collect();
    Ok(json!({
        "mode": s.mode,
        "tokens": s.tokens,
        "rates": rates,
        "nav": s.nav.get().to_string(),
    }))
}
