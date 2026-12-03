# 0021. Docker Compose and test networks

- Date: 2026-12-04
- Status: Accepted

## Context

- Everything except the models and chains should run locally the same way.

## Decision

- Docker Compose runs Postgres, lean-checker and the agent.
- No local Hedera node: contracts are tested on a fork of mainnet state and on testnet.
- Environments: feature branches on testnet, `development` = staging on testnet with pooling, `main` = production on mainnet with small capital.

## Consequences

- One command brings up the stack.
- Fork tests need a mainnet RPC; testnet tests need a funded account.
