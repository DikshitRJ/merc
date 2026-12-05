# merc-store

Postgres access through sqlx. Every query Merc runs is a typed function here.

## Public interface
- `Store`: `connect`, `from_pool`, `migrate` and one method per query, grouped by table.
- Ticks: `start_tick`, `end_tick`, `tick`. Observations: `insert_observation`, `observation`, `latest_observation`, `pool_price_at_or_after`.
- Receipts: `insert_receipt`, `receipts_for_tick`. Judge: `insert_evidence`, `insert_judgment`, `resolve_judgment`, `resolved_history`.
- Cards and plans: `insert_card`, `card`, `set_card_hcs_seq`, `insert_plan`, `set_plan_proof`, `plan`.
- Actions: `record_action` (false when the idempotency key exists), `update_action`, `action_for`, `actions_for_tick`.
- RFQ: `insert_rfq`, `rfq`, `open_rfq_of`, `rfq_size_since`, `set_rfq_status`, `append_rfq_message`, `insert_quote`, `quote_for_rfq`, `nonce_used`, `next_quote_nonce`.
- `lock_inventory`: the inventory lock that Guard and Execute take in tick and RFQ sessions. It returns an `InventoryLock`; call `release` when done.
- Fills: `insert_fill`, `fill`, `close_fill`, `insert_markout`, `markouts`.
- Learn: `insert_post_mortem`, `insert_lesson` (checks closed fills), `playbook_search`, `pnl_summary`, `insert_payment`, `spent_since`.
- Feeds: `upsert_feed`, `upsert_feed_item`, `feed_headlines`, `feed_item_page`. HCS: `insert_hcs_message`, `hcs_messages`.
- `query_history`: one fixed statement per `HistoryKind`.
- `MIGRATOR`, `EMBEDDING_DIM`, `StoreError`.

## Structure
One file per table group in `src/`. `src/codec.rs` converts numeric text, ppm, hashes and vectors. Migrations are in `agent/migrations/`, the offline query cache in `agent/.sqlx/`.

## Rules
- SQL lives only here, as `sqlx::query!` macros. Never build SQL from model text.
- Money columns are `numeric(39, 0)`. Read them as `::text` and parse; write them as `$n::text::numeric`. No floats.
- Days are UTC days: `pnl_summary` uses `date_trunc('day', at, 'UTC')`, so the session time zone never matters.
- `spent_since` is AI spend. It leaves out `topup` payments, which move money into the wallet.
- `query_history` rejects a filter that does not apply to the kind.
- After any SQL change, run `cargo sqlx prepare --workspace` with `DATABASE_URL` set and commit `agent/.sqlx`. CI builds with `SQLX_OFFLINE=true`.
- New table: a new migration file. Never edit an applied migration.
- Take the inventory lock only in Guard and Execute, and hold it for as short a time as you can. Call `next_quote_nonce` while you hold it.

## Test
```bash
cd agent
export DATABASE_URL=postgres://merc:change-me@127.0.0.1:5432/merc   # pgvector Postgres
cargo test -p merc-store          # sqlx::test makes a fresh database per test
```

## Links
[docs/ARCHITECTURE.md §6](../../../docs/ARCHITECTURE.md#6-data-model), [docs/TOOLS.md §3](../../../docs/TOOLS.md#3-read-tools-live-data), [ADR 0009](../../../docs/adr/0009-postgres-pgvector-sqlx.md).
