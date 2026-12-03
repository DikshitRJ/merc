# 0005. Decision model for triage and judgment

- Date: 2026-12-04
- Status: Accepted

## Context

- Triage runs every tick and must be cheap.
- Judgment needs a calibrated probability, not prose confidence.
- Decision models (Jev) answer typed questions: noul, choice and score.

## Decision

- Jev answers triage (`needs_decision` noul, `urgency` score) and judgment (`seller_label` choice, `rate_holds` noul).
- The LLM gathers evidence; Jev reads the evidence summary.
- Questions live in `prompts/decisions/*.json`. The model id comes from `DECISION_MODEL`.
- Merc calibrates p with its own Brier score before the Gate.

## Consequences

- Cheap, comparable probabilities every tick.
- Second look and exploit rules are needed because the confidence statistic is not an independent check.
