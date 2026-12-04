# 0026. Locked tools behind a cargo feature and a commitment type

- Date: 2026-12-04
- Status: Accepted

## Context

- Seven tools move money or write HCS: `set_bands`, `pull_buy_side`, `sign_quote`, `redeem`, `mint_at_value`, `post_hcs`, `heartbeat`.
- No model may reach them. Only Execute in `merc-graph` calls them, after Prove and Guard.
- No transaction may leave the agent before its card is on HCS (ARCHITECTURE.md, commit before execute).
- A runtime check of either rule can be skipped by a code path that forgets it.

## Decision

- `LockedTools` lives in `merc-tools` behind the cargo feature `locked`. Only `merc-graph` enables it. A unit test reads every workspace manifest and fails if another crate does.
- The catalog of model-visible tools never lists a locked tool. The scopes loader rejects a locked or unknown name.
- `post_hcs` returns a `Commitment`, a type with private fields. `set_bands`, `sign_quote`, `redeem` and `mint_at_value` take a `&Commitment`. `set_bands` and `sign_quote` use the proof hash it carries.
- `pull_buy_side` and `heartbeat` take no commitment. They are safety calls and must never wait for HCS.

## Consequences

- Calling a money-moving tool before the HCS post does not compile.
- A crate that needs locked tools must change its manifest, which a reviewer sees and the test rejects.
- The rule binds code, not data: Execute must still post the right card. Guard and the HCS envelope schema cover that.
