//! Tests for the budget modes (spec: model-steps / Budget).
//!
//! Imports: `merc-models` (budget types).
//! Functions: `daily_budget_follows_the_formula`, `modes_follow_the_budget_left`,
//! `budget_survival_blocks_models`, `parse_usd_is_exact`,
//! `parallel_reserves_cannot_overspend_into_survival`, `a_refused_reserve_books_nothing`,
//! `nav_below_the_floor_starts_wind_down`.
#![allow(clippy::unwrap_used)]

use merc_models::{
    BudgetConfig, BudgetMode, BudgetTracker, ModelSlot, parse_usd_micros, worth_a_strong_call,
};

/// The defaults of `deploy/.env.example`.
fn config() -> BudgetConfig {
    BudgetConfig {
        max_micros_day: 5_000_000,
        floor_micros_day: 500_000,
        alpha_bps: 2_000,
        frugal_below_micros: 2_000_000,
        survival_below_micros: 250_000,
    }
}

#[test]
fn daily_budget_follows_the_formula() {
    let c = config();
    assert_eq!(c.daily_budget(0), 500_000);
    assert_eq!(c.daily_budget(-9_000_000), 500_000);
    // 20% of 10 USD profit is 2 USD, on top of the 0.50 floor.
    assert_eq!(c.daily_budget(10_000_000), 2_500_000);
    // The share rounds down.
    assert_eq!(c.daily_budget(1), 500_000);
    // The ceiling wins.
    assert_eq!(c.daily_budget(1_000_000_000), 5_000_000);
}

#[test]
fn modes_follow_the_budget_left() {
    let c = config();
    // 10 USD profit gives 2.50 USD a day.
    let profit = 10_000_000;
    assert_eq!(c.state(profit, 0, false).mode, BudgetMode::Healthy);
    assert_eq!(c.state(profit, 600_000, false).mode, BudgetMode::Frugal);
    assert_eq!(c.state(profit, 2_300_000, false).mode, BudgetMode::Survival);
    assert_eq!(c.state(profit, 9_000_000, false).left_micros, 0);
    assert_eq!(c.state(profit, 0, true).mode, BudgetMode::WindDown);
    assert_eq!(BudgetMode::Frugal.slot(ModelSlot::Strong), ModelSlot::Cheap);
    assert_eq!(
        BudgetMode::Healthy.slot(ModelSlot::Strong),
        ModelSlot::Strong
    );
    assert!(worth_a_strong_call(30_000, 10_000));
    assert!(!worth_a_strong_call(10_000, 10_000));
}

/// Scenario: Wind-down. WHEN NAV is below the vault's wind-down floor THEN no model may be called.
#[test]
fn nav_below_the_floor_starts_wind_down() {
    let tracker = BudgetTracker::new(config());
    tracker.apply_nav(1_000, 2_000);
    assert_eq!(tracker.state().mode, BudgetMode::WindDown);
    assert!(!tracker.try_reserve(1));
    // NAV recovers: the mode follows the budget again.
    tracker.apply_nav(2_000, 2_000);
    assert_ne!(tracker.state().mode, BudgetMode::WindDown);
    assert!(tracker.state().mode.models_allowed());
    // A floor of zero never starts Wind-down.
    tracker.apply_nav(0, 0);
    assert_ne!(tracker.state().mode, BudgetMode::WindDown);
}

/// Scenario: Survival. WHEN the budget left is below `MODE_SURVIVAL_BELOW_USD` THEN no model
/// may be called (the graph test checks the tick; this checks the gate it reads).
#[test]
fn budget_survival_blocks_models() {
    let tracker = BudgetTracker::new(config());
    assert!(tracker.state().mode.models_allowed() || tracker.state().mode == BudgetMode::Frugal);
    // Floor 0.50 USD, 0.30 spent: 0.20 left is below the 0.25 survival line.
    tracker.record_spend(300_000);
    let state = tracker.state();
    assert_eq!(state.mode, BudgetMode::Survival);
    assert!(!state.mode.models_allowed());
    assert!(!state.can_afford(1));
    // Profit raises the budget and the mode recovers.
    // 4 USD profit gives 1.30 USD a day: 1.00 left is Frugal.
    tracker.set_net_profit_7d(4_000_000);
    assert_eq!(tracker.state().mode, BudgetMode::Frugal);
    tracker.set_net_profit_7d(10_000_000);
    tracker.new_day();
    assert_eq!(tracker.state().mode, BudgetMode::Healthy);
}

#[test]
fn parse_usd_is_exact() {
    assert_eq!(parse_usd_micros("5.00").unwrap(), 5_000_000);
    assert_eq!(parse_usd_micros("0.25").unwrap(), 250_000);
    assert_eq!(parse_usd_micros("0.000001").unwrap(), 1);
    assert_eq!(parse_usd_micros("7").unwrap(), 7_000_000);
    for bad in ["", "-1", "1.0000001", "a", "1.2.3", ".5"] {
        assert!(parse_usd_micros(bad).is_err(), "{bad}");
    }
}

/// Blocker of the post-merge review of PR 28: six parallel 402 challenges all read the same
/// balance and all paid. A reserve checks and books under one lock, so only one passes here.
#[test]
fn parallel_reserves_cannot_overspend_into_survival() {
    let tracker = std::sync::Arc::new(BudgetTracker::new(BudgetConfig {
        max_micros_day: 500_000,
        floor_micros_day: 500_000,
        alpha_bps: 0,
        frugal_below_micros: 400_000,
        survival_below_micros: 250_000,
    }));
    tracker.record_spend(240_000);
    let handles: Vec<_> = (0..6)
        .map(|_| {
            let t = std::sync::Arc::clone(&tracker);
            std::thread::spawn(move || t.try_reserve(50_000))
        })
        .collect();
    let paid = handles
        .into_iter()
        .map(|h| h.join().unwrap())
        .filter(|ok| *ok)
        .count();
    // 260_000 left: one 50_000 payment leaves 210_000, which is Survival. No second payment.
    assert_eq!(paid, 1);
    let state = tracker.state();
    assert_eq!(state.spent_micros, 290_000);
    assert_eq!(state.mode, BudgetMode::Survival);
}

#[test]
fn a_refused_reserve_books_nothing() {
    let tracker = BudgetTracker::new(config());
    // The daily budget is the floor, 500_000.
    assert!(!tracker.try_reserve(500_001));
    assert_eq!(tracker.state().spent_micros, 0);
    assert!(tracker.try_reserve(500_000));
    tracker.set_wind_down(true);
    assert!(!tracker.try_reserve(1));
}
