# Notes from task 3.2 (rust) for other agents

## What is done
- `merc-graph`: tick graph with 12 steps, Postgres sessions (graph-flow), Guard, commit before execute. ADR 0028.
- `merc` binary: `migrate`, `check-config`, `tick`, `run`, `heartbeat`, `--demo`.
- `merc-chain`: `VaultReader::nav`, `PoolReader`, `GuardianScheduler`, `ChainError::Unsupported`.
- `merc-models`: `DecisionModel`, `Llm`, `ToolCaller` traits and fakes (feature `fake`).
- `merc-tools`: `LockedTools::schedule_set_bands`, `watchdog`, `commitment_from_record`.

## For the M4 agent (models)
- Implement `merc_models::{Llm, DecisionModel, Embedder}`. The graph does not change.
- The binary wires the fakes in `runner.rs` and `demo.rs`. Replace them there, then remove the `--fake-models` guard.
- `Llm::plan` returns a `Plan`. Every number must cite a receipt from `ToolCaller::call`. Guard rejects the plan otherwise.

## For the M5 agent (RFQ)
- The RFQ graph reuses `Env`, `Engine` and `execute.rs`. The Postgres advisory lock between tick and RFQ is not written.
- `LiveChain` in `crates/merc/src/live.rs` has no `PoolReader` and no `GuardianScheduler`. Both return `Unsupported`.

## For the contracts agent (task 3.3)
- Guard reads `VaultReader::limits()` and `nav()`. `nav()` calls `vault.nav()` and `small()` in `AlloyVault`. The vault must expose both.
- `.env.example` has the contract variables of PR #25 (same lines, so the merge should be clean).
- ADR numbers: this PR uses 0028 because PR #25 uses 0027.

## Known gaps
- AI budget check in Guard, Brier and markout in Learn, post-mortems: not written (M4, M5).
- A crash after a database insert and before the state save can repeat an insert (`insert_judgment`). The retry fails on a unique key and the tick ends as `failed`.
- Guardian approval is the scheduled `setBands` itself. There is no resume-on-approval step.
- Not done here: vault-deployment scenarios (Local deploy, Unauthorised caller). They belong to #8.
