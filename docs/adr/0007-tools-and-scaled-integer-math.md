# 0007. Tools with receipts and scaled integer math

- Date: 2026-12-04
- Status: Accepted

## Context

- LLMs make arithmetic errors. Money math must match Solidity and Lean exactly.

## Decision

- Every number comes from a tool call that stores a receipt (input, output, hash).
- Math is integer only: prices at 1e8, amounts in base units, probabilities in ppm, ratios in bps. Checked arithmetic, explicit rounding, always against Merc.
- Plans must cite receipts. Guard re-runs them.

## Consequences

- Rust, Solidity and Lean share golden values.
- More plumbing than letting the model compute.
