# 0013. Agent and guardian roles

- Date: 2026-12-04
- Status: Accepted

## Context

- Different actions need different trust.

## Decision

- `AGENT_ROLE`: trade, set bands, sign quotes, heartbeat. Cannot withdraw or change limits.
- `GUARDIAN_ROLE`: one ECDSA EOA held by a human. Pause, set limits, configure tokens, approve large actions, upgrade.
- Scheduled self-calls by the vault handle the watchdog, dead man's switch and daily jobs. No timelock (hackathon).

## Consequences

- Simple key setup.
- A stolen guardian key is a full compromise. Accepted for the hackathon (ADR 0023).
