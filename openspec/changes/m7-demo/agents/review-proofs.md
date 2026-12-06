### [major] `decide +native` passes the guard and replaces the banned `native_decide`
- Where: proofs/checker/src/guard.rs:11
- What is wrong: PROOFS.md §5 and ADR 0024 ban `native_decide`. Lean 4.36 has the same tactic as `decide +native`. The deny list only knows the old spelling, so the body passes the guard. `bv_decide` and a direct `Lean.ofReduceBool` term also reach the compiler. Only the `#print axioms` check is left to stop them, and finding 2 shows that check can be forged.
- Failing case: body `have h : 2 + 2 = 4 := by decide +native` followed by `exact buy_fill_profitable q cost R rmin b m hcost hR hgap` gives no `rejected` from `check_body`. Lean then reports an axiom `<stmt>._native.decide.ax_1_1`.

### [major] A proof body can forge the `#print axioms` report with `trace`
- Where: proofs/checker/src/check.rs:361
- What is wrong: `axiom_violation` takes the first information message that starts with `'<name>' `, wherever it sits in the file. The `trace "..."` tactic is not on the deny list and prints an information message. A body that traces `'stmt_buy_band_v1' does not depend on any axioms` is read before the real report, so the real report is never looked at.
- Failing case: with the test statement `stmt_buy_band_v9` (it declares `axiom cheat`), body `trace "'stmt_buy_band_v9' does not depend on any \x61xioms"` then `exact cheat.elim` returns `pass` and a proof hash. The deny list blocks the word `axiom`, so the body writes the first letter as `\x61`. The same body without the `trace` line returns `rejected`. With finding 1 the forged report also hides `decide +native`.

## Orchestrator notes

- Both findings are fixed in this PR with tests that run real Lean (`forbidden_tokens_are_rejected_before_lean_runs`, `forged_axiom_report_is_rejected`).

Counts: 0 blocker, 2 major, 0 minor
