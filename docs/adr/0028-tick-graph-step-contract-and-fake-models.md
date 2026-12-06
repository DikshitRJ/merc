# 0028. Tick graph step contract and fake models

- Date: 2026-12-05
- Status: Accepted

## Context

- The tick graph needs the full Observe to Execute path before real models exist (M3, ADR 0004).
- A crashed tick must resume at the step that did not finish. A resumed tick must never send a transaction twice.
- Tests must prove the spec scenarios without a paid model.

## Decision

- Every step is one graph-flow task. A step loads `TickState` from the session context, changes it, saves it and returns the next step. Branches use `NextAction::GoTo`. The engine runs one step per `FlowRunner::run` call, so graph-flow saves the session to Postgres after each step.
- A failed step returns an error. The session stays at that step and the tick is marked `failed`.
- Actions use the key (session, step, call). `Execute` and `Pull` record an action before they send and skip a confirmed one. A resumed `Execute` reads the stored HCS message and rebuilds its `Commitment` (`commitment_from_record`), so the card is not posted twice.
- Only `execute.rs` builds `LockedTools`. A test scans the sources. HCS posts of other steps call methods of `Env` in that file.
- Guard routes a plan at or above the guardian threshold to a scheduled `setBands`. The commit still comes first. The session ends as `awaiting_guardian`. The scheduled transaction is the approved move, so no later agent step is needed.
- Observe ends a tick with a small gap and no key or code change before Triage runs. Triage then costs nothing on a quiet market.
- `merc-models` holds the `Llm`, `DecisionModel` and `Embedder` traits and, with the feature `fake`, scripted fakes that count calls. A `FakeLlm` runs its tool calls through the real tool box, so plan numbers carry real receipts.

## Consequences

- A test can prove "no model call" on a quiet tick and "HCS before setBands" from the fake chain log.
- Real models (M4) implement the same traits. The graph does not change.
- A crash inside a step repeats that step. Store writes inside a step must be safe to repeat or fail loudly. The Judge insert is not yet safe to repeat.
- `PoolReader` and `GuardianScheduler` have no live client yet. The binary reports "not supported" for them until the SaucerSwap reader and the hiero schedule client land.
- The AI budget check in Guard and the Learn step's Brier and markout work wait for M4 and M5.