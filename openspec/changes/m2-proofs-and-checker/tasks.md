# Tasks
<!-- gh-tracking:#5 -->

## 2. Proofs

- [x] 2.1 [feat] Theorem 2, RFQ theorem, templates and the lean-checker service with tests and Docker image (importance: 5) <!-- gh:#4 -->
  - `ExitLoss.lean`, `Rfq.lean`, `Merc.lean` imports; docstrings with units
  - `templates/{buy_band,sell_band,rfq,exit}.lean.tmpl`; `statements/stmt_buy_band_v1.lean` and friends
  - checker: render, run `lake env lean` with `LEAN_TIMEOUT_SECS`, map failing side condition to its name and values, `#print axioms` check, proof hash
  - tests in `proofs/checker/tests/` (TESTING.md §4)
  - Dockerfile builds Merc and the server; no network at run time
