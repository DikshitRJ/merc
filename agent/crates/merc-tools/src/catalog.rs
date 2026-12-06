//! Every model-visible tool: name, kind, description and parameter schema.
//!
//! Locked tools are not here. They are listed only in [`LOCKED_TOOLS`] so the scope loader can
//! reject them.
//!
//! Imports: `schemars` (schemas of the input types), the input types of each tool module.
//! Exports: [`ToolKind`], [`ToolDef`], [`CATALOG`], [`LOCKED_TOOLS`], [`find`],
//! [`parameters`].

use schemars::schema_for;
use serde_json::Value;

use crate::compute::{
    AvgFillIn, CalibrateIn, CapBandIn, ExitLossBoundIn, ExpectedValueIn, FillProfitIn, KellySizeIn,
    MinConfidenceIn, RangeAmountsIn, RatioForecastIn, RfqBoundIn, SimulateSwapIn,
};
use crate::learn::{BrierIn, MarkoutIn, PnlIn, ProposeLessonIn};
use crate::prove::LeanRequest;
use crate::read::{
    ContractChangesIn, GetPoolIn, NoInput, PlaybookSearchIn, ProtocolFeedIn, ReadFeedItemIn,
    RecentSwapsIn, TokenInfoIn, TraceWalletIn,
};

/// What a tool does, which decides how Guard treats its receipts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolKind {
    /// Live data or stored history. Bound to the snapshot.
    Read,
    /// Pure math. Guard re-runs it.
    Compute,
    /// Pure simulation on the snapshot. Guard re-runs it.
    Simulate,
    /// lean-checker.
    Prove,
    /// Learning tools (P&L, Brier, lessons).
    Learn,
}

/// A tool as models see it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToolDef {
    /// Stable tool name (prompts name tools by it).
    pub name: &'static str,
    /// Kind.
    pub kind: ToolKind,
    /// One-sentence description for the model.
    pub description: &'static str,
}

/// Tools that move money or write HCS. Only `Execute` reaches them (`LockedTools`).
pub const LOCKED_TOOLS: [&str; 7] = [
    "set_bands",
    "pull_buy_side",
    "sign_quote",
    "redeem",
    "mint_at_value",
    "post_hcs",
    "heartbeat",
];

/// Every model-visible tool of docs/TOOLS.md.
pub const CATALOG: &[ToolDef] = &[
    ToolDef {
        name: "get_rates",
        kind: ToolKind::Read,
        description: "Redemption values R and rho from the Observe snapshot (1e8, rounded down).",
    },
    ToolDef {
        name: "get_pool",
        kind: ToolKind::Read,
        description: "Pool price, fee and reserves from the Observe snapshot.",
    },
    ToolDef {
        name: "recent_swaps",
        kind: ToolKind::Read,
        description: "Recent swaps in a pool from the Observe snapshot, newest first.",
    },
    ToolDef {
        name: "trace_wallet",
        kind: ToolKind::Read,
        description: "Age, balance and first-page transactions of an account, following senders up to 3 hops.",
    },
    ToolDef {
        name: "token_info",
        kind: ToolKind::Read,
        description: "Token keys, supply and pause state from the mirror node.",
    },
    ToolDef {
        name: "contract_changes",
        kind: ToolKind::Read,
        description: "Current bytecode hash and admin key of a contract, and whether it changed since the snapshot.",
    },
    ToolDef {
        name: "protocol_feed",
        kind: ToolKind::Read,
        description: "Feed headlines and short summaries since a time. Call read_feed_item for full text.",
    },
    ToolDef {
        name: "read_feed_item",
        kind: ToolKind::Read,
        description: "One page (about 2,000 tokens) of a feed item's full text.",
    },
    ToolDef {
        name: "playbook_search",
        kind: ToolKind::Read,
        description: "Lessons most similar to a query, with their evidence fills.",
    },
    ToolDef {
        name: "query_history",
        kind: ToolKind::Read,
        description: "Stored fills, quotes, RFQs, cards, labels, post-mortems, payments or actions, by typed filters.",
    },
    ToolDef {
        name: "ratio_forecast_inputs",
        kind: ToolKind::Read,
        description: "Inputs for ratio_forecast: revenue so far, sigma, SAUCE price and xSAUCE supply.",
    },
    ToolDef {
        name: "avg_fill",
        kind: ToolKind::Compute,
        description: "Average fill price sqrt(a*b) of a range, rounded against Merc.",
    },
    ToolDef {
        name: "cap_band",
        kind: ToolKind::Compute,
        description: "Caps a band at the pool price: a buy band ends at it, a sell band starts above it. Plan runs it, not the model.",
    },
    ToolDef {
        name: "range_amounts",
        kind: ToolKind::Compute,
        description: "Token and underlying amounts of a range with liquidity L.",
    },
    ToolDef {
        name: "fill_profit",
        kind: ToolKind::Compute,
        description: "Profit of filling q tokens in a band against true value V, minus fees.",
    },
    ToolDef {
        name: "expected_value",
        kind: ToolKind::Compute,
        description: "EV = p*Profit - (1-p)*Loss - Costs, rounded down.",
    },
    ToolDef {
        name: "min_confidence",
        kind: ToolKind::Compute,
        description: "Break-even confidence p* = L / (Profit + L), rounded up.",
    },
    ToolDef {
        name: "kelly_size",
        kind: ToolKind::Compute,
        description: "Half-Kelly fraction capped at f_max, and the size it gives on NAV.",
    },
    ToolDef {
        name: "calibrate",
        kind: ToolKind::Compute,
        description: "Calibrated p_used = 1/2 + kappa*(p - 1/2), with kappa from the Brier history.",
    },
    ToolDef {
        name: "ratio_forecast",
        kind: ToolKind::Compute,
        description: "Tomorrow's xSAUCE ratio as low, mid and high.",
    },
    ToolDef {
        name: "rfq_bound",
        kind: ToolKind::Compute,
        description: "Highest RFQ price: r_min - m.",
    },
    ToolDef {
        name: "simulate_swap",
        kind: ToolKind::Simulate,
        description: "Swap through the snapshot pool: amount out, average price, price after.",
    },
    ToolDef {
        name: "exit_loss_bound",
        kind: ToolKind::Simulate,
        description: "Worst-case exit loss L = value*s + c of a position sold through the snapshot pool.",
    },
    ToolDef {
        name: "backtest",
        kind: ToolKind::Simulate,
        description: "Replay a plan over swap history.",
    },
    ToolDef {
        name: "lean_check",
        kind: ToolKind::Prove,
        description: "Check a card and plan instance with lean-checker; returns pass or the failed hypothesis.",
    },
    ToolDef {
        name: "markout",
        kind: ToolKind::Learn,
        description: "Markout of a fill at a horizon, in bps.",
    },
    ToolDef {
        name: "pnl",
        kind: ToolKind::Learn,
        description: "Realised and open P&L by day, token, side and label.",
    },
    ToolDef {
        name: "brier",
        kind: ToolKind::Learn,
        description: "Brier score and kappa over the last resolved Judge calls.",
    },
    ToolDef {
        name: "propose_lesson",
        kind: ToolKind::Learn,
        description: "Store a lesson; every cited fill must exist and be closed.",
    },
];

/// The catalog entry of `name`.
#[must_use]
pub fn find(name: &str) -> Option<&'static ToolDef> {
    CATALOG.iter().find(|t| t.name == name)
}

/// The JSON schema of the tool's input, or `None` for an unknown name.
#[must_use]
pub fn parameters(name: &str) -> Option<Value> {
    let schema = match name {
        "get_rates" | "ratio_forecast_inputs" | "backtest" => schema_for!(NoInput),
        "get_pool" => schema_for!(GetPoolIn),
        "recent_swaps" => schema_for!(RecentSwapsIn),
        "trace_wallet" => schema_for!(TraceWalletIn),
        "token_info" => schema_for!(TokenInfoIn),
        "contract_changes" => schema_for!(ContractChangesIn),
        "protocol_feed" => schema_for!(ProtocolFeedIn),
        "read_feed_item" => schema_for!(ReadFeedItemIn),
        "playbook_search" => schema_for!(PlaybookSearchIn),
        "query_history" => schema_for!(merc_domain::HistoryQuery),
        "avg_fill" => schema_for!(AvgFillIn),
        "cap_band" => schema_for!(CapBandIn),
        "range_amounts" => schema_for!(RangeAmountsIn),
        "fill_profit" => schema_for!(FillProfitIn),
        "expected_value" => schema_for!(ExpectedValueIn),
        "min_confidence" => schema_for!(MinConfidenceIn),
        "kelly_size" => schema_for!(KellySizeIn),
        "calibrate" => schema_for!(CalibrateIn),
        "ratio_forecast" => schema_for!(RatioForecastIn),
        "rfq_bound" => schema_for!(RfqBoundIn),
        "simulate_swap" => schema_for!(SimulateSwapIn),
        "exit_loss_bound" => schema_for!(ExitLossBoundIn),
        "lean_check" => schema_for!(LeanRequest),
        "markout" => schema_for!(MarkoutIn),
        "pnl" => schema_for!(PnlIn),
        "brier" => schema_for!(BrierIn),
        "propose_lesson" => schema_for!(ProposeLessonIn),
        _ => return None,
    };
    serde_json::to_value(schema).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_schema_and_no_locked_tool_is_listed() {
        for def in CATALOG {
            assert!(parameters(def.name).is_some(), "{}", def.name);
            assert!(!LOCKED_TOOLS.contains(&def.name), "{}", def.name);
        }
        for locked in LOCKED_TOOLS {
            assert!(find(locked).is_none());
            assert!(parameters(locked).is_none());
        }
    }

    #[test]
    fn pure_tools_are_compute_or_simulate() {
        for name in crate::compute::PURE_TOOLS {
            let kind = find(name).unwrap().kind;
            assert!(
                matches!(kind, ToolKind::Compute | ToolKind::Simulate),
                "{name}"
            );
        }
    }
}
