# Change: M1 math crate and vault core

## Why
- Every number Merc uses must come from exact integer math with known rounding (docs/TOOLS.md).
- The vault must enforce bands and safety on-chain before any agent code can trade (docs/contracts/MercVault.md).
- The scaffold has empty crates and no vault implementation. CI phase 1 is red.

## What Changes
- Fill `merc-math`: unit newtypes, directed rounding, `isqrt`, and every compute formula in TOOLS.md §4 and §5, with golden and property tests.
- Add Foundry submodules, the libraries `FixedPoint`, `RangeMath`, `HederaTokens`, `HederaSchedule`, the ERC-7201 storage and `MercVault` roles, limits, token config, quoting and safety.
- Add protocol and system-contract mocks, unit tests, `Golden.t.sol` and fork tests that answer the day-1 open questions in docs/PLAN.md.

## Impact
- Affected specs: fixed-point-math, vault-core
- Affected code: `agent/crates/merc-math`, `agent/deny.toml`, `.github/workflows/ci.yml`, `contracts/src`, `contracts/test`, `contracts/lib` (submodules)
