# merc-domain

Types every Merc crate shares. No I/O.

## Public interface
- Units re-exported from `merc-math`: `Price`, `Amount`, `Pnl`, `Prob`, `Bps`, `Side`, `Token`, `Resolved`.
- Market data: `Observation`, `PoolState`, `SwapEvent`, `TokenKeys`, `gap_bps`.
- Decisions: `Judgment`, `Label`, `Card`, `Plan` (TOOLS.md §9), `Cited`, `Citation`.
- Receipts: `Receipt`, `ReceiptId` (`t1`, `t2`, ...). Hashing lives in `merc-tools`.
- RFQ: `RfqReply`, `SignedQuote`, `RfqStatus` (numbers as strings, INTERFACES.md).
- History filters: `HistoryQuery` and its enums (TOOLS.md §3).
- Records: `TickKind`, `TickOutcome`, `ExecutedAction`, `Fill`, `Markout`, `Lesson`, `PostMortem`, `Payment`, `HcsTopic`, `HcsEnvelope`, `HcsMessage`.
- `Hash32`, `EvmAddress`, `DomainError`.

## Structure
| File | Holds |
|---|---|
| `src/observation.rs` | Observe snapshot types, `gap_bps` |
| `src/card.rs` | labels, judgments, assumption cards |
| `src/plan.rs` | plan JSON, citations, structure checks |
| `src/receipt.rs` | receipt ids and receipts |
| `src/rfq.rs` | RFQ replies and signed quotes |
| `src/history.rs` | `query_history` filters |
| `src/records.rs` | stored records and their stable text ids |
| `src/hash.rs` | `Hash32`, `EvmAddress` |
| `src/serde_util.rs` | integers as decimal strings |
| `src/schema_types.rs` | schema-only mirrors of `Token` and `Side`, and the money schemas |
| `src/money_tests.rs` | round trips of every money type through `serde_json::Value` |
| `src/schema_tests.rs`, `src/snapshots/` | insta snapshots of the JSON schemas |

## Rules
- No I/O, no async. Money stays in `merc-math` units; no floats.
- Money fields use the `merc-math` units, which read an integer or a decimal string. Their schema is `MoneySchema` or `SignedMoneySchema` (ADR 0034). Never write `with = "u128"`.
- `Plan::validate` rejects a zero lower edge, because `avg_fill` rejects it later. `Hash32::parse` accepts hex digits only.
- Every type has serde and a `schemars` schema. Model-facing types use `deny_unknown_fields`.
- Text ids (`Label`, `ActionCall`, ...) are stored in the database and named in prompts. Never rename one.
- A changed schema snapshot is a contract change: update prompts and docs in the same PR, then `cargo insta accept`.

## Test
```bash
cd agent
cargo test -p merc-domain        # round trips, validation, schema snapshots
```

## Links
[docs/TOOLS.md](../../../docs/TOOLS.md), [docs/INTERFACES.md](../../../docs/INTERFACES.md), [docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md#44-session-state).
