# 0023. Hackathon security posture

- Date: 2026-12-04
- Status: Accepted

## Context

- This is a hackathon build. Heavy security process would stop delivery.

## Decision

- We keep the controls that bound loss: on-chain limits, locked tools, Lean gate, watchdog, dead man's switch, commit before execute.
- We skip: multisig guardian, timelock, audits, HSM keys, formal threat model.
- Secrets live in `deploy/.env`, which is gitignored.

## Consequences

- Fast delivery with bounded loss.
- Not ready for real user funds beyond small, capped amounts. Pooling stays on testnet.
