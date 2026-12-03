# 0012. MercVault as a UUPS proxy built with Foundry

- Date: 2026-12-04
- Status: Accepted

## Context

- The vault will need fixes during the hackathon. Hedera has a 24 KB contract size limit.

## Decision

- Solidity 0.8.30, cancun, via-IR, Foundry 1.10. OpenZeppelin upgradeable 5.7, UUPS, ERC-7201 storage.
- Protocol adapters (Stader, Infinity Pool, SaucerSwap V2) are external linked libraries, so funds stay in the vault and the bytecode stays small.
- hedera-forking for fork tests with HTS.

## Consequences

- Fast iteration and one address for integrators.
- Upgrade power sits with the guardian (see ADR 0013). Storage layout must only grow.
