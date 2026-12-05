# merc-tools

The tools models call, the receipts they leave, Guard's receipt check, and the locked tools.

## Public interface
- `ToolBox::new(mirror, embedder)`, `.with_store(store)`, `.with_lean(client)`, `.call(session, scope, name, input)` returns a `Receipt`.
- `Session`: the Observe snapshot and the receipt book (`t1`, `t2`, ...). `Session::resume` continues ids after stored receipts.
- `Scopes::load` / `Scopes::parse` read `prompts/tools/scopes.json`. `specs(scope)` gives name, description and JSON schema per tool.
- `verify_plan(plan, receipts, snapshot)`: Guard's check against the receipts and the session's Observe snapshot. `GuardError` says why a plan fails.
- `canonical_json`, `receipt_hash`, `LeanClient`, `compute::run` (pure re-run), `catalog::{CATALOG, LOCKED_TOOLS}`.
- `locked::{LockedTools, Commitment}` behind the feature `locked`. `LockedTools` also has `schedule_set_bands` (guardian), `watchdog` and `commitment_from_record` (a resumed session rebuilds the commitment of a stored HCS message).

## Structure
| File | Contents |
|---|---|
| `catalog.rs` | every model-visible tool and its schema; the locked tool names |
| `scopes.rs` | scopes loader |
| `session.rs` | snapshot and receipt book |
| `canonical.rs` | canonical JSON and the SHA-256 receipt hash |
| `compute.rs` | compute and simulate tools on `merc-math` |
| `read.rs` | snapshot, mirror and store reads |
| `learn.rs` | markout, P&L, Brier, propose_lesson |
| `prove.rs` | lean-checker client (docs/PROOFS.md §6) |
| `guard.rs` | `verify_plan` |
| `num.rs` | decimal-string serde for `u128` money and lean params |
| `locked.rs` | locked tools and `Commitment` |

## Rules
- Never add a locked tool to `CATALOG`. The scope loader rejects locked and unknown names.
- Only `merc-graph` may enable the `locked` feature. `only_merc_graph_enables_locked` checks every manifest.
- A tool that reads the snapshot or history writes what it read into the receipt input, so `compute::run` can re-run it from the input alone.
- Changing `canonical_json` breaks every stored receipt. `receipt_hash_is_stable` pins one hash.
- Write `u128` and `i128` money in tool JSON with `num::nat` / `num::int` or `#[serde(with = "crate::num::dec")]`, never with `json!` on a domain unit: `json!` panics above `u64::MAX`.
- A snapshot read or simulate resolution must stay a pure function of the input and the snapshot (`read::snapshot_read`, `compute::resolve_from_snapshot`). Guard re-runs both.
- `cap_band` is a pure compute tool that Plan runs in code (`merc-graph` `bands.rs`). It is in `CATALOG` and `PURE_TOOLS` but not in `prompts/tools/scopes.json`, so no model can call it. Guard re-runs it like any pure tool.
- `backtest` and `ratio_forecast_inputs` return `ToolError::Unavailable` until M4.

## Test
```bash
cd agent
cargo test -p merc-tools --lib                       # no database
DATABASE_URL=postgres://... cargo test -p merc-tools  # also tests/tools.rs (sqlx::test, local axum lean-checker)
```

## Links
[docs/TOOLS.md](../../../docs/TOOLS.md), [docs/PROOFS.md §6](../../../docs/PROOFS.md), [ADR 0007](../../../docs/adr/0007-tools-and-scaled-integer-math.md).