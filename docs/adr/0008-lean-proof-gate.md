# 0008. Lean proof gate

- Date: 2026-12-04
- Status: Accepted

## Context

- The abstract says no proof, no quote.

## Decision

- Lean 4 v4.36.0, core only, proves Theorem 1 (buy), 1s (sell) and 2 (exit loss) once.
- Each plan is checked in template mode with `decide` on concrete values.
- Hybrid: the LLM may send a proof body for a registered statement; forbidden tokens and non-standard axioms are rejected.
- lean-checker runs in its own container: no network, read-only filesystem, 10 s timeout, max 3 attempts per plan.

## Consequences

- Failing conditions are named and fed back to Plan.
- Lean proves the trade given the assumption. It does not prove the assumption.
