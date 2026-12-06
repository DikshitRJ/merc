//! x402 payments: a paying HTTP client with a per-call cap, the payment log and ledger batches
//! (docs/MODELS.md section 7).
//!
//! The Base key signs a USDC transfer authorization only when a payment passes four checks: the
//! asset and network are the configured ones, the price is at most `X402_MAX_USD_PER_CALL`, and
//! the budget still has room. Every payment that passes is booked in the [`PaymentLog`] and in
//! the [`BudgetTracker`] before the request retries. The graph drains the log into the
//! `payments` table and posts [`ledger_batches`] to the HCS ledger topic.
//!
//! Imports: `x402-reqwest` (middleware), `x402-chain-eip155` (signing), `x402-types`,
//! `alloy-signer-local` (key), `merc-domain` ([`Payment`]), [`crate::BudgetTracker`].
//! Exports: [`X402Payer`], [`PayerConfig`], [`PaymentLog`], [`PaymentKind`], [`CallContext`],
//! [`paid`], [`ledger_batches`].
//! Functions: [`X402Payer::new`], [`paid`], [`ledger_batches`].

use std::future::Future;
use std::sync::{Arc, Mutex, PoisonError};

use alloy_signer_local::PrivateKeySigner;
use chrono::Utc;
use merc_domain::Payment;
use reqwest_middleware::ClientWithMiddleware;
use serde_json::{Value, json};
use uuid::Uuid;
use x402_chain_eip155::{V1Eip155ExactClient, V2Eip155ExactClient};
use x402_reqwest::{ReqwestWithPayments, ReqwestWithPaymentsBuild, X402Client};
use x402_types::scheme::client::{PaymentCandidate, PaymentSelector};

use crate::{BudgetTracker, ModelError};

/// What a payment buys. The values match the `payments.kind` check constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentKind {
    /// An LLM call.
    Llm,
    /// A decision-model (Jev) call.
    Decision,
    /// An embedding call.
    Embedding,
    /// A paid data feed.
    Data,
    /// A top-up of the Base wallet.
    TopUp,
}

impl PaymentKind {
    /// The text stored in `payments.kind`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Llm => "llm",
            Self::Decision => "decision",
            Self::Embedding => "embedding",
            Self::Data => "data",
            Self::TopUp => "topup",
        }
    }
}

/// Who asks for the payment: the call the next 402 belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallContext {
    /// What the call buys.
    pub kind: PaymentKind,
    /// Model or data source id.
    pub model: String,
    /// The session, if the call runs inside one.
    pub tick_id: Option<Uuid>,
}

tokio::task_local! {
    /// The call that owns the payments made inside [`paid`].
    static CALL: CallContext;
}

/// The tick id of the enclosing [`paid`] scope, if there is one.
///
/// A client that has no tick of its own (the decision model and the embedder) books its payment
/// with the tick of the step that called it.
pub(crate) fn scope_tick() -> Option<Uuid> {
    CALL.try_with(|c| c.tick_id).ok().flatten()
}

/// Runs `fut` so that every payment made inside it is booked for `ctx`.
pub async fn paid<F: Future>(ctx: CallContext, fut: F) -> F::Output {
    CALL.scope(ctx, fut).await
}

/// Payments waiting to be stored and posted. Shared by the payer and the graph.
#[derive(Debug, Default)]
pub struct PaymentLog {
    rows: Mutex<Vec<Payment>>,
}

impl PaymentLog {
    /// Books one payment.
    pub fn push(&self, payment: Payment) {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(payment);
    }

    /// Takes every payment booked since the last drain, oldest first.
    pub fn drain(&self) -> Vec<Payment> {
        std::mem::take(&mut *self.rows.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// Limits for the payer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayerConfig {
    /// Hard cap for one call (`X402_MAX_USD_PER_CALL`), micro-USD. USDC has 6 decimals, so a
    /// price in USDC base units is already micro-USD.
    pub max_micros_per_call: u64,
    /// The only asset Merc pays with: the USDC contract on Base.
    pub asset: String,
    /// The only networks Merc pays on, as CAIP-2 ids (`eip155:8453`).
    pub networks: Vec<String>,
    /// `MODEL_HTTP_TIMEOUT_SECS`: the longest wait for one model answer, in seconds.
    pub timeout_secs: u64,
}

/// The default of `MODEL_HTTP_TIMEOUT_SECS`.
pub const DEFAULT_TIMEOUT_SECS: u64 = 120;

impl PayerConfig {
    /// The limits for `X402_NETWORK` (`base` or `base-sepolia`) and `X402_MAX_USD_PER_CALL`.
    ///
    /// # Errors
    /// [`ModelError::Provider`] for any other network name.
    pub fn for_network(network: &str, max_micros_per_call: u64) -> Result<Self, ModelError> {
        let (asset, chain) = match network {
            "base" => ("0x833589fCD6eDb6E08f4c7C32D4f71b54bdA02913", "eip155:8453"),
            "base-sepolia" => ("0x036CbD53842c5426634e7929541eC2318f3dCF7e", "eip155:84532"),
            other => {
                return Err(ModelError::Provider(format!(
                    "X402_NETWORK must be base or base-sepolia, not {other}"
                )));
            }
        };
        Ok(Self {
            max_micros_per_call,
            asset: asset.to_owned(),
            networks: vec![chain.to_owned()],
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        })
    }
}

/// Picks the first offer that passes the cap, asset, network and budget checks, and books it.
struct CappedSelector {
    config: PayerConfig,
    log: Arc<PaymentLog>,
    budget: Arc<BudgetTracker>,
}

impl PaymentSelector for CappedSelector {
    fn select<'a>(&self, candidates: &'a [PaymentCandidate]) -> Option<&'a PaymentCandidate> {
        // Check and book in one step: parallel calls must not read the same balance.
        let chosen = candidates.iter().find_map(|c| {
            let micros = u64::try_from(c.amount).ok()?;
            let allowed = c.asset.eq_ignore_ascii_case(&self.config.asset)
                && self
                    .config
                    .networks
                    .iter()
                    .any(|n| *n == c.chain_id.to_string())
                && micros <= self.config.max_micros_per_call;
            (allowed && self.budget.try_reserve(micros)).then_some((c, micros))
        });
        let Some((candidate, micros)) = chosen else {
            tracing::warn!(
                offers = candidates.len(),
                mode = self.budget.state().mode.as_str(),
                "x402 payment refused: over the cap, wrong asset or network, or no budget"
            );
            return None;
        };
        let ctx = CALL.try_with(Clone::clone).unwrap_or_else(|_| CallContext {
            kind: PaymentKind::Data,
            model: candidate.pay_to.clone(),
            tick_id: None,
        });
        self.log.push(Payment {
            id: Uuid::now_v7(),
            tick_id: ctx.tick_id,
            kind: ctx.kind.as_str().to_owned(),
            model: ctx.model,
            usd_micros: micros,
            base_tx: None,
            at: Utc::now(),
        });
        Some(candidate)
    }
}

/// An HTTP client that pays x402 challenges within the limits of [`PayerConfig`].
pub struct X402Payer {
    client: ClientWithMiddleware,
    address: String,
}

impl std::fmt::Debug for X402Payer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("X402Payer")
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

impl X402Payer {
    /// Builds the client for the Base key `private_key_hex` (`X402_PAYER_PRIVATE_KEY`).
    ///
    /// # Errors
    /// [`ModelError::Provider`] when the key does not parse or the HTTP client cannot be built.
    /// The message never contains the key.
    pub fn new(
        private_key_hex: &str,
        config: PayerConfig,
        log: Arc<PaymentLog>,
        budget: Arc<BudgetTracker>,
    ) -> Result<Self, ModelError> {
        let signer: Arc<PrivateKeySigner> = Arc::new(
            private_key_hex
                .trim()
                .parse()
                .map_err(|_| ModelError::Provider("invalid X402_PAYER_PRIVATE_KEY".to_owned()))?,
        );
        let address = signer.address().to_string();
        let timeout = std::time::Duration::from_secs(config.timeout_secs);
        let x402 = X402Client::new()
            .register(V1Eip155ExactClient::new(Arc::clone(&signer)))
            .register(V2Eip155ExactClient::new(signer))
            .with_selector(CappedSelector {
                config,
                log,
                budget,
            });
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .with_payments(x402)
            .build()
            .map_err(|e| ModelError::Provider(format!("http client: {e}")))?;
        Ok(Self {
            client: http,
            address,
        })
    }

    /// The client. Wrap each call in [`paid`] so its payment is booked with the right kind.
    #[must_use]
    pub fn client(&self) -> &ClientWithMiddleware {
        &self.client
    }

    /// The payer's Base address (the wallet the operator tops up).
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }
}

impl From<reqwest_middleware::Error> for ModelError {
    fn from(e: reqwest_middleware::Error) -> Self {
        Self::Provider(e.to_string())
    }
}

impl From<reqwest::Error> for ModelError {
    fn from(e: reqwest::Error) -> Self {
        Self::Provider(e.to_string())
    }
}

/// Groups payments into HCS ledger messages of at most `per_batch` rows each.
///
/// Each message has schema `merc.payments.v1`, a row count and the total in micro-USD. The
/// caller wraps it in an `HcsEnvelope` and posts it to the ledger topic.
#[must_use]
pub fn ledger_batches(payments: &[Payment], per_batch: usize) -> Vec<Value> {
    payments
        .chunks(per_batch.max(1))
        .map(|chunk| {
            let total: u64 = chunk
                .iter()
                .map(|p| p.usd_micros)
                .fold(0, u64::saturating_add);
            json!({
                "schema": "merc.payments.v1",
                "count": chunk.len(),
                "total_usd_micros": total,
                "items": chunk.iter().map(|p| json!({
                    "id": p.id,
                    "kind": p.kind,
                    "model": p.model,
                    "usd_micros": p.usd_micros,
                    "base_tx": p.base_tx,
                    "at": p.at,
                })).collect::<Vec<_>>(),
            })
        })
        .collect()
}
