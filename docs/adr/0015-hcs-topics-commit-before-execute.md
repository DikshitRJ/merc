# 0015. HCS topics and commit before execute

- Date: 2026-12-04
- Status: Accepted

## Context

- Merc's judgments must be public and scored.

## Decision

- Five HCS topics: decisions, judgments, ledger, playbook, ops.
- The card, plan and proof hash are posted to HCS before any money moves. Execute refuses without the sequence number.

## Consequences

- Anyone can check that the reasoning came first.
- One extra network round trip per action.
