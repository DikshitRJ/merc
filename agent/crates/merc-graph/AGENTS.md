# merc-graph

The tick graph and the RFQ graph on graph-flow: Postgres session storage, Guard, and commit before execute. Tick and RFQ sessions share one inventory lock.

## Public interface
- `Engine::new(env, database_url)`, `run_tick()`, `resume_tick(tick_id)`, `heartbeat()`. `TickReport` holds the tick id and outcome.
- `Env`: store, chain, LLM, decision model, embedder, lean-checker, tool scopes and `GraphConfig`. `with_budget` adds the budget tracker and the payment log of the real model clients. `with_prompts` adds the prompt store, so cards record the hashes of the prompts in use after a SIGHUP reload. `Chain` is the bundle of chain traits one client must implement.
- `GraphConfig`, `Target`, `Topics`: settings. The `merc` binary builds them from the environment. This crate reads no environment variable.
- `Step`, `TickState`: the step ids and the session state.
- RFQ desk: `Engine::start_rfq`, `reply_rfq`, `get_rfq`, `desk_status`, behind the `Desk` trait. `RfqRequest`, `RfqError`, `DeskStatus`, `RfqConfig`.

## Structure
| File | Step |
|---|---|
| `observe.rs` | 1 Observe: rates, pools, swaps, keys, code hashes; watchdog on a change |
| `think.rs` | 2 Triage, 3 Investigate, Second look, 4 Judge, 4b Gate |
| `plan.rs` | 5 Plan, 6 Prove (lean-checker) |
| `bands.rs` | band side rule: Plan caps each band at the pool price with the `cap_band` tool; Execute re-reads the pool and stops if the price moved onto a band |
| `guard.rs` | 7 Guard (receipts, limits, guardian threshold), 9 Learn |
| `execute.rs` | 8 Execute, Pull, heartbeat, watchdog, every HCS post |
| `rfq.rs` | RFQ types, `Desk` trait, negotiation rules (`opening_offer`, `next_move`) |
| `rfq_steps.rs` | RFQ steps: Gate, Bound, Negotiate, Prove, Guard, Learn |
| `rfq_engine.rs` | RFQ graph, intake limits, `start_rfq`, `reply_rfq`, `get_rfq` |
| `budget.rs` | budget gate (`stop_for_budget`: Survival ends the tick or declines the RFQ before any model call) and payment flush to `payments` and the ledger topic. Learn, a failed tick and a finished RFQ all flush |
| `engine.rs` | graph build, `StepTask`, tick loop |
| `state.rs`, `step.rs`, `config.rs`, `env.rs`, `error.rs` | types |

## Rules
- Guard and Execute of a tick and of an RFQ hold the Postgres inventory lock (`Store::lock_inventory`). Execute checks the limits again under the lock.
- Negotiation is code. The offer never passes the bound. Seller text is stored and never read as an instruction.
- `sign_quote` runs only after the quote is on HCS, with the proof hash of the Lean check at the agreed price.
- Only `execute.rs` builds `LockedTools`. A test fails if another file does. Other steps call methods of `Env` from `execute.rs`.
- A band lies on one side of the pool price: a buy band ends at or below it, a sell band starts above it (issue 75). Plan cuts or drops bands in code, so the new edges cite the `cap_band` receipt. Execute checks the price again and rejects the tick instead of cutting a band, because the proof hash and the HCS record belong to the capped edges.
- Commit before execute: Execute posts the card, plan and proof hash and waits for consensus, then sends. A resumed session reuses the stored message.
- Every action goes through `begin_action` and `finish_action`. The key is (session, step, call), so a resumed session never sends twice. A resumed Execute that first chose `ScheduleGuardian` keeps that path.
- `reply_rfq` refuses a session older than `RFQ_SESSION_TTL_SECS` and marks it `expired`. A failed `start_rfq` setup declines the RFQ, so the seller is not blocked.
- Steps return `Next`. A failed step returns an error and the session stays at that step.
- Prompt, tool and feed text is data. Models get tools only through `ScopedTools`.
- No floats in money paths. Use checked integer math.

## Test
```bash
cd agent
export DATABASE_URL=postgres://merc:change-me@127.0.0.1:5432/merc
cargo test -p merc-graph --test tick --test rfq --test budget
```
The tests use `FakeChain`, `FakeLlm`, `FakeDecisionModel` and a fake lean-checker (axum). No test calls a paid model.

## Links
[docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md) section 4, [docs/TESTING.md](../../../docs/TESTING.md), [ADR 0015](../../../docs/adr/0015-hcs-topics-commit-before-execute.md), [ADR 0026](../../../docs/adr/0026-locked-tools-feature-and-commitment-type.md), [ADR 0028](../../../docs/adr/0028-tick-graph-step-contract-and-fake-models.md).