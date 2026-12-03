# 0004. graph-flow for the step graph

- Date: 2026-12-04
- Status: Accepted

## Context

- The decision path is a fixed graph with loops (second look, Lean retries) and branches (Gate, Guard).
- Ticks and RFQs must survive restarts and be inspectable.

## Decision

- We model the tick and RFQ flows as graph-flow 0.8 graphs.
- Each step is a task; edges are conditional on typed state (`TickState`, `RfqState`).
- Sessions are stored in Postgres as JSONB. The RFQ graph runs in its own session, concurrently with ticks; a Postgres advisory lock serialises Guard and Execute.

## Consequences

- The graph in ARCHITECTURE.md maps one to one onto code.
- Large state must stay small: we store receipts by id, not full payloads.
