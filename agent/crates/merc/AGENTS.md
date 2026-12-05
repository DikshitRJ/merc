# merc (binary)

Loads the settings from the environment, wires the dependencies and runs the agent.

## Public interface
```
merc [--demo] [--fake-models] <command>
  migrate             apply migrations
  check-config        parse the settings, then read the vault and mirror node once (--offline: parse only)
  tick [--once]       run ticks (every TICK_SECS, or once)
  run                 tick loop plus the heartbeat job (every HEARTBEAT_SECS)
  heartbeat           send one vault heartbeat
  identity print      print the registration file, merc.eth records, HCS-11 profile and UAID
  identity publish    --ens and/or --register; sends transactions only with --confirm (the human runs it)
  topics create       make the five HCS topics and print their HCS_TOPIC_* lines; --confirm sends (the human runs it)
```
- `--demo`: fake chain, fake models, fake lean-checker. Needs only `DATABASE_URL`.
- `--fake-models`: a live tick with the fake models. Test runs only. Without it, a live `tick` or `run` uses the real models and needs the `LLM_*`, `DECISION_*`, `EMBEDDING_*`, `X402_*`, `BUDGET_*` and `MODE_*` variables. One error lists every missing name.

## Structure
| File | Contents |
|---|---|
| `main.rs` | CLI parsing, logging |
| `settings.rs` | the only reader of environment variables; one error lists every missing name |
| `models.rs` | model settings (the `LLM_*`, `X402_*`, `BUDGET_*` variables) and the wiring of the paying clients |
| `runner.rs` | wiring, budget sync, tick loop, heartbeat loop, `check-config` reads |
| `live.rs` | `LiveChain`: vault (alloy), mirror, HCS (hiero) and quote signer in one value. `DepositSide`: vault reads and scheduled deposits for the UCP checkout |
| `front.rs` | the public server parts besides the desk: `StoreReads`, deposits, the registration file, the pay settings |
| `identity_cmd.rs` | `merc identity`: print or publish the identity records |
| `topics_cmd.rs` | `merc topics create`: the five HCS topics (names and memos in `TOPICS`). `main` runs it before the full settings load, so it needs only `OperatorSettings` (network, account, key) |
| `demo.rs` | the demo chain, scripted models and the fake lean-checker |

## Rules
- No business logic here. The graph lives in `merc-graph`.
- Error text never contains a key or a secret. This includes the Base payer key.
- The budget day resets at 00:00 UTC. At start the spend is read from the `payments` table.
- `LiveChain` returns `Unsupported` for pool reads and guardian schedules until those clients exist.
- `run` serves `merc_api::app`. It fails at start when `READ_API_PAY_TO` or `X402_FACILITATOR_URL` is wrong. `--demo` runs the checkout on a fake chain.
- `merc identity publish` and `merc topics create` never send without `--confirm`. Agents do not run them.
- A new variable goes into `deploy/.env.example` in the same change.

## Test
```bash
cd agent
export DATABASE_URL=postgres://merc:change-me@127.0.0.1:5432/merc
cargo test -p merc
```
The tests run the real binary. `demo_tick_runs_end_to_end` runs one whole demo tick.

## Links
[docs/CODEBASE.md](../../../docs/CODEBASE.md), [docs/TESTING.md](../../../docs/TESTING.md), [deploy/.env.example](../../../deploy/.env.example).
