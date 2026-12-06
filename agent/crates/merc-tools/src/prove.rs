//! The `lean_check` client for lean-checker (docs/PROOFS.md §6).
//!
//! Every parameter goes out as a decimal string, which lean-checker accepts (PROOFS.md §6).
//!
//! Imports: `reqwest`, `serde`, `schemars`, `merc-domain` ([`Hash32`], [`ProofBody`]),
//! [`crate::num`].
//! Exports: [`LeanKind`], [`LeanRequest`], [`LeanStatus`], [`LeanFailure`],
//! [`LeanResponse`], [`LeanClient`].

use std::collections::BTreeMap;
use std::time::Duration;

use merc_domain::{Hash32, ProofBody};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ToolError;
use crate::num::Nat;

/// What lean-checker checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeanKind {
    /// Buy band (Theorem 1).
    BuyBand,
    /// Sell band (Theorem 1s).
    SellBand,
    /// RFQ quote.
    Rfq,
    /// Exit loss (Theorem 2).
    Exit,
    /// An LLM proof body.
    Proof,
}

/// `POST /check` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LeanRequest {
    /// Template kind.
    pub kind: LeanKind,
    /// The card being proved.
    pub card_id: Uuid,
    /// Natural-number instance parameters (`q`, `cost`, `rmin`, `b`, `m`, ...). Sent to
    /// lean-checker as decimal strings, so values above `u64::MAX` arrive intact.
    pub params: BTreeMap<String, Nat>,
    /// Optional LLM proof body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<ProofBody>,
}

/// Result status.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LeanStatus {
    /// Every theorem holds.
    Pass,
    /// A hypothesis is false.
    Fail,
    /// The proof body was rejected before Lean ran.
    Rejected,
    /// Lean ran out of time.
    Timeout,
}

/// The failed theorem or hypothesis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeanFailure {
    /// Theorem or hypothesis name (`hgap`, ...).
    pub theorem: String,
    /// Values that made it false.
    pub detail: String,
}

/// `POST /check` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LeanResponse {
    /// Result.
    pub status: LeanStatus,
    /// Theorems and hypotheses checked.
    #[serde(default)]
    pub theorems: Vec<String>,
    /// The failure, if any.
    #[serde(default)]
    pub failed: Option<LeanFailure>,
    /// Proof hash for HCS and `setBands`, on pass.
    #[serde(default)]
    pub proof_hash: Option<Hash32>,
    /// Lean version.
    #[serde(default)]
    pub lean_version: String,
    /// Check time in milliseconds.
    #[serde(default)]
    pub elapsed_ms: u64,
}

/// HTTP client for lean-checker.
#[derive(Debug, Clone)]
pub struct LeanClient {
    base_url: String,
    http: reqwest::Client,
}

impl LeanClient {
    /// A client for `base_url` (`LEAN_CHECKER_URL`) with a request timeout.
    ///
    /// # Errors
    /// Returns [`ToolError::Lean`] when the HTTP client cannot be built.
    pub fn new(base_url: &str, timeout: Duration) -> Result<Self, ToolError> {
        let http = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| ToolError::Lean(e.to_string()))?;
        Ok(Self {
            base_url: base_url.trim_end_matches('/').to_owned(),
            http,
        })
    }

    /// Sends `request` to `POST /check`.
    ///
    /// # Errors
    /// Returns [`ToolError::Lean`] on a transport error, a non-2xx status or a body that does
    /// not decode.
    pub async fn check(&self, request: &LeanRequest) -> Result<LeanResponse, ToolError> {
        let response = self
            .http
            .post(format!("{}/check", self.base_url))
            .json(request)
            .send()
            .await
            .map_err(|e| ToolError::Lean(e.to_string()))?;
        let status = response.status();
        if !status.is_success() {
            return Err(ToolError::Lean(format!("status {status}")));
        }
        response
            .json()
            .await
            .map_err(|e| ToolError::Lean(format!("decode: {e}")))
    }
}
