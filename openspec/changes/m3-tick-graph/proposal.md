# Change: M3 tick graph on testnet with fake models

## Why
- The agent needs the full Observe to Execute path, with receipts, Guard and commit before execute, before real models are useful (docs/ARCHITECTURE.md §4).

## What Changes
- `merc-domain` types; `merc-store` migrations and repositories for every table in ARCHITECTURE.md §6; `merc-chain` alloy bindings, mirror REST and HCS posting.
- `merc-tools`: receipts, read, compute, simulate, `lean_check`, learn tools, scope registry and the `LockedTools` handle.
- `merc-graph`: tick graph with Guard, Commit and Execute, Postgres session state, fake model traits.
- `merc` binary: config from env, `migrate`, `check-config`, `tick --once`, heartbeat job.
- Contracts: Deploy, Configure and Upgrade scripts, invariant tests, ABI artifacts for bindings.

## Impact
- Affected specs: tick-graph, vault-deployment
- Affected code: `agent/crates/*`, `agent/migrations`, `agent/.sqlx`, `deploy/.env.example`, `contracts/script`, `contracts/test/invariant`
