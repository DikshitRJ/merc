# Review of `agent/crates/merc-store` and `agent/migrations`

### [major] `spent_since` counts wallet top-ups (`kind = 'topup'`) as AI spend
- Where: agent/crates/merc-store/src/learn.rs:250
- What is wrong: `agent/migrations/0017_payments.sql:5` allows `kind in ('llm', 'decision', 'embedding', 'data', 'topup')`, and `merc-models/src/x402.rs:55` maps Base wallet top-ups (`PaymentKind::TopUp`) to `"topup"`. `Store::spent_since` runs `select coalesce(sum(usd_micros), 0)::bigint as "total!" from payments where at >= $1` without excluding `kind = 'topup'`. `sync_budget` (`agent/crates/merc/src/runner.rs:212-220`) feeds `spent_since(midnight)` into `budget.record_spend(...)`, so wallet top-ups are treated as AI budget spent.
- Failing case: Inserting a `Payment { kind: "topup".into(), usd_micros: 50_000_000, ... }` ($50 Base USDC top-up) at `t >= midnight` causes `store.spent_since(midnight)` to include `50_000_000` in today's AI spend, exhausting the daily budget and pushing the agent into `Survival` / `WindDown` mode.

### [major] `insert_observation` and `insert_plan` fail for `u128` values above `u64::MAX`
- Where: agent/crates/merc-store/src/observations.rs:23
- What is wrong: `Observation` (`rate`, `pool.price`, `pool.reserve_token`, `pool.reserve_underlying`, `swaps[*].amount`, `swaps[*].price`) and `Plan` (`agent/crates/merc-store/src/plans.rs:180`, `bands[*].lower/upper/amount`, `expected_profit`, `loss_bound`) store `Price(u128)` and `Amount(u128)` fields that derive `#[serde(transparent)]` as bare `u128` JSON numbers instead of decimal strings. `insert_observation` calls `serde_json::to_value(obs)?` and `insert_plan` calls `serde_json::to_value(&new.plan)?`, but `serde_json` in `agent/Cargo.lock` is built without `arbitrary_precision`, so `serde_json::Value` fails with `number out of range` (`StoreError::Json`) for any `u128 > u64::MAX`. Reading `snapshot` (`observations.rs:46,61`) or `body` (`plans.rs:219`) back through `serde_json::Value` also parses JSON integers above `u64::MAX` as `f64`, failing `serde_json::from_value` and violating ADR 0025's no-float / full-`u128` guarantee.
- Failing case: Calling `store.insert_observation(&obs)` with `obs.pool.reserve_underlying = Amount::new(u64::MAX as u128 + 1)` (or `obs.rate = Price::new(u128::MAX)`) returns `Err(StoreError::Json(...))`, even though `observations.rate_e8` and `observations.pool_price_e8` are `numeric(39, 0)` for full `u128`. Calling `store.insert_plan(&new_plan)` with an amount above `u64::MAX` similarly fails.

### [major] `PnlRow::realized` serializes as a JSON number and fails `serde_json::to_value` outside `i64`/`u64`
- Where: agent/crates/merc-store/src/learn.rs:39
- What is wrong: `PnlRow` derives `Serialize` with `pub realized: Pnl`, where `Pnl(i128)` (`agent/crates/merc-math/src/units.rs:115`) is `#[serde(transparent)]`. When `StoreReads::books` (`agent/crates/merc-api/src/store_reads.rs:70`, `json!({"rows": rows})`) converts `Vec<PnlRow>` into a `serde_json::Value` for `GET /v1/books`, `realized` is serialized as a JSON number instead of a decimal string (contrary to ADR 0025 and inconsistent with `query_history` and `merc-tools/src/learn.rs:123`) and fails with `number out of range` (`ApiError::Internal`) whenever `realized` is outside `i64::MIN..=u64::MAX`.
- Failing case: Storing a closed fill with `pnl: Some(Pnl::new(-10_000_000_000_000_000_000))` (or `Pnl::new(i128::MAX)`) succeeds in Postgres `numeric(39, 0)` and `store.pnl_summary(...)`, but `serde_json::to_value(&rows)` in `StoreReads::books` fails with `number out of range`.

### [major] `pnl_summary` truncates `at` in the Postgres session timezone instead of UTC
- Where: agent/crates/merc-store/src/learn.rs:196
- What is wrong: `Store::pnl_summary` groups fills using `date_trunc('day', at)`. On a `timestamptz` column, two-argument `date_trunc('day', at)` truncates to midnight in the connection's session `TimeZone`, not UTC, and `Store::connect` (`agent/crates/merc-store/src/lib.rs:62-68`) does not set `TimeZone` to `'UTC'`. `PnlRow::day` (`learn.rs:30`) is documented as `Day (UTC midnight)`, and `docs/ARCHITECTURE.md` §9 requires `Time: UTC everywhere`.
- Failing case: With a Postgres server or session configured with `TimeZone = 'America/New_York'` (or `'Asia/Kolkata'`), a fill at `2026-12-08T02:00:00Z` is bucketed under `2026-12-07` local midnight (`2026-12-07T05:00:00Z` or `2026-12-07T18:30:00Z`) instead of `2026-12-08T00:00:00Z`.

### [minor] `quotes` table lacks indexes on `rfq_id` and `created_at`
- Where: agent/migrations/0011_quotes.sql:1-13
- What is wrong: `0011_quotes.sql` defines only the primary key `(id)` and unique `(nonce)` index. Unlike the other timestamped tables (`ticks`, `judgments`, `rfqs`, `cards`, `actions`, `fills`, `payments`, `feed_items`), `quotes` has no index on `(rfq_id, created_at desc)` for `Store::quote_for_rfq` (`agent/crates/merc-store/src/rfqs.rs:253-256`) and no index on `(created_at desc)` for `Store::query_history` with `HistoryKind::Quote` (`agent/crates/merc-store/src/history.rs:141-155`).
- Failing case: Calling `store.quote_for_rfq(rfq_id)` or `store.query_history(&HistoryQuery::new(HistoryKind::Quote))` forces sequential scans and sorts over the `quotes` table as quote volume grows.

Counts: 0 blocker, 4 major, 1 minor

## Orchestrator notes

All five findings are real. Fixed in PR for #47 (issue #51).

- [major] spent_since counts top-ups: fixed. The query leaves out `kind = 'topup'`.
- [major] insert_observation and insert_plan above `u64::MAX`: fixed in `merc-math` (ADR 0034). The store code is unchanged; tests now store and read back `u128::MAX` values.
- [major] PnlRow::realized: the failure is fixed by the same change (it serializes as a string outside the 64-bit range). It stays a JSON integer below that, so `GET /v1/books` keeps its shape for normal values.
- [major] pnl_summary time zone: fixed. `date_trunc('day', at, 'UTC')`. The test runs the query in an Asia/Kolkata session.
- [minor] quotes indexes: fixed in migration `0021_quotes_indexes.sql`. The earlier migration is not edited.
