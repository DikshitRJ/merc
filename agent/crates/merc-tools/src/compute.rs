//! Compute and simulate tools: pure functions over `merc-math` (docs/TOOLS.md §4 and §5).
//!
//! Each function takes a fully resolved input. The tool box resolves pool reserves and κ
//! before the call and records the resolved input in the receipt, so Guard can re-run any
//! receipt from its input alone with [`run`].
//!
//! Imports: `merc-math` formulas and units, `serde`, `schemars`, `serde_json`.
//! Exports: [`run`], [`is_pure`] and one input type per tool.

use merc_domain::Observation;
use merc_math::{
    Amount, Bps, PRICE_SCALE, Price, Prob, Reserves, Side, avg_fill, calibrate, cap_band,
    exit_loss_bound, expected_value, fill_profit, kelly_size, min_confidence, mul_div_up,
    range_amounts, ratio_forecast, rfq_bound, simulate_swap, slippage_bps,
};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::ToolError;
use crate::num::{int, nat};
use crate::session::find_pool;

/// Side as it appears in tool JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum SideArg {
    /// Merc buys tokens.
    Buy,
    /// Merc sells tokens.
    Sell,
}

impl From<Side> for SideArg {
    fn from(value: Side) -> Self {
        match value {
            Side::Buy => Self::Buy,
            Side::Sell => Self::Sell,
        }
    }
}

impl From<SideArg> for Side {
    fn from(value: SideArg) -> Self {
        match value {
            SideArg::Buy => Self::Buy,
            SideArg::Sell => Self::Sell,
        }
    }
}

/// `avg_fill` input. Prices are 1e8.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AvgFillIn {
    /// Merc's side.
    pub side: SideArg,
    /// Lower edge a, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub lower: u128,
    /// Upper edge b, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub upper: u128,
}

/// `cap_band` input. Prices are 1e8. Plan runs it in code, never the model.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CapBandIn {
    /// Merc's side.
    pub side: SideArg,
    /// Lower edge, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub lower: u128,
    /// Upper edge, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub upper: u128,
    /// The pool price now, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub pool_price: u128,
}

/// `range_amounts` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RangeAmountsIn {
    /// Liquidity L.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub liquidity: u128,
    /// Lower edge a, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub lower: u128,
    /// Upper edge b, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub upper: u128,
}

/// `fill_profit` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FillProfitIn {
    /// Merc's side.
    pub side: SideArg,
    /// Lower edge a, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub lower: u128,
    /// Upper edge b, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub upper: u128,
    /// True value V (R or rho), 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub value: u128,
    /// Tokens filled q, base units.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub filled: u128,
    /// Fees c, base units of the underlying.
    #[serde(default)]
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub fees: u128,
}

/// `expected_value` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExpectedValueIn {
    /// Probability p, ppm.
    pub p_ppm: u32,
    /// Profit Π, bps of size.
    pub profit_bps: u16,
    /// Loss L, bps of size.
    pub loss_bps: u16,
    /// Costs C, base units.
    #[serde(default)]
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub costs: u128,
    /// Position size, base units of the underlying.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub size: u128,
}

/// `min_confidence` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MinConfidenceIn {
    /// Profit Π, bps.
    pub profit_bps: u16,
    /// Loss L, bps.
    pub loss_bps: u16,
}

/// `kelly_size` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct KellySizeIn {
    /// Probability p, ppm.
    pub p_ppm: u32,
    /// Profit Π, bps.
    pub profit_bps: u16,
    /// Loss L, bps.
    pub loss_bps: u16,
    /// Cap `f_max`, bps.
    pub cap_bps: u16,
    /// NAV, base units of the underlying.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub nav: u128,
}

/// `calibrate` input. Omit `kappa_ppm` to use κ from the Brier history.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrateIn {
    /// Raw probability, ppm.
    pub p_ppm: u32,
    /// κ in ppm. The tool fills it from history when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kappa_ppm: Option<u32>,
}

/// `ratio_forecast` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RatioForecastIn {
    /// Today's rho, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub rho: u128,
    /// Revenue, USDC base units.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub revenue: u128,
    /// σ, bps.
    pub share_bps: u16,
    /// SAUCE price in USD, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub sauce_price: u128,
    /// xSAUCE supply X, base units.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub supply: u128,
    /// Uncertainty u, bps.
    pub uncertainty_bps: u16,
}

/// `rfq_bound` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RfqBoundIn {
    /// `r_min`, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub r_min: u128,
    /// Margin m, 1e8.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub margin: u128,
}

/// Constant-product reserves, base units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReservesIn {
    /// Token reserve.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub token: u128,
    /// Underlying reserve.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub underlying: u128,
}

/// `simulate_swap` input. The tool fills `reserves` and `fee_bps` from the snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SimulateSwapIn {
    /// Pool EVM address from the snapshot.
    pub pool: String,
    /// Merc's side: `sell` sends tokens in, `buy` sends the underlying in.
    pub side: SideArg,
    /// Input amount, base units.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub amount_in: u128,
    /// Filled by the tool from the snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reserves: Option<ReservesIn>,
    /// Filled by the tool from the snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fee_bps: Option<u16>,
}

/// `exit_loss_bound` input. The tool fills `value` and `slippage_bps` by selling
/// `amount` through the snapshot pool.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExitLossBoundIn {
    /// Pool EVM address from the snapshot.
    pub pool: String,
    /// Position in tokens, base units.
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub amount: u128,
    /// Fees c, base units of the underlying.
    #[serde(default)]
    #[serde(with = "crate::num::dec")]
    #[schemars(with = "crate::num::DecSchema")]
    pub fees: u128,
    /// Position value at spot, base units of the underlying, rounded up. Filled by the tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[serde(with = "crate::num::opt_dec")]
    #[schemars(with = "Option<crate::num::DecSchema>")]
    pub value: Option<u128>,
    /// Exit slippage s, bps, rounded up. Filled by the tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slippage_bps: Option<u16>,
}

/// Input fields each simulate tool fills from the snapshot. A caller may not send them.
pub const RESOLVED_FIELDS: [(&str, [&str; 2]); 2] = [
    ("simulate_swap", ["reserves", "fee_bps"]),
    ("exit_loss_bound", ["value", "slippage_bps"]),
];

/// Fills the snapshot inputs of a simulate tool. Returns `None` for other tools.
///
/// Pure: Guard strips the filled fields from a receipt input and calls this again to check
/// that the receipt matches the snapshot.
///
/// # Errors
/// Returns [`ToolError::BadInput`] when the input already holds a filled field and
/// [`ToolError::MissingContext`] when the pool is not in the snapshot.
pub fn resolve_from_snapshot(
    name: &str,
    input: &Value,
    snapshot: &[Observation],
) -> Result<Option<(Value, Option<Uuid>)>, ToolError> {
    let Some((_, fields)) = RESOLVED_FIELDS.iter().find(|(tool, _)| *tool == name) else {
        return Ok(None);
    };
    if fields.iter().any(|f| input.get(f).is_some()) {
        return Err(ToolError::bad(
            name,
            format!("{} come from the snapshot", fields.join(" and ")),
        ));
    }
    let resolved = if name == "simulate_swap" {
        let mut i: SimulateSwapIn = parse(name, input)?;
        let obs = find_pool(snapshot, &i.pool)?;
        i.reserves = Some(ReservesIn {
            token: obs.pool.reserve_token.get(),
            underlying: obs.pool.reserve_underlying.get(),
        });
        i.fee_bps = Some(obs.pool.fee_bps.get());
        (serde_json::to_value(i)?, Some(obs.id))
    } else {
        let mut i: ExitLossBoundIn = parse(name, input)?;
        let obs = find_pool(snapshot, &i.pool)?;
        let spot = obs.pool.price;
        let swap = simulate_swap(
            obs.pool.reserves(),
            Side::Sell,
            Amount::new(i.amount),
            obs.pool.fee_bps,
        )?;
        i.value = Some(mul_div_up(i.amount, spot.get(), PRICE_SCALE)?);
        i.slippage_bps = Some(slippage_bps(spot, swap.avg_price)?.get());
        (serde_json::to_value(i)?, Some(obs.id))
    };
    Ok(Some(resolved))
}

/// Names of the tools [`run`] computes. Guard re-runs receipts of these tools.
pub const PURE_TOOLS: [&str; 12] = [
    "avg_fill",
    "cap_band",
    "range_amounts",
    "fill_profit",
    "expected_value",
    "min_confidence",
    "kelly_size",
    "calibrate",
    "ratio_forecast",
    "rfq_bound",
    "simulate_swap",
    "exit_loss_bound",
];

/// True when `tool` is a compute or simulate tool that [`run`] can re-run.
#[must_use]
pub fn is_pure(tool: &str) -> bool {
    PURE_TOOLS.contains(&tool)
}

/// Parses `input` as `T`, naming the tool in the error.
pub(crate) fn parse<T: DeserializeOwned>(tool: &str, input: &Value) -> Result<T, ToolError> {
    serde_json::from_value(input.clone()).map_err(|e| ToolError::bad(tool, e))
}

/// A `Bps` from a raw value, naming the tool in the error.
fn bps(tool: &str, raw: u16) -> Result<Bps, ToolError> {
    Bps::new(raw).map_err(|e| ToolError::bad(tool, e))
}

/// A `Prob` from raw ppm, naming the tool in the error.
fn prob(tool: &str, raw: u32) -> Result<Prob, ToolError> {
    Prob::new(raw).map_err(|e| ToolError::bad(tool, e))
}

/// Runs a pure tool on a resolved input and returns its output JSON.
///
/// # Errors
/// Returns [`ToolError::UnknownTool`] for a tool that is not pure,
/// [`ToolError::BadInput`] for a bad or unresolved input, and [`ToolError::Math`] when a
/// formula fails.
#[allow(clippy::too_many_lines, reason = "one flat dispatch arm per tool")]
pub fn run(tool: &str, input: &Value) -> Result<Value, ToolError> {
    let out = match tool {
        "avg_fill" => {
            let i: AvgFillIn = parse(tool, input)?;
            json!({ "avg": nat(avg_fill(Price::new(i.lower), Price::new(i.upper), i.side.into())?.get()) })
        }
        "cap_band" => {
            let i: CapBandIn = parse(tool, input)?;
            let capped = cap_band(
                i.side.into(),
                Price::new(i.lower),
                Price::new(i.upper),
                Price::new(i.pool_price),
            )?;
            // An empty band keeps its edges, so the receipt still shows what was cut.
            let (lower, upper) = capped.unwrap_or((Price::new(i.lower), Price::new(i.upper)));
            json!({ "empty": capped.is_none(), "lower": nat(lower.get()), "upper": nat(upper.get()) })
        }
        "range_amounts" => {
            let i: RangeAmountsIn = parse(tool, input)?;
            {
                let r = range_amounts(i.liquidity, Price::new(i.lower), Price::new(i.upper))?;
                json!({ "token": nat(r.token.get()), "underlying": nat(r.underlying.get()) })
            }
        }
        "fill_profit" => {
            let i: FillProfitIn = parse(tool, input)?;
            {
                let r = fill_profit(
                    i.side.into(),
                    Price::new(i.lower),
                    Price::new(i.upper),
                    Price::new(i.value),
                    Amount::new(i.filled),
                    Amount::new(i.fees),
                )?;
                json!({ "avg": nat(r.avg.get()), "profit": int(r.profit.get()), "pct_bps": r.pct_bps })
            }
        }
        "expected_value" => {
            let i: ExpectedValueIn = parse(tool, input)?;
            let ev = expected_value(
                prob(tool, i.p_ppm)?,
                bps(tool, i.profit_bps)?,
                bps(tool, i.loss_bps)?,
                Amount::new(i.costs),
                Amount::new(i.size),
            )?;
            json!({ "ev": int(ev.get()) })
        }
        "min_confidence" => {
            let i: MinConfidenceIn = parse(tool, input)?;
            json!({ "p_star_ppm": min_confidence(bps(tool, i.profit_bps)?, bps(tool, i.loss_bps)?)? })
        }
        "kelly_size" => {
            let i: KellySizeIn = parse(tool, input)?;
            {
                let r = kelly_size(
                    prob(tool, i.p_ppm)?,
                    bps(tool, i.profit_bps)?,
                    bps(tool, i.loss_bps)?,
                    bps(tool, i.cap_bps)?,
                    Amount::new(i.nav),
                )?;
                json!({ "raw_ppm": r.raw_ppm, "fraction_ppm": r.fraction.get(), "size": nat(r.size.get()) })
            }
        }
        "calibrate" => {
            let i: CalibrateIn = parse(tool, input)?;
            let kappa = i
                .kappa_ppm
                .ok_or_else(|| ToolError::bad(tool, "kappa_ppm is not resolved"))?;
            let used = calibrate(prob(tool, i.p_ppm)?, prob(tool, kappa)?)?;
            json!({ "p_used_ppm": used, "kappa_ppm": kappa })
        }
        "ratio_forecast" => {
            let i: RatioForecastIn = parse(tool, input)?;
            {
                let r = ratio_forecast(
                    Price::new(i.rho),
                    Amount::new(i.revenue),
                    bps(tool, i.share_bps)?,
                    Price::new(i.sauce_price),
                    Amount::new(i.supply),
                    bps(tool, i.uncertainty_bps)?,
                )?;
                json!({ "buyback": nat(r.buyback.get()), "low": nat(r.low.get()), "mid": nat(r.mid.get()), "high": nat(r.high.get()) })
            }
        }
        "rfq_bound" => {
            let i: RfqBoundIn = parse(tool, input)?;
            json!({ "bound": nat(rfq_bound(Price::new(i.r_min), Price::new(i.margin))?.get()) })
        }
        "simulate_swap" => {
            let i: SimulateSwapIn = parse(tool, input)?;
            let (Some(r), Some(fee)) = (i.reserves, i.fee_bps) else {
                return Err(ToolError::bad(tool, "pool reserves are not resolved"));
            };
            {
                let r = simulate_swap(
                    Reserves {
                        token: Amount::new(r.token),
                        underlying: Amount::new(r.underlying),
                    },
                    i.side.into(),
                    Amount::new(i.amount_in),
                    bps(tool, fee)?,
                )?;
                json!({ "amount_out": nat(r.amount_out.get()), "avg_price": nat(r.avg_price.get()), "price_after": nat(r.price_after.get()) })
            }
        }
        "exit_loss_bound" => {
            let i: ExitLossBoundIn = parse(tool, input)?;
            let (Some(value), Some(slip)) = (i.value, i.slippage_bps) else {
                return Err(ToolError::bad(tool, "value and slippage are not resolved"));
            };
            let loss = exit_loss_bound(Amount::new(value), bps(tool, slip)?, Amount::new(i.fees))?;
            json!({ "loss": nat(loss.get()), "value": nat(value), "slippage_bps": slip, "fees": nat(i.fees) })
        }
        other => return Err(ToolError::UnknownTool(other.to_owned())),
    };
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::many_single_char_names)]
mod tests {
    use super::*;

    /// Golden values from docs/TOOLS.md §4 and §5, through the tool layer.
    #[test]
    fn golden_values_through_run() {
        let out = run(
            "fill_profit",
            &json!({"side": "buy", "lower": 127_000_000, "upper": 128_500_000,
                    "value": 130_000_000, "filled": 1_000_000_000_000_u64}),
        )
        .unwrap();
        assert_eq!(out["avg"], "127747799");
        assert_eq!(out["profit"], "22522010000");
        assert_eq!(out["pct_bps"], 176);

        let p = run(
            "min_confidence",
            &json!({"profit_bps": 176, "loss_bps": 500}),
        )
        .unwrap();
        assert_eq!(p["p_star_ppm"], 739_700);

        let c = run(
            "calibrate",
            &json!({"p_ppm": 970_000, "kappa_ppm": 970_000}),
        )
        .unwrap();
        assert_eq!(c["p_used_ppm"], 955_900);

        let b = run(
            "rfq_bound",
            &json!({"r_min": 130_000_000, "margin": 1_000_000}),
        )
        .unwrap();
        assert_eq!(b["bound"], "129000000");

        let s = run(
            "simulate_swap",
            &json!({"pool": "0x1", "side": "sell", "amount_in": 5_000_000_000_000_u64,
                    "reserves": {"token": 100_000_000_000_000_u64, "underlying": 130_000_000_000_000_u64},
                    "fee_bps": 0}),
        )
        .unwrap();
        assert_eq!(s["price_after"], "117913832");

        let l = run(
            "exit_loss_bound",
            &json!({"pool": "0x1", "amount": 1, "value": 1_277_500_000_000_u64, "slippage_bps": 500}),
        )
        .unwrap();
        assert_eq!(l["loss"], "63875000000");
    }

    /// Outputs above `u64::MAX` come out as decimal strings, and inputs accept strings.
    #[test]
    fn large_values_are_decimal_strings() {
        let out = run(
            "range_amounts",
            &json!({"liquidity": "10000000000000000000000", "lower": 127_000_000, "upper": 128_500_000}),
        )
        .unwrap();
        let underlying: u128 = out["underlying"].as_str().unwrap().parse().unwrap();
        assert!(underlying > u128::from(u64::MAX));
        let profit = run(
            "fill_profit",
            &json!({"side": "buy", "lower": "127000000", "upper": "128500000",
                    "value": "130000000", "filled": "100000000000000000000"}),
        )
        .unwrap();
        assert_eq!(profit["profit"], "2252201000000000000");
    }

    /// Issue 75: the cap tool gives the capped edges, and flags an empty band.
    #[test]
    fn cap_band_cuts_a_buy_band_at_the_pool_price() {
        let out = run(
            "cap_band",
            &json!({"side": "buy", "lower": "127000000", "upper": "128500000",
                    "pool_price": "128100000"}),
        )
        .unwrap();
        assert_eq!(out["empty"], false);
        assert_eq!(out["lower"], "127000000");
        assert_eq!(out["upper"], "128100000");
        let out = run(
            "cap_band",
            &json!({"side": "buy", "lower": "127000000", "upper": "128500000",
                    "pool_price": "123500000"}),
        )
        .unwrap();
        assert_eq!(out["empty"], true);
    }

    #[test]
    fn unresolved_and_unknown_inputs_fail() {
        assert!(run("calibrate", &json!({"p_ppm": 970_000})).is_err());
        assert!(
            run(
                "simulate_swap",
                &json!({"pool": "0x1", "side": "sell", "amount_in": 1})
            )
            .is_err()
        );
        assert!(
            run(
                "avg_fill",
                &json!({"side": "buy", "lower": 1, "upper": 2, "x": 1})
            )
            .is_err()
        );
        assert!(matches!(
            run("set_bands", &json!({})),
            Err(ToolError::UnknownTool(_))
        ));
    }
}
