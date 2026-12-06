//! Learn tools (docs/TOOLS.md §5 `markout` and §7): markout, P&L, Brier, lessons.
//!
//! `propose_lesson` stores the lesson only. Posting it to the HCS playbook topic is a locked
//! call (`post_hcs`) that Execute makes.
//!
//! Imports: `merc-store`, `merc-models` ([`Embedder`]), `merc-math` (Brier, κ),
//! `merc-domain`, `chrono`.
//! Exports: the input types of the learn tools. The tools are `ToolBox` methods.

use chrono::{DateTime, Duration, Utc};
use merc_chain::MirrorReader;
use merc_domain::{Lesson, Markout, Token};
use merc_math::{BRIER_WINDOW, brier, kappa};
use merc_models::Embedder;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::compute::parse;
use crate::num::{int, nat};
use crate::{ToolBox, ToolError};

/// `markout` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkoutIn {
    /// The fill.
    pub fill_id: Uuid,
    /// Horizon in seconds (300, 3600 or 86400).
    pub horizon_s: u32,
}

/// `pnl` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PnlIn {
    /// From time, inclusive.
    #[serde(default)]
    pub from: Option<DateTime<Utc>>,
    /// To time, exclusive.
    #[serde(default)]
    pub to: Option<DateTime<Utc>>,
    /// Token filter.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub token: Option<Token>,
}

/// `brier` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BrierIn {
    /// Number of resolved calls, 1 to 50 (default 50).
    #[serde(default)]
    pub window: Option<u32>,
}

/// `propose_lesson` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProposeLessonIn {
    /// Lesson text, at most 1,000 characters.
    pub text: String,
    /// Closed fills that support the lesson (1 to 20).
    pub evidence_fills: Vec<Uuid>,
}

/// Markout horizons the tool accepts, in seconds.
const HORIZONS: [u32; 3] = [300, 3_600, 86_400];

/// How long after the horizon the observation may be, in seconds. A later one is another time.
const MARKOUT_GRACE_S: i64 = 900;

/// True when `observed_at` is close enough after the horizon time `at` to stand for it.
fn observed_in_time(at: DateTime<Utc>, observed_at: DateTime<Utc>) -> bool {
    observed_at.signed_duration_since(at).num_seconds() <= MARKOUT_GRACE_S
}

/// Signed markout `(m − p) / p` in bps, rounded down (toward negative infinity).
fn markout_bps(fill_price: u128, later: u128) -> Option<i32> {
    let p = i128::try_from(fill_price).ok()?;
    let m = i128::try_from(later).ok()?;
    let scaled = m.checked_sub(p)?.checked_mul(10_000)?;
    i32::try_from(scaled.checked_div_euclid(p)?).ok()
}

impl<M: MirrorReader, E: Embedder> ToolBox<M, E> {
    /// Runs a learn tool and returns its output.
    #[allow(clippy::too_many_lines, reason = "one flat dispatch arm per tool")]
    pub(crate) async fn learn(&self, tool: &str, input: &Value) -> Result<Value, ToolError> {
        let store = self.store()?;
        match tool {
            "markout" => {
                let i: MarkoutIn = parse(tool, input)?;
                if !HORIZONS.contains(&i.horizon_s) {
                    return Err(ToolError::bad(tool, "horizon_s must be 300, 3600 or 86400"));
                }
                let fill = store.fill(i.fill_id).await?;
                let at = fill
                    .at
                    .checked_add_signed(Duration::seconds(i64::from(i.horizon_s)))
                    .ok_or_else(|| ToolError::bad(tool, "horizon out of range"))?;
                let (observed_at, price) = store
                    .pool_price_at_or_after(fill.token, at)
                    .await?
                    .ok_or_else(|| {
                        ToolError::MissingContext("no observation after the horizon yet".into())
                    })?;
                if !observed_in_time(at, observed_at) {
                    return Err(ToolError::MissingContext(
                        "no observation near the horizon".into(),
                    ));
                }
                let bps = markout_bps(fill.avg_price.get(), price.get())
                    .ok_or_else(|| ToolError::bad(tool, "markout out of range"))?;
                store
                    .insert_markout(&Markout {
                        fill_id: fill.id,
                        horizon_s: i.horizon_s,
                        markout_bps: bps,
                    })
                    .await?;
                Ok(
                    json!({"fill_id": fill.id, "horizon_s": i.horizon_s, "markout_bps": bps,
                          "fill_price": nat(fill.avg_price.get()), "price": nat(price.get()), "observed_at": observed_at}),
                )
            }
            "pnl" => {
                let i: PnlIn = parse(tool, input)?;
                let rows: Vec<Value> = store
                    .pnl_summary(i.from, i.to, i.token)
                    .await?
                    .into_iter()
                    .map(|r| {
                        json!({"day": r.day, "token": r.token, "side": r.side, "label": r.label,
                               "realized": int(r.realized.get()), "open_fills": r.open_fills})
                    })
                    .collect();
                Ok(json!({ "rows": rows }))
            }
            "brier" => {
                let i: BrierIn = parse(tool, input)?;
                let window = i.window.unwrap_or(50).clamp(1, 50);
                let mut history = store.resolved_history(window).await?;
                history.reverse();
                Ok(json!({
                    "n": history.len(),
                    "brier_ppm": brier(&history)?,
                    "kappa_ppm": kappa(&history)?,
                }))
            }
            "propose_lesson" => {
                let i: ProposeLessonIn = parse(tool, input)?;
                if i.text.trim().is_empty() || i.text.chars().count() > 1_000 {
                    return Err(ToolError::bad(tool, "text must be 1 to 1000 characters"));
                }
                if i.evidence_fills.is_empty() || i.evidence_fills.len() > 20 {
                    return Err(ToolError::bad(tool, "cite 1 to 20 fills"));
                }
                let vector = self.embedder.embed(&i.text).await?;
                let lesson = Lesson {
                    id: Uuid::now_v7(),
                    text: i.text,
                    evidence_fills: i.evidence_fills,
                    hcs_seq: None,
                };
                store.insert_lesson(&lesson, Some(&vector)).await?;
                Ok(json!({"lesson_id": lesson.id, "stored": true, "posted": false}))
            }
            other => Err(ToolError::UnknownTool(other.to_owned())),
        }
    }

    /// κ from the last [`BRIER_WINDOW`] resolved judgments (default κ with no history).
    pub(crate) async fn current_kappa(&self) -> Result<u32, ToolError> {
        let window = u32::try_from(BRIER_WINDOW).unwrap_or(50);
        let mut history = self.store()?.resolved_history(window).await?;
        history.reverse();
        Ok(kappa(&history)?.get())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_observation_long_after_the_horizon_is_not_used() {
        let at = DateTime::<Utc>::UNIX_EPOCH;
        assert!(observed_in_time(at, at));
        assert!(observed_in_time(
            at,
            at + Duration::seconds(MARKOUT_GRACE_S)
        ));
        assert!(!observed_in_time(
            at,
            at + Duration::seconds(MARKOUT_GRACE_S + 1)
        ));
        assert!(!observed_in_time(at, at + Duration::days(2)));
    }

    #[test]
    fn markout_rounds_down() {
        assert_eq!(markout_bps(130_000_000, 131_300_000), Some(100));
        assert_eq!(markout_bps(130_000_000, 129_999_999), Some(-1));
        assert_eq!(markout_bps(0, 1), None);
    }
}
