//! Guard's receipt check (docs/TOOLS.md §2): every plan number needs a matching receipt.
//!
//! For each cited number: the receipt must exist in the session and mention the value. Every
//! receipt's stored hash must match its fields. Compute and simulate receipts are re-run and
//! must give the same output. Every read and simulate receipt must be bound to an observation
//! of the session's snapshot: snapshot reads are re-run on it, simulate inputs are filled from
//! it again, and other reads must name one of its ids. One failure rejects the whole plan.
//!
//! Imports: `merc-domain` ([`Plan`], [`Receipt`]), [`crate::compute`], [`crate::canonical`].
//! Exports: [`GuardError`], [`verify_plan`].

use std::collections::BTreeMap;

use merc_domain::{DomainError, Observation, Plan, Receipt};
use serde_json::Value;
use thiserror::Error;

use crate::canonical::{canonical_json, receipt_hash};
use crate::catalog::{ToolKind, find};
use crate::compute::{self, RESOLVED_FIELDS};
use crate::read::snapshot_read;

/// Why Guard rejected a plan.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum GuardError {
    /// The plan breaks a structural rule.
    #[error("plan structure: {0}")]
    Structure(DomainError),
    /// A number cites a receipt id the session does not have.
    #[error("{path} cites unknown receipt {receipt}")]
    UnknownReceipt {
        /// JSON path of the number.
        path: String,
        /// Cited id.
        receipt: String,
    },
    /// The cited receipt does not contain the number.
    #[error("{path} = {value} is not in receipt {receipt}")]
    ValueMismatch {
        /// JSON path of the number.
        path: String,
        /// The number.
        value: u128,
        /// Cited id.
        receipt: String,
    },
    /// A stored receipt's hash does not match its fields.
    #[error("receipt {0} hash does not match its content")]
    Tampered(String),
    /// Re-running a compute or simulate receipt gave a different output.
    #[error("receipt {0} re-run gave a different output")]
    RerunMismatch(String),
    /// A read or simulate receipt does not match the session's snapshot.
    #[error("receipt {receipt} does not match the snapshot: {reason}")]
    SnapshotMismatch {
        /// Receipt id.
        receipt: String,
        /// What differs.
        reason: &'static str,
    },
    /// Re-running a receipt failed.
    #[error("receipt {receipt} re-run failed: {reason}")]
    RerunFailed {
        /// Receipt id.
        receipt: String,
        /// Error text.
        reason: String,
    },
}

/// Checks one receipt's snapshot binding.
fn check_snapshot(receipt: &Receipt, snapshot: &[Observation]) -> Result<(), GuardError> {
    let mismatch = |reason| GuardError::SnapshotMismatch {
        receipt: receipt.id.to_string(),
        reason,
    };
    let rerun_failed = |e: crate::ToolError| GuardError::RerunFailed {
        receipt: receipt.id.to_string(),
        reason: e.to_string(),
    };
    let Some(kind) = find(&receipt.tool).map(|d| d.kind) else {
        return Ok(());
    };
    match kind {
        ToolKind::Read => {
            if let Some((output, bound)) =
                snapshot_read(&receipt.tool, &receipt.input, snapshot).map_err(rerun_failed)?
            {
                if bound != receipt.snapshot {
                    return Err(mismatch("bound to another observation"));
                }
                if canonical_json(&output) != canonical_json(&receipt.output) {
                    return Err(mismatch("output differs from the snapshot"));
                }
            } else if receipt
                .snapshot
                .is_none_or(|id| !snapshot.iter().any(|o| o.id == id))
            {
                return Err(mismatch("not bound to a snapshot observation"));
            }
        }
        ToolKind::Simulate => {
            let Some((_, fields)) = RESOLVED_FIELDS.iter().find(|(t, _)| *t == receipt.tool) else {
                return Ok(());
            };
            let mut raw = receipt.input.clone();
            if let Value::Object(map) = &mut raw {
                for f in fields {
                    map.remove(*f);
                }
            }
            let Some((resolved, bound)) =
                compute::resolve_from_snapshot(&receipt.tool, &raw, snapshot)
                    .map_err(rerun_failed)?
            else {
                return Ok(());
            };
            if bound != receipt.snapshot {
                return Err(mismatch("bound to another observation"));
            }
            if canonical_json(&resolved) != canonical_json(&receipt.input) {
                return Err(mismatch("filled inputs differ from the snapshot"));
            }
        }
        ToolKind::Compute | ToolKind::Prove | ToolKind::Learn => {}
    }
    Ok(())
}

/// Checks `plan` against the session's receipts and its Observe snapshot.
///
/// # Errors
/// Returns the first [`GuardError`] found. A plan passes only with no error.
pub fn verify_plan(
    plan: &Plan,
    receipts: &[Receipt],
    snapshot: &[Observation],
) -> Result<(), GuardError> {
    plan.validate().map_err(GuardError::Structure)?;
    let by_id: BTreeMap<&str, &Receipt> = receipts.iter().map(|r| (r.id.as_str(), r)).collect();

    for receipt in receipts {
        let hash = receipt_hash(
            &receipt.tool,
            &receipt.input,
            &receipt.output,
            receipt.snapshot,
        );
        if hash != receipt.hash {
            return Err(GuardError::Tampered(receipt.id.to_string()));
        }
        check_snapshot(receipt, snapshot)?;
    }

    for citation in plan.citations() {
        let Some(receipt) = by_id.get(citation.receipt.as_str()) else {
            return Err(GuardError::UnknownReceipt {
                path: citation.path,
                receipt: citation.receipt.to_string(),
            });
        };
        if !receipt.mentions(citation.value) {
            return Err(GuardError::ValueMismatch {
                path: citation.path,
                value: citation.value,
                receipt: citation.receipt.to_string(),
            });
        }
        if compute::is_pure(&receipt.tool) {
            let again = compute::run(&receipt.tool, &receipt.input).map_err(|e| {
                GuardError::RerunFailed {
                    receipt: receipt.id.to_string(),
                    reason: e.to_string(),
                }
            })?;
            if canonical_json(&again) != canonical_json(&receipt.output) {
                return Err(GuardError::RerunMismatch(receipt.id.to_string()));
            }
        }
    }
    Ok(())
}
