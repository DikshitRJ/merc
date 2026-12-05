//! Integration tests for `merc-store` against Postgres with pgvector.
//!
//! `sqlx::test` creates a fresh database per test and runs `agent/migrations`. Needs
//! `DATABASE_URL` (docs/TESTING.md §2).

// Fixtures are valid by construction; a failing unwrap is a test failure. JSON literals copy
// docs/TOOLS.md, which prints prices without digit separators.
#![allow(
    clippy::unwrap_used,
    clippy::unreadable_literal,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty
)]

use std::collections::BTreeMap;

use chrono::{DateTime, Duration, TimeZone, Utc};
use merc_domain::{
    ActionCall, ActionStatus, Amount, Bps, Card, ExecutedAction, Fill, FillSource, Hash32,
    HcsEnvelope, HcsMessage, HcsTopic, HistoryKind, HistoryOutcome, HistoryQuery, HistorySort,
    Judgment, Label, Lesson, Markout, Observation, Payment, Plan, Pnl, PoolState, Price, Prob,
    Receipt, ReceiptId, RfqStatus, Side, TickKind, TickOutcome, Token, TokenKeys,
};
use merc_store::{
    EMBEDDING_DIM, FEED_PAGE_CHARS, NewFeedItem, NewPlan, NewQuote, NewRfq, ProofStatus, Store,
    StoreError,
};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use uuid::Uuid;

fn t0() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 8, 14, 0, 0).unwrap()
}

fn observation(tick_id: Uuid, at: DateTime<Utc>, pool_price: u128) -> Observation {
    Observation {
        id: Uuid::now_v7(),
        tick_id,
        at,
        token: Token::Hbarx,
        rate: Price::new(130_000_000),
        pool: PoolState {
            address: "0x00000000000000000000000000000000004a3b2c".into(),
            price: Price::new(pool_price),
            fee_bps: Bps::new(30).unwrap(),
            reserve_token: Amount::new(100_000_000_000_000),
            reserve_underlying: Amount::new(130_000_000_000_000),
        },
        gap_bps: merc_domain::gap_bps(Price::new(130_000_000), Price::new(pool_price)).unwrap(),
        swaps: vec![],
        keys: TokenKeys::default(),
        code_hashes: BTreeMap::new(),
    }
}

fn fill(token: Token, side: Side, amount: u128, at: DateTime<Utc>) -> Fill {
    Fill {
        id: Uuid::now_v7(),
        source: FillSource::Band,
        action_id: None,
        quote_id: None,
        token,
        side,
        amount: Amount::new(amount),
        avg_price: Price::new(127_747_799),
        tx_id: format!("0.0.1@{}", Uuid::now_v7()),
        label: Some(Label::ForcedLiquidation),
        pnl: None,
        at,
        closed_at: None,
    }
}

fn unit_vector(hot: usize) -> Vec<f32> {
    let mut v = vec![0.0_f32; EMBEDDING_DIM];
    v[hot] = 1.0;
    v
}

#[sqlx::test(migrations = "../../migrations")]
async fn quiet_tick_records_no_action(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    assert_eq!(store.tick(tick).await.unwrap().outcome, TickOutcome::Open);

    store.end_tick(tick, TickOutcome::Quiet).await.unwrap();
    let row = store.tick(tick).await.unwrap();
    assert_eq!(row.outcome, TickOutcome::Quiet);
    assert!(row.ended_at.is_some());
    assert!(store.actions_for_tick(tick).await.unwrap().is_empty());
    assert!(matches!(
        store.end_tick(Uuid::now_v7(), TickOutcome::Quiet).await,
        Err(StoreError::NotFound(_))
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn observations_and_receipts_round_trip(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    let obs = observation(tick, t0(), 123_500_000);
    store.insert_observation(&obs).await.unwrap();
    assert_eq!(store.observation(obs.id).await.unwrap(), obs);

    // Review #51: the snapshot JSON must hold u128 above 64 bits.
    let mut huge = observation(tick, t0() - Duration::hours(1), 123_500_000);
    huge.rate = Price::new(u128::MAX);
    huge.pool.reserve_underlying = Amount::new(u128::from(u64::MAX) + 1);
    store.insert_observation(&huge).await.unwrap();
    assert_eq!(store.observation(huge.id).await.unwrap(), huge);
    assert_eq!(
        store.latest_observation(Token::Hbarx).await.unwrap(),
        Some(obs.clone())
    );
    let (at, price) = store
        .pool_price_at_or_after(Token::Hbarx, t0() - Duration::minutes(1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((at, price), (t0(), Price::new(123_500_000)));

    let receipt = Receipt {
        id: ReceiptId::nth(1),
        receipt: Uuid::now_v7(),
        tick_id: tick,
        tool: "avg_fill".into(),
        input: serde_json::json!({"side": "buy", "lower": 127_000_000, "upper": 128_500_000}),
        output: serde_json::json!({"avg": 127_747_799}),
        snapshot: Some(obs.id),
        hash: Hash32([9; 32]),
        at: t0(),
    };
    store.insert_receipt(&receipt).await.unwrap();
    assert_eq!(
        store.receipts_for_tick(tick).await.unwrap(),
        vec![receipt.clone()]
    );

    let mut dup = receipt;
    dup.receipt = Uuid::now_v7();
    assert!(
        store.insert_receipt(&dup).await.is_err(),
        "short id is unique per session"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn actions_are_idempotent(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    let action = ExecutedAction {
        id: Uuid::now_v7(),
        tick_id: tick,
        plan_id: None,
        step: "execute".into(),
        call: ActionCall::SetBands,
        tx_id: None,
        status: ActionStatus::Pending,
    };
    assert!(store.record_action(&action).await.unwrap());
    let again = ExecutedAction {
        id: Uuid::now_v7(),
        ..action.clone()
    };
    assert!(
        !store.record_action(&again).await.unwrap(),
        "same session, step and call"
    );

    store
        .update_action(action.id, ActionStatus::Confirmed, Some("0xabc"))
        .await
        .unwrap();
    let stored = store
        .action_for(tick, "execute", ActionCall::SetBands)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.status, ActionStatus::Confirmed);
    assert_eq!(stored.tx_id.as_deref(), Some("0xabc"));
    assert_eq!(store.actions_for_tick(tick).await.unwrap().len(), 1);
}

#[sqlx::test(migrations = "../../migrations")]
async fn cards_plans_and_judgments_round_trip(pool: PgPool) {
    let store = Store::from_pool(pool);
    let tick = store.start_tick(TickKind::Tick).await.unwrap();
    let judgment = Judgment {
        id: Uuid::now_v7(),
        tick_id: tick,
        label: Label::ForcedLiquidation,
        label_probs: [(Label::ForcedLiquidation, Prob::new(900_000).unwrap())].into(),
        p_raw: Prob::new(970_000).unwrap(),
        p_used: Prob::new(955_900).unwrap(),
        second_look: false,
    };
    store.insert_judgment(&judgment).await.unwrap();
    store.resolve_judgment(judgment.id, true).await.unwrap();
    let history = store.resolved_history(50).await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].p, Prob::new(970_000).unwrap());
    assert!(history[0].held);

    let card = Card {
        id: Uuid::now_v7(),
        tick_id: tick,
        rfq_id: None,
        judgment_id: Some(judgment.id),
        token: Token::Hbarx,
        r_min: Price::new(130_000_000),
        horizon_h: 30,
        watch: vec!["stader".into()],
        label: Label::ForcedLiquidation,
        p_used: Prob::new(955_900).unwrap(),
        prompt_hashes: [("plan".to_owned(), "ab".to_owned())].into(),
        hcs_seq: None,
    };
    store.insert_card(&card).await.unwrap();
    store.set_card_hcs_seq(card.id, 42).await.unwrap();
    let stored = store.card(card.id).await.unwrap();
    assert_eq!(
        stored,
        Card {
            hcs_seq: Some(42),
            ..card.clone()
        }
    );

    let plan: Plan = serde_json::from_value(serde_json::json!({
        "token": "HBARX", "pool": "0x00000000000000000000000000000000004a3b2c",
        "bands": [{ "side": "buy", "lower": {"value": 127000000, "receipt": "t8"},
                    "upper": {"value": 128500000, "receipt": "t8"},
                    "amount": {"value": "20000000000000000000", "receipt": "t11"} }],
        "expected_profit": {"value": 22522010000_u64, "receipt": "t8"},
        "loss_bound": {"value": 63875000000_u64, "receipt": "t9"},
        "exit_route": "redeem"
    }))
    .unwrap();
    let plan_id = store
        .insert_plan(&NewPlan {
            card_id: card.id,
            tick_id: tick,
            plan: plan.clone(),
            attempt: 1,
        })
        .await
        .unwrap();
    store
        .set_plan_proof(plan_id, ProofStatus::Pass, Some(Hash32([1; 32])))
        .await
        .unwrap();
    let row = store.plan(plan_id).await.unwrap();
    assert_eq!(row.plan, plan);
    assert_eq!(row.proof_status, ProofStatus::Pass);
    assert_eq!(row.proof_hash, Some(Hash32([1; 32])));
}

#[sqlx::test(migrations = "../../migrations")]
async fn money_is_exact_and_quotes_respect_the_bound(pool: PgPool) {
    let store = Store::from_pool(pool);
    let mut big = fill(Token::Hbarx, Side::Buy, u128::MAX, t0());
    big.pnl = Some(Pnl::new(-22_522_010_000));
    big.closed_at = Some(t0());
    store.insert_fill(&big).await.unwrap();
    assert_eq!(store.fill(big.id).await.unwrap(), big);

    store
        .insert_markout(&Markout {
            fill_id: big.id,
            horizon_s: 300,
            markout_bps: -12,
        })
        .await
        .unwrap();
    assert_eq!(store.markouts(big.id).await.unwrap()[0].markout_bps, -12);

    let rfq = store
        .insert_rfq(&NewRfq {
            tick_id: None,
            counterparty: "seller-agent".into(),
            token: Token::Hbarx,
            amount: Amount::new(2_500_000_000_000),
        })
        .await
        .unwrap();
    store
        .append_rfq_message(rfq, &serde_json::json!({"from": "seller", "text": "1.27?"}))
        .await
        .unwrap();
    let quote = NewQuote {
        rfq_id: rfq,
        price: Price::new(128_000_000),
        bound: Price::new(129_000_000),
        nonce: 77,
        expiry: t0(),
        signature: vec![1, 2, 3],
        proof_hash: Hash32([2; 32]),
    };
    store.insert_quote(&quote).await.unwrap();
    assert!(store.nonce_used(77).await.unwrap());
    assert!(!store.nonce_used(78).await.unwrap());
    let above = NewQuote {
        nonce: 78,
        price: Price::new(129_000_001),
        ..quote.clone()
    };
    assert!(
        store.insert_quote(&above).await.is_err(),
        "price above bound"
    );
    assert!(store.insert_quote(&quote).await.is_err(), "nonce reuse");
}

#[sqlx::test(migrations = "../../migrations")]
async fn lessons_need_closed_fills_and_are_searchable(pool: PgPool) {
    let store = Store::from_pool(pool);
    let open = fill(Token::Hbarx, Side::Buy, 1_000, t0());
    store.insert_fill(&open).await.unwrap();
    let lesson = Lesson {
        id: Uuid::now_v7(),
        text: "Forced sellers near month end recover within a day.".into(),
        evidence_fills: vec![open.id],
        hcs_seq: None,
    };
    let err = store.insert_lesson(&lesson, Some(&unit_vector(0))).await;
    assert!(matches!(err, Err(StoreError::BadEvidence(_))));
    let ghost = Lesson {
        evidence_fills: vec![Uuid::now_v7()],
        ..lesson.clone()
    };
    assert!(matches!(
        store.insert_lesson(&ghost, None).await,
        Err(StoreError::BadEvidence(_))
    ));

    store
        .close_fill(open.id, Pnl::new(500), t0())
        .await
        .unwrap();
    store
        .insert_lesson(&lesson, Some(&unit_vector(0)))
        .await
        .unwrap();
    let other = Lesson {
        id: Uuid::now_v7(),
        text: "other".into(),
        ..lesson.clone()
    };
    store
        .insert_lesson(&other, Some(&unit_vector(1)))
        .await
        .unwrap();

    let hits = store.playbook_search(&unit_vector(0), 5).await.unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].lesson.id, lesson.id);
    assert_eq!(hits[0].similarity_ppm, 1_000_000);
    assert_eq!(hits[1].similarity_ppm, 0);
    assert!(matches!(
        store.playbook_search(&[1.0, 2.0], 5).await,
        Err(StoreError::BadEmbedding { .. })
    ));
}

#[sqlx::test(migrations = "../../migrations")]
async fn query_history_filters_sorts_and_pages(pool: PgPool) {
    let store = Store::from_pool(pool);
    for (i, pnl) in [(0_i64, 300_i128), (1, -50), (2, 900)] {
        let mut f = fill(Token::Hbarx, Side::Buy, 1_000, t0() + Duration::hours(i));
        f.pnl = Some(Pnl::new(pnl));
        f.closed_at = Some(t0() + Duration::days(1));
        store.insert_fill(&f).await.unwrap();
    }
    store
        .insert_fill(&fill(Token::Xsauce, Side::Sell, 5, t0()))
        .await
        .unwrap();

    let mut q = HistoryQuery::new(HistoryKind::Fill);
    q.token = Some(Token::Hbarx);
    q.outcome = Some(HistoryOutcome::Profit);
    q.sort = HistorySort::PnlDesc;
    let page = store.query_history(&q).await.unwrap();
    let pnls: Vec<&str> = page
        .rows
        .iter()
        .map(|r| r["pnl"].as_str().unwrap())
        .collect();
    assert_eq!(pnls, ["900", "300"]);

    q.limit = 1;
    q.page = 1;
    let second = store.query_history(&q).await.unwrap();
    assert_eq!(second.rows.len(), 1);
    assert_eq!(second.rows[0]["pnl"], "300");

    let mut open = HistoryQuery::new(HistoryKind::Fill);
    open.outcome = Some(HistoryOutcome::Open);
    let rows = store.query_history(&open).await.unwrap().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["token"], "xSAUCE");
    assert_eq!(rows[0]["amount"], "5");

    for kind in [
        HistoryKind::Quote,
        HistoryKind::Rfq,
        HistoryKind::Card,
        HistoryKind::Label,
        HistoryKind::PostMortem,
        HistoryKind::Payment,
        HistoryKind::Action,
    ] {
        let page = store.query_history(&HistoryQuery::new(kind)).await.unwrap();
        assert!(page.rows.is_empty(), "{kind:?}");
    }

    let mut bad = HistoryQuery::new(HistoryKind::Payment);
    bad.side = Some(Side::Buy);
    assert!(matches!(
        store.query_history(&bad).await,
        Err(StoreError::Domain(_))
    ));
    let mut big = HistoryQuery::new(HistoryKind::Fill);
    big.limit = 51;
    assert!(store.query_history(&big).await.is_err());

    let summary = store
        .pnl_summary(None, None, Some(Token::Hbarx))
        .await
        .unwrap();
    assert_eq!(summary.len(), 1);
    assert_eq!(summary[0].realized, Pnl::new(1_150));
}

fn payment(kind: &str, usd_micros: u64, at: DateTime<Utc>) -> Payment {
    Payment {
        id: Uuid::now_v7(),
        tick_id: None,
        kind: kind.into(),
        model: "test".into(),
        usd_micros,
        base_tx: None,
        at,
    }
}

// Review #51: a wallet top-up is not AI spend.
#[sqlx::test(migrations = "../../migrations")]
async fn spent_since_ignores_wallet_top_ups(pool: PgPool) {
    let store = Store::from_pool(pool);
    let midnight = t0() - Duration::hours(14);
    store
        .insert_payment(&payment("llm", 1_500, t0()))
        .await
        .unwrap();
    store
        .insert_payment(&payment("data", 500, t0()))
        .await
        .unwrap();
    store
        .insert_payment(&payment("topup", 50_000_000, t0()))
        .await
        .unwrap();
    store
        .insert_payment(&payment("llm", 9_000, midnight - Duration::hours(1)))
        .await
        .unwrap();
    assert_eq!(store.spent_since(midnight).await.unwrap(), 2_000);
}

// Review #51: days are UTC days whatever the session time zone is.
#[sqlx::test(migrations = "../../migrations")]
async fn pnl_summary_buckets_by_utc_day_in_any_session_time_zone(pool: PgPool) {
    let options = pool.connect_options().as_ref().clone();
    let zoned = PgPoolOptions::new()
        .max_connections(1)
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("set time zone 'Asia/Kolkata'")
                    .execute(conn)
                    .await?;
                Ok(())
            })
        })
        .connect_with(options)
        .await
        .unwrap();
    let store = Store::from_pool(zoned);
    // 02:00 UTC on 8 December is still 7 December in New York and 07:30 on 8 December in
    // Kolkata. 20:00 UTC on 7 December is 01:30 on 8 December in Kolkata.
    let early = Utc.with_ymd_and_hms(2026, 12, 8, 2, 0, 0).unwrap();
    let late = Utc.with_ymd_and_hms(2026, 12, 7, 20, 0, 0).unwrap();
    for at in [early, late] {
        store
            .insert_fill(&fill(Token::Hbarx, Side::Buy, 5, at))
            .await
            .unwrap();
    }
    let rows = store.pnl_summary(None, None, None).await.unwrap();
    let days: Vec<_> = rows.iter().map(|r| r.day).collect();
    assert_eq!(
        days,
        vec![
            Utc.with_ymd_and_hms(2026, 12, 8, 0, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 7, 0, 0, 0).unwrap()
        ]
    );
}

// Review #51: a P&L row must serialize even when the sum leaves the 64-bit range.
#[sqlx::test(migrations = "../../migrations")]
async fn pnl_rows_serialize_beyond_64_bits(pool: PgPool) {
    let store = Store::from_pool(pool);
    let mut f = fill(Token::Hbarx, Side::Buy, 5, t0());
    f.pnl = Some(Pnl::new(-10_000_000_000_000_000_000));
    f.closed_at = Some(t0());
    store.insert_fill(&f).await.unwrap();
    let rows = store.pnl_summary(None, None, None).await.unwrap();
    let json = serde_json::to_value(&rows).unwrap();
    assert_eq!(json[0]["realized"], "-10000000000000000000");
}

// Review #51: the quote lookups need indexes on the RFQ and on time.
#[sqlx::test(migrations = "../../migrations")]
async fn quotes_have_lookup_indexes(pool: PgPool) {
    let names: Vec<String> =
        sqlx::query_scalar("select indexname::text from pg_indexes where tablename = 'quotes'")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert!(names.contains(&"quotes_rfq_idx".to_owned()), "{names:?}");
    assert!(
        names.contains(&"quotes_created_idx".to_owned()),
        "{names:?}"
    );
}

#[sqlx::test(migrations = "../../migrations")]
async fn feeds_page_and_hcs_mirror(pool: PgPool) {
    let store = Store::from_pool(pool);
    store
        .upsert_feed("stader-blog", "rss", true, &serde_json::json!({}))
        .await
        .unwrap();
    let body = "x".repeat(FEED_PAGE_CHARS + 10);
    let item = NewFeedItem {
        feed_id: "stader-blog".into(),
        url: "https://example.org/a".into(),
        title: "Stader update".into(),
        body,
        summary: "Short summary".into(),
        tags: vec!["hbarx".into()],
        published_at: t0(),
        embedding: None,
    };
    let id = store.upsert_feed_item(&item).await.unwrap();
    assert_eq!(
        store.upsert_feed_item(&item).await.unwrap(),
        id,
        "same url updates"
    );

    let heads = store
        .feed_headlines(None, &["hbarx".to_owned()], t0() - Duration::days(1), 10)
        .await
        .unwrap();
    assert_eq!(heads.len(), 1);
    assert!(
        store
            .feed_headlines(None, &["sauce".to_owned()], t0() - Duration::days(1), 10)
            .await
            .unwrap()
            .is_empty()
    );
    let page = store.feed_item_page(id, 1).await.unwrap();
    assert_eq!((page.pages, page.text.len()), (2, 10));
    assert!(store.feed_item_page(id, 2).await.is_err());

    let msg = HcsMessage {
        stream: HcsTopic::Decisions,
        topic: "0.0.5005".into(),
        seq: 7,
        consensus_at: t0(),
        body: HcsEnvelope {
            schema: "merc.card.v1".into(),
            ts: t0(),
            body: serde_json::json!({"card": "x"}),
        },
    };
    store.insert_hcs_message(&msg).await.unwrap();
    store.insert_hcs_message(&msg).await.unwrap();
    assert_eq!(
        store.hcs_messages(HcsTopic::Decisions, 10).await.unwrap(),
        vec![msg]
    );
}

/// An RFQ is read back with its transcript, the open RFQ of a seller is found, and the daily
/// size of a seller adds up.
#[sqlx::test(migrations = "../../migrations")]
async fn rfq_rows_open_sessions_and_daily_size(pool: PgPool) {
    let store = Store::from_pool(pool);
    let seller = "0x00000000000000000000000000000000000a11ce";
    let tick = store.start_tick(TickKind::Rfq).await.unwrap();
    let id = store
        .insert_rfq(&NewRfq {
            tick_id: Some(tick),
            counterparty: seller.into(),
            token: Token::Hbarx,
            amount: Amount::new(2_500_000_000_000),
        })
        .await
        .unwrap();
    store
        .append_rfq_message(id, &serde_json::json!({"from": "seller", "text": "hello"}))
        .await
        .unwrap();
    let row = store.rfq(id).await.unwrap();
    assert_eq!(row.tick_id, Some(tick));
    assert_eq!(row.token, Token::Hbarx);
    assert_eq!(row.amount, Amount::new(2_500_000_000_000));
    // A new RFQ is stored as "open". It reads as an offer, the first state a seller sees.
    assert_eq!(row.status, RfqStatus::Offer);
    assert_eq!(row.transcript.as_array().unwrap().len(), 1);
    assert!(matches!(
        store.rfq(Uuid::now_v7()).await,
        Err(StoreError::NotFound("rfq"))
    ));

    let recent = Utc::now() - Duration::minutes(10);
    assert_eq!(store.open_rfq_of(seller, recent).await.unwrap(), Some(id));
    assert_eq!(
        store
            .open_rfq_of(seller, Utc::now() + Duration::minutes(1))
            .await
            .unwrap(),
        None,
        "an old RFQ no longer blocks the seller"
    );
    assert_eq!(store.open_rfq_of("0xother", recent).await.unwrap(), None);
    store.set_rfq_status(id, RfqStatus::Declined).await.unwrap();
    assert_eq!(store.open_rfq_of(seller, recent).await.unwrap(), None);

    let again = store
        .insert_rfq(&NewRfq {
            tick_id: None,
            counterparty: seller.into(),
            token: Token::Hbarx,
            amount: Amount::new(100),
        })
        .await
        .unwrap();
    store.set_rfq_status(again, RfqStatus::Quote).await.unwrap();
    // A declined RFQ does not count against the daily size.
    assert_eq!(
        store
            .rfq_size_since(seller, Token::Hbarx, recent)
            .await
            .unwrap(),
        Amount::new(100)
    );
    assert_eq!(
        store
            .rfq_size_since(seller, Token::Xsauce, recent)
            .await
            .unwrap(),
        Amount::ZERO
    );
}

/// Quote nonces never repeat and never go below the floor. A stored quote is read back.
#[sqlx::test(migrations = "../../migrations")]
async fn quote_nonces_grow_and_quotes_are_read_back(pool: PgPool) {
    let store = Store::from_pool(pool);
    assert_eq!(store.next_quote_nonce(0).await.unwrap(), 1);
    assert_eq!(store.next_quote_nonce(500).await.unwrap(), 500);
    let rfq = store
        .insert_rfq(&NewRfq {
            tick_id: None,
            counterparty: "0xa".into(),
            token: Token::Hbarx,
            amount: Amount::new(10),
        })
        .await
        .unwrap();
    assert_eq!(store.quote_for_rfq(rfq).await.unwrap(), None);
    let quote = NewQuote {
        rfq_id: rfq,
        price: Price::new(128_000_000),
        bound: Price::new(129_000_000),
        nonce: 500,
        expiry: t0(),
        signature: vec![7; 65],
        proof_hash: Hash32([9; 32]),
    };
    store.insert_quote(&quote).await.unwrap();
    assert_eq!(store.next_quote_nonce(0).await.unwrap(), 501);
    assert_eq!(store.next_quote_nonce(900).await.unwrap(), 900);
    let row = store.quote_for_rfq(rfq).await.unwrap().unwrap();
    assert_eq!(row.price, quote.price);
    assert_eq!(row.bound, quote.bound);
    assert_eq!(row.nonce, 500);
    assert_eq!(row.expiry, t0());
    assert_eq!(row.signature, vec![7; 65]);
    assert_eq!(row.proof_hash, Hash32([9; 32]));
}

/// The inventory lock is one lock for every handle: a second taker waits for the first.
#[sqlx::test(migrations = "../../migrations")]
async fn inventory_lock_is_exclusive(pool: PgPool) {
    let store = Store::from_pool(pool.clone());
    let first = store.lock_inventory().await.unwrap();

    // The same handle waits in process, another handle on the same database waits in Postgres.
    let same = store.clone();
    let other = Store::from_pool(pool);
    let waiters = [
        tokio::spawn(async move { same.lock_inventory().await.unwrap().release().await }),
        tokio::spawn(async move { other.lock_inventory().await.unwrap().release().await }),
    ];
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(waiters.iter().all(|w| !w.is_finished()));

    first.release().await.unwrap();
    for waiter in waiters {
        tokio::time::timeout(std::time::Duration::from_secs(5), waiter)
            .await
            .expect("the lock is free again")
            .unwrap()
            .unwrap();
    }
}
