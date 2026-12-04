//! Tools that models call, each answer kept as a hashed receipt (docs/TOOLS.md).
//!
//! [`ToolBox::call`] checks the step's scope, resolves snapshot and history inputs, runs the
//! tool and records a [`Receipt`] in the [`Session`]. Guard checks plans with
//! [`verify_plan`]. The money-moving tools live in `locked`, which only `merc-graph` can
//! build (cargo feature `locked`).
//!
//! Imports: `merc-math` (formulas), `merc-domain` (types), `merc-chain` ([`MirrorReader`]),
//! `merc-store` ([`Store`]), `merc-models` ([`Embedder`]), `tracing`.
//! Exports: [`ToolBox`], [`ToolSpec`], [`Session`], [`Scopes`], [`ToolScope`],
//! [`ToolError`], [`GuardError`], [`verify_plan`], [`canonical_json`], [`receipt_hash`],
//! [`LeanClient`], and the modules [`catalog`], [`compute`], [`read`], [`learn`], [`prove`],
//! [`num`]. Money values above `u64::MAX` travel as decimal strings ([`num`]).

pub mod canonical;
pub mod catalog;
pub mod compute;
mod error;
mod guard;
pub mod learn;
#[cfg(any(test, feature = "locked"))]
pub mod locked;
pub mod num;
pub mod prove;
pub mod read;
mod scopes;
mod session;

pub use canonical::{canonical_json, receipt_hash};
pub use error::ToolError;
pub use guard::{GuardError, verify_plan};
pub use prove::LeanClient;
pub use scopes::{Scopes, ToolScope};
pub use session::Session;

use merc_chain::MirrorReader;
use merc_domain::Receipt;
use merc_models::Embedder;
use merc_store::Store;
use serde_json::Value;
use tracing::Instrument;
use uuid::Uuid;

use crate::catalog::{ToolKind, find, parameters};
use crate::compute::{CalibrateIn, parse};
use crate::prove::LeanRequest;

/// A tool as handed to a model: name, description and JSON schema of its input.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Tool name.
    pub name: &'static str,
    /// One-sentence description.
    pub description: &'static str,
    /// JSON schema of the input.
    pub parameters: Value,
}

/// The specs of every tool in `scope`, in scope order.
#[must_use]
pub fn specs(scope: &ToolScope) -> Vec<ToolSpec> {
    scope
        .tools
        .iter()
        .filter_map(|name| {
            let def = find(name)?;
            Some(ToolSpec {
                name: def.name,
                description: def.description,
                parameters: parameters(def.name)?,
            })
        })
        .collect()
}

/// Runs model-visible tools. Generic over the mirror client and the embedder so tests use
/// fakes.
#[derive(Debug)]
pub struct ToolBox<M, E> {
    mirror: M,
    embedder: E,
    store: Option<Store>,
    lean: Option<LeanClient>,
}

impl<M: MirrorReader, E: Embedder> ToolBox<M, E> {
    /// A tool box without a store or lean-checker. Store and Prove tools then fail with
    /// [`ToolError::MissingContext`].
    pub const fn new(mirror: M, embedder: E) -> Self {
        Self {
            mirror,
            embedder,
            store: None,
            lean: None,
        }
    }

    /// Adds the store: history tools, κ, and receipt persistence.
    #[must_use]
    pub fn with_store(mut self, store: Store) -> Self {
        self.store = Some(store);
        self
    }

    /// Adds the lean-checker client.
    #[must_use]
    pub fn with_lean(mut self, lean: LeanClient) -> Self {
        self.lean = Some(lean);
        self
    }

    /// The store, or [`ToolError::MissingContext`].
    pub(crate) fn store(&self) -> Result<&Store, ToolError> {
        self.store
            .as_ref()
            .ok_or_else(|| ToolError::MissingContext("no store".into()))
    }

    /// Calls `name` with `input` for a step whose scope is `scope`.
    ///
    /// The receipt is kept in `session` and, when the box has a store, in the `receipts`
    /// table.
    ///
    /// # Errors
    /// Returns [`ToolError::NotInScope`] when `scope` does not list the tool,
    /// [`ToolError::UnknownTool`] for a name not in the catalog, and the tool's own errors.
    pub async fn call(
        &self,
        session: &Session,
        scope: &ToolScope,
        name: &str,
        input: Value,
    ) -> Result<Receipt, ToolError> {
        let span = tracing::info_span!("tool", tool = name, tick = %session.tick_id());
        async {
            if !scope.allows(name) {
                return Err(ToolError::NotInScope {
                    tool: name.to_owned(),
                    scope: scope.name.clone(),
                });
            }
            let def = find(name).ok_or_else(|| ToolError::UnknownTool(name.to_owned()))?;
            let (input, output, snapshot) = match def.kind {
                ToolKind::Compute | ToolKind::Simulate => {
                    let (resolved, snapshot) = self.resolve(name, input, session).await?;
                    let output = compute::run(name, &resolved)?;
                    (resolved, output, snapshot)
                }
                ToolKind::Read => {
                    let (output, snapshot) = self.read(name, &input, session).await?;
                    (input, output, snapshot)
                }
                ToolKind::Learn => {
                    let output = self.learn(name, &input).await?;
                    (input, output, None)
                }
                ToolKind::Prove => {
                    let request: LeanRequest = parse(name, &input)?;
                    let lean = self
                        .lean
                        .as_ref()
                        .ok_or_else(|| ToolError::MissingContext("no lean-checker".into()))?;
                    let output = serde_json::to_value(lean.check(&request).await?)?;
                    (input, output, None)
                }
            };
            let receipt = session.record(name, input, output, snapshot);
            if let Some(store) = &self.store {
                store.insert_receipt(&receipt).await?;
            }
            tracing::debug!(receipt = %receipt.id, "tool call recorded");
            Ok(receipt)
        }
        .instrument(span)
        .await
    }

    /// Fills the inputs a pure tool takes from the snapshot or history, so the receipt can be
    /// re-run from its input alone. Returns the resolved input and the snapshot id.
    async fn resolve(
        &self,
        name: &str,
        input: Value,
        session: &Session,
    ) -> Result<(Value, Option<Uuid>), ToolError> {
        match name {
            "backtest" => Err(ToolError::Unavailable("backtest")),
            "calibrate" => {
                let mut i: CalibrateIn = parse(name, &input)?;
                if i.kappa_ppm.is_some() {
                    return Err(ToolError::bad(name, "kappa_ppm is filled by the tool"));
                }
                i.kappa_ppm = Some(self.current_kappa().await?);
                Ok((serde_json::to_value(i)?, None))
            }
            "simulate_swap" | "exit_loss_bound" => {
                compute::resolve_from_snapshot(name, &input, session.snapshot())?
                    .ok_or_else(|| ToolError::UnknownTool(name.to_owned()))
            }
            _ => {
                if !input.is_object() {
                    return Err(ToolError::bad(name, "input must be an object"));
                }
                Ok((input, None))
            }
        }
    }
}
