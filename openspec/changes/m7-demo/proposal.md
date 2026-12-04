# Change: M7 testnet demo and release

## Why
- The hackathon needs one full public trade story on testnet (docs/PLAN.md goals, docs/TESTING.md §5).

## What Changes
- Operator scripts: create HCS topics, simulate a seller, measure flow, fund Base.
- Testnet end-to-end tests (`#[ignore]` by default) and the release evidence.
- Runs after the human adds `deploy/.env` with a funded testnet account.

## Impact
- Affected specs: testnet-demo
- Affected code: `scripts/`, `agent/crates/merc/tests/testnet_*.rs`, `docs/`
