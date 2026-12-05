# proofs/

Lean 4 theorems that every Merc plan must pass, and the lean-checker service that checks them.

## Public interface
- Library `Merc`: `buy_fill_profitable` (Theorem 1), `sell_fill_profitable` (1s), `rfq_fill_profitable` (RFQ), `exit_loss_bounded` and `exit_loss_le_max` (Theorem 2).
- lean-checker HTTP: `POST /check`, `GET /health` on port 8090 ([docs/PROOFS.md §6](../docs/PROOFS.md#6-lean-checker-api)). The agent's `lean_check` tool is the only client.

## Structure
- `Merc/`: one theorem family per file. `Merc.lean` imports all.
- `checker/templates/`: one `<kind>.lean.tmpl` per plan kind. `{{name}}` holes are parameters.
- `checker/statements/`: `stmt_<kind>_v<n>.lean` with one `{{PROOF}}` hole for LLM proof bodies.
- `checker/src/`: Rust server (own Cargo project, `Cargo.lock` committed).
  - `api.rs` routes, `check.rs` one check, `render.rs` templates, `guard.rs` forbidden tokens, `lean.rs` runs Lean, `config.rs` environment.
- `checker/tests/`: integration tests against real Lean. `fixtures/` holds test-only statements.
- `checker/Dockerfile`: build context is `proofs/` (`.dockerignore` drops `.lake` and `target`).

## Rules
- Core Lean only. No Mathlib. No `sorry`, `admit`, `axiom`, `native_decide`, `decide +native` in `Merc/`. `scripts/check_proofs.sh` enforces it.
- Never weaken a statement to make it compile. Statement changes need a new `_v<n>` statement and an ADR.
- Hypothesis names match the docs and the checker error mapping.
- A template side condition is one line: `theorem <name> : <prop> := by decide`. The checker reads the failed condition from that line.
- Template parameters are natural numbers only. Never add a hole that takes text from a request.
- An LLM body never reaches Lean before `guard::check_body` accepts it.
- `check::axiom_violation` reads only the reports after the appended `#print axioms` lines. Keep it so.

## Test
```bash
lake build
cd checker && cargo test
```

## Links
[PROOFS.md](../docs/PROOFS.md), [TESTING.md §4](../docs/TESTING.md#4-lean), ADR [0008](../docs/adr/0008-lean-proof-gate.md), ADR [0024](../docs/adr/0024-lean-checker-runs-lean-directly.md).
