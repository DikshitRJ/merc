# 0019. Identity: ENS, ERC-8004, HCS-14

- Date: 2026-12-04
- Status: Accepted

## Context

- Agents need to find Merc and check who it is.

## Decision

- merc.eth on Sepolia holds endpoints and stats (ENSIP agent records).
- ERC-8004 identity, validation and reputation registries via the `erc8004` crate.
- HCS-14 UAID and HCS-11 profile, listed in the HOL Registry Broker.

## Consequences

- Merc is discoverable on both Ethereum and Hedera.
- Three registries to keep in sync; identity work is first in the cut order.
