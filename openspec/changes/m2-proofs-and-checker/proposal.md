# Change: M2 Lean proofs and lean-checker

## Why
- "No proof, no quote." Every plan must pass Theorems 1 and 2 before money moves (docs/PROOFS.md).
- Theorems 1 and 1s build. Theorem 2, the RFQ theorem and the checker service do not exist.

## What Changes
- Add `Merc/ExitLoss.lean` (Theorem 2) and `Merc/Rfq.lean`.
- Add checker templates `buy_band`, `sell_band`, `rfq`, `exit` and registered statements for LLM proof bodies.
- Implement lean-checker (axum): `POST /check`, `GET /health`, forbidden-token filter, timeout, axiom check, proof hash.
- Make the Dockerfile and the CI phase 2 container start work.

## Impact
- Affected specs: lean-proofs, lean-checker
- Affected code: `proofs/Merc`, `proofs/checker`, `.github/workflows/ci.yml` (lean-checker job only)
