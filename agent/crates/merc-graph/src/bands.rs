//! Keeps each band on its side of the pool price (issue 75).
//!
//! A one-sided `SaucerSwap` V2 position has liquidity only when its whole range is on one side of
//! the pool price. Plan cuts a buy band at the price and starts a sell band above it, through the
//! `cap_band` tool, so the new edges carry receipts that Guard can re-run. Execute reads the pool
//! again and stops when the price has moved onto a band, because the proof hash and the HCS
//! record belong to the capped edges.
//!
//! Imports: `merc-math` (`cap_band`), `merc-tools` (`Session`), [`crate::env`], [`crate::plan`].
//! Exports: `CAP_NOTE`, `band_limits` and the methods `Env::pool_price`, `Env::cap_bands`,
//! `Env::band_side_problem`.

use merc_domain::{Cited, Plan, Price, Side, Token};
use merc_math::cap_band;
use merc_models::{DecisionModel, Embedder, Llm};
use merc_tools::Session;
use serde_json::{Value, json};

use crate::env::{Chain, Env, code_scope};
use crate::error::GraphError;
use crate::plan::field;
use crate::rfq::fmt_price;

/// Start of the note Plan adds to a plan when it cuts or drops a band.
pub(crate) const CAP_NOTE: &str = "Capped at the pool price:";

/// The band limits the pool price sets, for the Plan prompt context.
pub(crate) fn band_limits(pool_price: Price) -> Value {
    json!({
        "pool_price": fmt_price(pool_price),
        "buy_upper_max": fmt_price(pool_price),
        "sell_lower_min": fmt_price(Price::new(pool_price.get().saturating_add(1))),
        "rule": "A buy band must end at or below the pool price. A sell band must start above it. Plan cuts a band that crosses the price and drops one that has no room left.",
    })
}

/// The name of a side in tool JSON.
const fn side_name(side: Side) -> &'static str {
    match side {
        Side::Buy => "buy",
        Side::Sell => "sell",
    }
}

impl<C, L, D, E> Env<C, L, D, E>
where
    C: Chain,
    L: Llm + 'static,
    D: DecisionModel + 'static,
    E: Embedder + 'static,
{
    /// The pool price of `token` now, 1e8, from the chain.
    pub(crate) async fn pool_price(&self, token: Token) -> Result<Price, GraphError> {
        let target = self
            .config
            .target(token)
            .ok_or_else(|| GraphError::Config(format!("no target for {token:?}")))?;
        Ok(self.chain.pool_state(&target.pool).await?.price)
    }

    /// Cuts every band of `plan` to its side of `pool_price` with the `cap_band` tool and cites
    /// the tool's receipt for the new edges. A band with no room left leaves the plan, and the
    /// reason goes to `plan.notes`.
    ///
    /// # Errors
    /// Returns a tool error when `cap_band` fails.
    pub(crate) async fn cap_bands(
        &self,
        session: &Session,
        plan: &mut Plan,
        pool_price: Price,
    ) -> Result<(), GraphError> {
        let tools = self.toolbox();
        let scope = code_scope("plan", &["cap_band"]);
        let mut kept = Vec::new();
        let mut dropped = Vec::new();
        for mut band in std::mem::take(&mut plan.bands) {
            let reply = tools
                .call(
                    session,
                    &scope,
                    "cap_band",
                    json!({
                        "side": side_name(band.side),
                        "lower": band.lower.value.get().to_string(),
                        "upper": band.upper.value.get().to_string(),
                        "pool_price": pool_price.get().to_string(),
                    }),
                )
                .await?;
            if reply.output.get("empty").and_then(Value::as_bool) == Some(true) {
                dropped.push(format!(
                    "the {} band {} to {} has no room at pool price {}",
                    side_name(band.side),
                    fmt_price(band.lower.value),
                    fmt_price(band.upper.value),
                    fmt_price(pool_price)
                ));
                continue;
            }
            let (lower, upper) = (
                Price::new(field(&reply.output, "lower")?),
                Price::new(field(&reply.output, "upper")?),
            );
            if (lower, upper) != (band.lower.value, band.upper.value) {
                dropped.push(format!(
                    "the {} band is cut from {} to {} to {} to {}",
                    side_name(band.side),
                    fmt_price(band.lower.value),
                    fmt_price(band.upper.value),
                    fmt_price(lower),
                    fmt_price(upper)
                ));
            }
            band.lower = Cited {
                value: lower,
                receipt: reply.id.clone(),
            };
            band.upper = Cited {
                value: upper,
                receipt: reply.id,
            };
            kept.push(band);
        }
        plan.bands = kept;
        if !dropped.is_empty() {
            let reasons = dropped.join("; ");
            tracing::info!(%reasons, "bands capped at the pool price");
            let notes = format!("{} {CAP_NOTE} {reasons}.", plan.notes);
            notes.trim().clone_into(&mut plan.notes);
        }
        Ok(())
    }

    /// Checks that the pool price has not moved onto a band of `plan`. Returns the reason when
    /// a band would cross it now, so Execute can stop. It does not change the plan: the proof
    /// hash and the HCS record belong to the edges Plan chose.
    ///
    /// # Errors
    /// Returns a chain error when the pool cannot be read.
    pub(crate) async fn band_side_problem(
        &self,
        plan: &Plan,
    ) -> Result<Option<String>, GraphError> {
        let price = self.pool_price(plan.token).await?;
        for band in &plan.bands {
            let (lower, upper) = (band.lower.value, band.upper.value);
            let capped = cap_band(band.side, lower, upper, price)
                .map_err(|_| GraphError::State("pool price overflow"))?;
            if capped != Some((lower, upper)) {
                return Ok(Some(format!(
                    "the pool price {} moved onto the {} band {} to {}",
                    fmt_price(price),
                    side_name(band.side),
                    fmt_price(lower),
                    fmt_price(upper)
                )));
            }
        }
        Ok(None)
    }
}
