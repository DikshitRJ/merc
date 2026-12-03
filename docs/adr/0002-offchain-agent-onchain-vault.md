# 0002. Off-chain agent, on-chain vault

- Date: 2026-12-04
- Status: Accepted

## Context

- Merc needs models, news feeds and search, which cannot run inside a smart contract.
- Money must stay safe even if the agent is wrong, hacked or offline.

## Decision

- The agent runs off-chain and only proposes actions.
- MercVault on Hedera holds all funds and enforces every limit: roles, band sides, inventory cap, daily loss, quote rules, watchdog.
- The agent key can trade but cannot withdraw.

## Consequences

- The worst case of a bad agent is bounded by on-chain limits.
- Every limit exists twice (off-chain Guard and on-chain). Off-chain limits must stay equal or stricter.
