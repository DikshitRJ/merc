//! The AI budget and the budget modes (docs/MODELS.md section 8, docs/ARCHITECTURE.md section 7).
//!
//! All money here is an integer count of micro-USD (1e-6 USD), the unit of the `payments` table
//! and of USDC. There are no floats. A [`BudgetTracker`] is shared by the x402 client, which
//! books every payment, and by the graph, which reads the mode before it calls a model.
//!
//! Imports: [`crate::ModelSlot`], [`crate::ModelError`].
//! Exports: [`BudgetConfig`], [`BudgetMode`], [`BudgetState`], [`BudgetTracker`],
//! [`parse_usd_micros`], [`worth_a_strong_call`].

use std::sync::{Mutex, PoisonError};

use crate::{ModelError, ModelSlot};

/// Micro-USD in one USD.
const MICROS_PER_USD: u64 = 1_000_000;

/// Basis points in one whole.
const BPS: u128 = 10_000;

/// How much Merc may spend on models, and when it gets frugal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetConfig {
    /// Hard daily ceiling, `B_max` (`BUDGET_MAX_USD_DAY`), micro-USD.
    pub max_micros_day: u64,
    /// Daily floor, `B_floor` (`BUDGET_FLOOR_USD_DAY`), micro-USD.
    pub floor_micros_day: u64,
    /// Share of the 7-day net profit added to the floor, alpha (`BUDGET_ALPHA_BPS`).
    pub alpha_bps: u32,
    /// Below this budget left, Frugal starts (`MODE_FRUGAL_BELOW_USD`), micro-USD.
    pub frugal_below_micros: u64,
    /// Below this budget left, Survival starts (`MODE_SURVIVAL_BELOW_USD`), micro-USD.
    pub survival_below_micros: u64,
}

/// What the agent may do with models right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetMode {
    /// Full pipeline, strong LLM where a step asks for it.
    Healthy,
    /// The cheap LLM replaces the strong one in Investigate and Plan.
    Frugal,
    /// No model call at all. Safety jobs still run.
    Survival,
    /// NAV is below the wind-down floor. No models, sell side only.
    WindDown,
}

impl BudgetMode {
    /// True when a step may call any model.
    #[must_use]
    pub fn models_allowed(self) -> bool {
        matches!(self, Self::Healthy | Self::Frugal)
    }

    /// The model slot a step gets: Frugal turns a strong request into the cheap slot.
    #[must_use]
    pub fn slot(self, wanted: ModelSlot) -> ModelSlot {
        match self {
            Self::Frugal => ModelSlot::Cheap,
            _ => wanted,
        }
    }

    /// Lower-case name for logs, cards and the ops topic.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Healthy => "healthy",
            Self::Frugal => "frugal",
            Self::Survival => "survival",
            Self::WindDown => "wind_down",
        }
    }
}

/// A snapshot of the budget (the `budget` field of the session state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetState {
    /// The mode.
    pub mode: BudgetMode,
    /// Today's budget `B_t`, micro-USD.
    pub daily_micros: u64,
    /// Spent today, micro-USD.
    pub spent_micros: u64,
    /// Left today (zero when overspent), micro-USD.
    pub left_micros: u64,
}

impl BudgetState {
    /// True when a call that costs about `cost_micros` still fits in what is left.
    #[must_use]
    pub fn can_afford(&self, cost_micros: u64) -> bool {
        self.mode.models_allowed() && cost_micros <= self.left_micros
    }
}

impl BudgetConfig {
    /// Today's budget: `min(max, floor + alpha x 7-day net profit)`, in micro-USD.
    ///
    /// A loss or zero profit gives the floor. The profit share rounds down, so the budget never
    /// exceeds the formula. The floor itself is capped by the ceiling.
    #[must_use]
    pub fn daily_budget(&self, net_profit_7d_micros: i64) -> u64 {
        let profit = u128::try_from(net_profit_7d_micros).unwrap_or(0);
        let share = profit
            .saturating_mul(u128::from(self.alpha_bps))
            .checked_div(BPS)
            .unwrap_or(0);
        let total = u128::from(self.floor_micros_day).saturating_add(share);
        let capped = total.min(u128::from(self.max_micros_day));
        u64::try_from(capped).unwrap_or(self.max_micros_day)
    }

    /// The mode and the numbers behind it.
    #[must_use]
    pub fn state(
        &self,
        net_profit_7d_micros: i64,
        spent_micros: u64,
        wind_down: bool,
    ) -> BudgetState {
        let daily_micros = self.daily_budget(net_profit_7d_micros);
        let left_micros = daily_micros.saturating_sub(spent_micros);
        let mode = if wind_down {
            BudgetMode::WindDown
        } else if left_micros < self.survival_below_micros {
            BudgetMode::Survival
        } else if left_micros < self.frugal_below_micros {
            BudgetMode::Frugal
        } else {
            BudgetMode::Healthy
        };
        BudgetState {
            mode,
            daily_micros,
            spent_micros,
            left_micros,
        }
    }
}

/// Only think when it pays: a strong call is worth it when the decision's expected value is
/// larger than the call cost. Both in micro-USD.
#[must_use]
pub fn worth_a_strong_call(expected_value_micros: u64, call_cost_micros: u64) -> bool {
    expected_value_micros > call_cost_micros
}

/// Parses a decimal USD amount (`"0.25"`, `"5"`) into micro-USD without floats.
///
/// # Errors
/// [`ModelError::Decode`] for text that is not a non-negative decimal with at most 6 digits
/// after the point.
pub fn parse_usd_micros(text: &str) -> Result<u64, ModelError> {
    let bad = || ModelError::Decode(format!("not a USD amount: {text:?}"));
    let (whole, frac) = text.trim().split_once('.').unwrap_or((text.trim(), ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(frac) || frac.len() > 6 {
        return Err(bad());
    }
    let whole: u64 = whole.parse().map_err(|_| bad())?;
    let frac_micros: u64 = if frac.is_empty() {
        0
    } else {
        let padded = format!("{frac:0<6}");
        padded.parse().map_err(|_| bad())?
    };
    whole
        .checked_mul(MICROS_PER_USD)
        .and_then(|w| w.checked_add(frac_micros))
        .ok_or_else(bad)
}

#[derive(Debug, Default)]
struct Inner {
    net_profit_7d_micros: i64,
    spent_micros: u64,
    wind_down: bool,
}

/// Today's spending, shared between the x402 client and the graph.
#[derive(Debug)]
pub struct BudgetTracker {
    config: BudgetConfig,
    inner: Mutex<Inner>,
}

impl BudgetTracker {
    /// A tracker with nothing spent and no profit.
    #[must_use]
    pub fn new(config: BudgetConfig) -> Self {
        Self {
            config,
            inner: Mutex::new(Inner::default()),
        }
    }

    /// The current state.
    #[must_use]
    pub fn state(&self) -> BudgetState {
        let inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        self.config.state(
            inner.net_profit_7d_micros,
            inner.spent_micros,
            inner.wind_down,
        )
    }

    /// Checks that a call costing `micros` fits and books it in one step, under one lock.
    ///
    /// Returns false, and books nothing, when the mode forbids models or `micros` is more than
    /// what is left. Use this instead of `state` followed by `record_spend`: two callers can
    /// otherwise both read the same balance and both pay.
    #[must_use]
    pub fn try_reserve(&self, micros: u64) -> bool {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        let state = self.config.state(
            inner.net_profit_7d_micros,
            inner.spent_micros,
            inner.wind_down,
        );
        if !state.can_afford(micros) {
            return false;
        }
        inner.spent_micros = inner.spent_micros.saturating_add(micros);
        true
    }

    /// Books a payment of `micros` against today.
    pub fn record_spend(&self, micros: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(PoisonError::into_inner);
        inner.spent_micros = inner.spent_micros.saturating_add(micros);
    }

    /// Sets the 7-day net profit that feeds `B_t` (the daily job calls this).
    pub fn set_net_profit_7d(&self, micros: i64) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .net_profit_7d_micros = micros;
    }

    /// Starts a new day: spending goes back to zero.
    pub fn new_day(&self) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .spent_micros = 0;
    }

    /// Turns Wind-down on or off (NAV against the vault's wind-down floor).
    pub fn set_wind_down(&self, on: bool) {
        self.inner
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .wind_down = on;
    }

    /// Sets Wind-down from the vault's NAV: on when `nav` is below `wind_down_floor`, off
    /// otherwise. Both are tinybars. The graph calls this on every tick. A floor of zero never
    /// starts Wind-down.
    pub fn apply_nav(&self, nav: u128, wind_down_floor: u128) {
        self.set_wind_down(nav < wind_down_floor);
    }
}
