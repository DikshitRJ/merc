//! Money beyond 64 bits must survive `serde_json::Value` in every stored or tool type.
//!
//! `serde_json::Value` holds integers only up to `u64::MAX`, so money above that travels as a
//! decimal string (ADR 0025). Each test round-trips a type through `Value` with such a value.
//!
//! Imports: the domain types, `serde_json`, `chrono`, `uuid`.
//! Functions: one test for each money-carrying type of review issue #50.

use std::collections::BTreeMap;

use chrono::{TimeZone, Utc};
use serde_json::json;
use uuid::Uuid;

use crate::plan::tests::TOOLS_EXAMPLE;
use crate::{
    Amount, Bps, Card, Fill, FillSource, HistoryKind, HistoryQuery, Label, Observation, Plan, Pnl,
    PoolState, Price, Prob, Side, SwapEvent, Token, TokenKeys,
};

/// A value above `u64::MAX`.
const BIG: u128 = 20_000_000_000_000_000_000;

/// Serializes to a `Value` and reads the value back.
fn through_value<T>(value: &T) -> T
where
    T: serde::Serialize + serde::de::DeserializeOwned,
{
    let json = serde_json::to_value(value).expect("serialize to Value");
    serde_json::from_value(json).expect("deserialize from Value")
}

// Review #50: HistoryQuery rejects decimal-string amounts.
#[test]
fn history_query_accepts_decimal_string_amounts() {
    let q: HistoryQuery = serde_json::from_value(json!({
        "kind": "fill",
        "min_amount": "1000000000000",
        "max_amount": "20000000000000000000"
    }))
    .unwrap();
    assert_eq!(q.min_amount, Some(Amount::new(1_000_000_000_000)));
    assert_eq!(q.max_amount, Some(Amount::new(BIG)));
    q.validate().unwrap();
    assert_eq!(through_value(&q), q);
    // Integers up to u64::MAX still work.
    let q: HistoryQuery = serde_json::from_value(json!({"kind": "fill", "min_amount": 5})).unwrap();
    assert_eq!(q.min_amount, Some(Amount::new(5)));
}

// Review #50: Plan and Cited<T> reject decimal-string tool outputs and fail above u64::MAX.
#[test]
fn plan_accepts_decimal_string_citations_and_round_trips_big_values() {
    let text = TOOLS_EXAMPLE.replacen("127000000", "\"127000000\"", 1);
    let plan: Plan = serde_json::from_str(&text).unwrap();
    assert_eq!(plan.bands[0].lower.value, Price::new(127_000_000));

    let mut plan: Plan = serde_json::from_str(TOOLS_EXAMPLE).unwrap();
    plan.bands[0].amount.value = Amount::new(BIG);
    plan.loss_bound.value = Amount::new(u128::MAX);
    assert_eq!(through_value(&plan), plan);
}

#[test]
fn observation_round_trips_big_money() {
    let obs = Observation {
        id: Uuid::nil(),
        tick_id: Uuid::nil(),
        at: Utc.with_ymd_and_hms(2026, 12, 8, 14, 0, 0).unwrap(),
        token: Token::Hbarx,
        rate: Price::new(u128::MAX),
        pool: PoolState {
            address: "0x00000000000000000000000000000000004a3b2c".into(),
            price: Price::new(BIG),
            fee_bps: Bps::new(30).unwrap(),
            reserve_token: Amount::new(BIG),
            reserve_underlying: Amount::new(u128::MAX),
        },
        gap_bps: 0,
        swaps: vec![SwapEvent {
            tx_id: "0.0.1@1.2".into(),
            account: "0.0.2".into(),
            side: Side::Sell,
            amount: Amount::new(BIG),
            price: Price::new(BIG),
            at: Utc.with_ymd_and_hms(2026, 12, 8, 13, 0, 0).unwrap(),
        }],
        keys: TokenKeys::default(),
        code_hashes: BTreeMap::new(),
    };
    assert_eq!(through_value(&obs), obs);
}

#[test]
fn card_round_trips_a_big_minimum_rate() {
    let card = Card {
        id: Uuid::nil(),
        tick_id: Uuid::nil(),
        rfq_id: None,
        judgment_id: None,
        token: Token::Hbarx,
        r_min: Price::new(BIG),
        horizon_h: 24,
        watch: vec![],
        label: Label::ForcedLiquidation,
        p_used: Prob::HALF,
        prompt_hashes: BTreeMap::new(),
        hcs_seq: None,
    };
    assert_eq!(through_value(&card), card);
}

#[test]
fn fill_round_trips_big_amount_price_and_pnl() {
    for pnl in [
        Pnl::new(i128::MIN),
        Pnl::new(-10_000_000_000_000_000_000),
        Pnl::new(i128::MAX),
    ] {
        let fill = Fill {
            id: Uuid::nil(),
            source: FillSource::Band,
            action_id: None,
            quote_id: None,
            token: Token::Hbarx,
            side: Side::Buy,
            amount: Amount::new(BIG),
            avg_price: Price::new(BIG),
            tx_id: "0.0.1@1.2".into(),
            label: None,
            pnl: Some(pnl),
            at: Utc.with_ymd_and_hms(2026, 12, 8, 14, 0, 0).unwrap(),
            closed_at: None,
        };
        assert_eq!(through_value(&fill), fill);
    }
}

#[test]
fn history_kind_is_unchanged() {
    assert_eq!(HistoryQuery::new(HistoryKind::Fill).kind, HistoryKind::Fill);
}
