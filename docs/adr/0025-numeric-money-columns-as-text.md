# 0025. Exact numeric money columns, carried as text

- Date: 2026-12-04
- Status: Accepted

## Context

- Prices are 1e8 integers and amounts are base units, held as `u128` (ADR 0007).
- Postgres `bigint` stops at 2^63. A `float` column loses digits.
- sqlx maps `numeric` only through `bigdecimal` or `rust_decimal`. `rust_decimal` stops near 7.9e28, below `u128::MAX`.

## Decision

- Money columns are `numeric(39, 0)`, which holds every `u128` and every `i128`.
- `merc-store` writes them as `$n::text::numeric` and reads them as `col::text`, then parses `u128` or `i128`. No decimal crate.
- `query_history` returns money as strings, the same as the RFQ messages in INTERFACES.md.
- USD costs are integer micro-USD in `bigint`.
- Tool receipts, tool inputs and lean-checker parameters carry `u128` and `i128` money as decimal strings too, because a JSON number in `serde_json` stops at `u64::MAX`. Inputs also accept plain integers up to `u64::MAX`.

## Consequences

- No float and no lossy conversion anywhere between Rust and Postgres.
- Every money query needs the casts. The store's `codec` module holds the parse helpers, and the integration tests round-trip `u128::MAX`.
- SQL aggregates (`sum(pnl)`) stay exact because they run on `numeric`.
