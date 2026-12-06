# Change: M6 pooling and identity

## Why
- Other agents can pool HBAR into the vault through UCP (docs/INTERFACES.md §4). Merc must be discoverable (docs/INTERFACES.md §5).

## What Changes
- Contracts: `createShareToken`, `deposit`, `requestWithdraw`, `settle`, `snapshot`, `nav`, `sharePrice`, `windDown` and the `Nav` library.
- Agent: read API with x402-axum, UCP offer and checkout via ScheduleCreate, merc.eth records, ERC-8004 registration, HCS-14 profile.

## Impact
- Affected specs: vault-pooling, agent-identity
- Affected code: `contracts/src`, `contracts/test`, `agent/crates/merc-api`, `agent/crates/merc-chain`, `agent/crates/merc`
