//! UCP deposit offer and checkout (docs/INTERFACES.md §4).
//!
//! A depositor asks for a checkout. Merc creates a scheduled `deposit()` with the depositor as
//! payer and a 10-minute expiry, and returns the schedule id. The depositor signs the schedule
//! to deposit. Merc never holds an unsigned claim on the depositor's HBAR.
//!
//! A checkout never sends HBAR. The payer may not be Merc's own account (the chain layer refuses it),
//! and the amount must fit the room left under the deposit cap.
//!
//! Imports: `merc-chain` (`VaultReader`, `DepositScheduler`), `merc-domain` (`EvmAddress`, `Amount`),
//! `axum`, `chrono`, `serde`, `schemars`.
//! Exports: [`Deposits`], [`UcpDeposits`], [`NoDeposits`], [`Offer`], [`Checkout`],
//! [`CheckoutArgs`], and the crate functions `routes`, `manifest`, `parse_hbar`.
//! Functions: `routes`, `manifest`, `parse_hbar`, `valid_account`.

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration as StdDuration, Instant};

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use chrono::{DateTime, Duration, Utc};
use merc_chain::{DepositScheduler, VaultReader};
use merc_domain::{Amount, EvmAddress};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::wire::ApiError;

/// Tinybars in one HBAR.
const TINYBARS_PER_HBAR: u128 = 100_000_000;
/// Decimal places of HBAR.
const HBAR_DECIMALS: usize = 8;
/// How long a checkout schedule stays open, in seconds.
pub const CHECKOUT_TTL_SECS: i64 = 600;
/// How many checkouts Merc accepts in one hour, from all callers together. Each one costs Merc
/// the create fee of a Hedera schedule.
pub const CHECKOUT_HOURLY_LIMIT: usize = 120;
/// The length of the window of [`CHECKOUT_HOURLY_LIMIT`].
const WINDOW: StdDuration = StdDuration::from_secs(3600);

/// Who may start a checkout now. The create fee is Merc's, so the checkout is rationed.
#[derive(Debug, Default)]
struct Throttle {
    /// Depositors with a schedule that is still open, and when it was made.
    open: HashMap<String, Instant>,
    /// When the checkouts of the last hour were made.
    window: VecDeque<Instant>,
}

impl Throttle {
    /// Takes one slot for `depositor`. False when the depositor has an open schedule or the
    /// hourly limit `global` is used up.
    fn reserve(&mut self, depositor: &str, now: Instant, global: usize) -> bool {
        let ttl = StdDuration::from_secs(CHECKOUT_TTL_SECS.unsigned_abs());
        self.open
            .retain(|_, at| now.saturating_duration_since(*at) < ttl);
        while self
            .window
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= WINDOW)
        {
            self.window.pop_front();
        }
        if self.open.contains_key(depositor) || self.window.len() >= global {
            return false;
        }
        self.open.insert(depositor.to_owned(), now);
        self.window.push_back(now);
        true
    }

    /// Gives the slot back after a checkout that made no schedule.
    fn release(&mut self, depositor: &str) {
        self.open.remove(depositor);
        self.window.pop_back();
    }
}

/// The deposit offer: what a depositor gets and what it risks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// The share price in HBAR, 1e8, as a decimal string.
    pub share_price: String,
    /// The performance fee on profit above the holder's entry price, in basis points.
    pub performance_fee_bps: u16,
    /// The largest total of outside deposits, in tinybars, as a decimal string.
    pub deposit_cap: String,
    /// The share token a depositor receives.
    pub share_token: String,
    /// What can go wrong. Show it to the depositor.
    pub risks: Vec<String>,
}

/// The answer to a checkout: the schedule the depositor must sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkout {
    /// The schedule id (`0.0.n`).
    pub schedule_id: String,
    /// When the schedule expires.
    pub expires_at: DateTime<Utc>,
    /// The payer of the schedule: the depositor.
    pub payer: String,
    /// The HBAR amount of the deposit, as the depositor asked.
    pub amount_hbar: String,
    /// What the depositor must do next.
    pub next: String,
}

/// Input of `deposit_checkout` and `POST /ucp/checkout`.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct CheckoutArgs {
    /// Your Hedera account id (`0.0.n`). You pay and sign the schedule.
    pub depositor: String,
    /// HBAR to deposit, as a decimal string with at most 8 decimals, for example `20000`.
    pub amount_hbar: String,
}

/// What the UCP surface needs from the deposit side of Merc.
pub trait Deposits: Send + Sync {
    /// The current offer.
    fn offer(&self) -> impl Future<Output = Result<Offer, ApiError>> + Send;

    /// Schedules a deposit for `args.depositor`.
    fn checkout(
        &self,
        args: CheckoutArgs,
    ) -> impl Future<Output = Result<Checkout, ApiError>> + Send;
}

/// Deposits answered by a chain client: limits and share price from the vault, schedules from
/// the scheduler.
#[derive(Debug)]
pub struct UcpDeposits<C> {
    chain: Arc<C>,
    vault: EvmAddress,
    throttle: Mutex<Throttle>,
    hourly_limit: usize,
}

impl<C> UcpDeposits<C> {
    /// Deposits into `vault` through `chain`.
    ///
    /// A depositor may have one open schedule at a time, and all depositors together may start
    /// `CHECKOUT_HOURLY_LIMIT` checkouts an hour. More get `rate_limited`.
    pub fn new(chain: Arc<C>, vault: EvmAddress) -> Self {
        Self {
            chain,
            vault,
            throttle: Mutex::new(Throttle::default()),
            hourly_limit: CHECKOUT_HOURLY_LIMIT,
        }
    }

    /// Sets the hourly limit of checkouts from all depositors together.
    #[must_use]
    pub fn with_hourly_limit(mut self, limit: usize) -> Self {
        self.hourly_limit = limit;
        self
    }
}

/// The risks every offer states.
fn risks() -> Vec<String> {
    [
        "Merc trades staked HBAR tokens. The share price can fall and you can lose value.",
        "Withdrawals pay at the next daily settle, not at once.",
        "The vault owns all funds and makes every trading decision. You only hold mHBAR.",
        "Testnet only. Deposits need KYC on mHBAR and fit under a cap.",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

impl<C: VaultReader + DepositScheduler + 'static> Deposits for UcpDeposits<C> {
    async fn offer(&self) -> Result<Offer, ApiError> {
        let limits = self.chain.limits().await.map_err(|e| internal(&e))?;
        let price = self.chain.share_price().await.map_err(|e| internal(&e))?;
        Ok(Offer {
            share_price: price.get().to_string(),
            performance_fee_bps: limits.performance_fee_bps.get(),
            deposit_cap: limits.deposit_cap.get().to_string(),
            share_token: "mHBAR".to_owned(),
            risks: risks(),
        })
    }

    async fn checkout(&self, args: CheckoutArgs) -> Result<Checkout, ApiError> {
        let depositor = args.depositor.trim();
        if !valid_account(depositor) {
            return Err(ApiError::BadInput(
                "depositor must be a Hedera account id such as 0.0.1234".to_owned(),
            ));
        }
        let tinybars = parse_hbar(&args.amount_hbar)?;
        // A schedule carries the amount as a signed 64-bit number of tinybars.
        if i64::try_from(tinybars).is_err() {
            return Err(ApiError::BadInput(
                "amount_hbar is above the largest amount Hedera accepts".to_owned(),
            ));
        }
        let limits = self.chain.limits().await.map_err(|e| internal(&e))?;
        if tinybars > limits.deposit_cap.get() {
            return Err(ApiError::BadInput(
                "amount_hbar is above the deposit cap".to_owned(),
            ));
        }
        // The vault refuses a deposit that leaves no room under the cap. Refuse it here, so
        // Merc does not pay the create fee of a schedule that must fail.
        let nav = self.chain.nav().await.map_err(|e| internal(&e))?;
        if nav.get().saturating_add(tinybars) > limits.deposit_cap.get() {
            return Err(ApiError::BadInput(
                "amount_hbar does not fit in the room left under the deposit cap".to_owned(),
            ));
        }
        let expires_at = Utc::now()
            .checked_add_signed(Duration::seconds(CHECKOUT_TTL_SECS))
            .ok_or(ApiError::Internal)?;
        let reserved = self
            .throttle
            .lock()
            .map_err(|_| ApiError::Internal)?
            .reserve(depositor, Instant::now(), self.hourly_limit);
        if !reserved {
            return Err(ApiError::RateLimited);
        }
        let schedule = match self
            .chain
            .schedule_deposit(&self.vault, depositor, Amount::new(tinybars), expires_at)
            .await
        {
            Ok(schedule) => schedule,
            Err(error) => {
                if let Ok(mut throttle) = self.throttle.lock() {
                    throttle.release(depositor);
                }
                return Err(schedule_failed(&error));
            }
        };
        Ok(Checkout {
            schedule_id: schedule.schedule_id,
            expires_at: schedule.expires_at,
            payer: depositor.to_owned(),
            amount_hbar: args.amount_hbar.trim().to_owned(),
            next: "Associate the mHBAR token, then sign the schedule with ScheduleSign before it expires."
                .to_owned(),
        })
    }
}

/// Logs a chain failure and hides the detail from the caller.
fn internal(error: &merc_chain::ChainError) -> ApiError {
    tracing::error!(%error, "the deposit side failed");
    ApiError::Internal
}

/// Maps a failed schedule. Input the chain layer refuses (for example a payer that is Merc's own
/// account) is the caller's error; everything else is hidden as `internal`.
fn schedule_failed(error: &merc_chain::ChainError) -> ApiError {
    match error {
        merc_chain::ChainError::InvalidInput(what) => ApiError::BadInput(format!("invalid {what}")),
        other => internal(other),
    }
}

/// Deposits that are not configured: every call fails with `unavailable`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoDeposits;

impl Deposits for NoDeposits {
    fn offer(&self) -> impl Future<Output = Result<Offer, ApiError>> + Send {
        std::future::ready(Err(ApiError::Unavailable("deposits")))
    }

    fn checkout(
        &self,
        _args: CheckoutArgs,
    ) -> impl Future<Output = Result<Checkout, ApiError>> + Send {
        std::future::ready(Err(ApiError::Unavailable("deposits")))
    }
}

/// True for `shard.realm.num` with decimal digits only, as numbers that fit in 64 bits. The account
/// number is above 0: `0.0.0` is no account.
fn valid_account(text: &str) -> bool {
    let number = |p: &str| {
        if p.bytes().all(|b| b.is_ascii_digit()) {
            p.parse::<u64>().ok()
        } else {
            None
        }
    };
    let mut parts = text.split('.');
    let (Some(shard), Some(realm), Some(num), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    number(shard).is_some() && number(realm).is_some() && number(num).is_some_and(|n| n != 0)
}

/// Parses a decimal HBAR amount into tinybars. No sign, no exponent, at most 8 decimals, above 0.
///
/// # Errors
/// Returns [`ApiError::BadInput`] for any other text.
pub(crate) fn parse_hbar(text: &str) -> Result<u128, ApiError> {
    let bad =
        || ApiError::BadInput("amount_hbar must be a positive decimal such as 20000".to_owned());
    let text = text.trim();
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    let dangling_dot = text.ends_with('.');
    if whole.is_empty()
        || dangling_dot
        || !digits(whole)
        || !digits(frac)
        || frac.len() > HBAR_DECIMALS
    {
        return Err(bad());
    }
    let whole: u128 = whole.parse().map_err(|_| bad())?;
    let frac_padded = format!("{frac:0<HBAR_DECIMALS$}");
    let frac: u128 = frac_padded.parse().map_err(|_| bad())?;
    let tinybars = whole
        .checked_mul(TINYBARS_PER_HBAR)
        .and_then(|w| w.checked_add(frac))
        .ok_or_else(bad)?;
    if tinybars == 0 {
        return Err(bad());
    }
    Ok(tinybars)
}

/// The `/.well-known/ucp` manifest: what Merc offers and where to check out.
pub(crate) fn manifest(public_url: &str, offer: &Offer) -> Value {
    let base = public_url.trim_end_matches('/');
    json!({
        "name": "Merc",
        "version": "1",
        "capabilities": [{"name": "merc.deposit", "version": "1"}],
        "offer": offer,
        "endpoints": {
            "checkout": format!("{base}/ucp/checkout"),
            "mcp": format!("{base}/mcp"),
        },
        "tools": ["deposit_offer", "deposit_checkout"],
    })
}

/// State of the UCP routes.
struct UcpState<U> {
    deposits: Arc<U>,
    public_url: String,
}

/// Turns an API error into an HTTP reply with a JSON body.
pub(crate) fn error_response(error: &ApiError) -> Response {
    let status = match error {
        ApiError::BadInput(_) | ApiError::Rfq(_) => axum::http::StatusCode::BAD_REQUEST,
        ApiError::Internal => axum::http::StatusCode::INTERNAL_SERVER_ERROR,
        ApiError::Unavailable(_) => axum::http::StatusCode::SERVICE_UNAVAILABLE,
        ApiError::RateLimited => axum::http::StatusCode::TOO_MANY_REQUESTS,
    };
    let status = match error {
        ApiError::Rfq(merc_graph::RfqError::NotFound) => axum::http::StatusCode::NOT_FOUND,
        _ => status,
    };
    (
        status,
        Json(json!({"error": error.code(), "message": error.to_string()})),
    )
        .into_response()
}

/// The desk status with the share price of the deposit offer. The share price is null when
/// deposits are not configured.
pub(crate) async fn status_with_share_price<D: merc_graph::Desk, U: Deposits>(
    desk: &D,
    deposits: &U,
) -> Result<Value, ApiError> {
    let mut body = crate::wire::status(desk).await?;
    let share_price = deposits.offer().await.ok().map(|o| o.share_price);
    if let Value::Object(map) = &mut body {
        map.insert(
            "share_price".to_owned(),
            share_price.map_or(Value::Null, Value::String),
        );
    }
    Ok(body)
}

/// `GET /.well-known/ucp`.
async fn well_known<U: Deposits + 'static>(State(state): State<Arc<UcpState<U>>>) -> Response {
    match state.deposits.offer().await {
        Ok(offer) => Json(manifest(&state.public_url, &offer)).into_response(),
        Err(error) => error_response(&error),
    }
}

/// `POST /ucp/checkout`.
async fn checkout<U: Deposits + 'static>(
    State(state): State<Arc<UcpState<U>>>,
    body: Result<Json<CheckoutArgs>, JsonRejection>,
) -> Response {
    let Ok(Json(args)) = body else {
        return error_response(&ApiError::BadInput(
            "the body must be JSON with depositor and amount_hbar".to_owned(),
        ));
    };
    match state.deposits.checkout(args).await {
        Ok(done) => Json(done).into_response(),
        Err(error) => error_response(&error),
    }
}

/// The UCP routes: the manifest and the checkout.
pub(crate) fn routes<U: Deposits + 'static>(deposits: Arc<U>, public_url: &str) -> Router {
    let state = Arc::new(UcpState {
        deposits,
        public_url: public_url.to_owned(),
    });
    Router::new()
        .route("/.well-known/ucp", get(well_known::<U>))
        .route("/ucp/checkout", post(checkout::<U>))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hbar_amounts_parse_to_tinybars() {
        assert_eq!(parse_hbar("20000").unwrap(), 2_000_000_000_000);
        assert_eq!(parse_hbar("0.00000001").unwrap(), 1);
        assert_eq!(parse_hbar(" 1.5 ").unwrap(), 150_000_000);
        for bad in [
            "",
            "0",
            "0.0",
            "-1",
            "+1",
            "1e3",
            ".5",
            "1.",
            "1.123456789",
            "1,5",
            "abc",
        ] {
            assert!(parse_hbar(bad).is_err(), "{bad:?}");
        }
        assert!(parse_hbar(&"9".repeat(40)).is_err(), "overflow is refused");
    }

    #[test]
    fn account_ids_are_three_numbers() {
        assert!(valid_account("0.0.1234"));
        for bad in [
            "",
            "0.0",
            "0.0.x",
            "0.0.1.2",
            "0..1",
            "0.0.-1",
            "0x1234",
            "0.0.0",
            "0.0.99999999999999999999",
        ] {
            assert!(!valid_account(bad), "{bad:?}");
        }
    }
}
