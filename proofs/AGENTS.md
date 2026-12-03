# proofs/

Lean 4 theorems that every Merc plan must pass, and the lean-checker service that checks them.

## Public interface
- Library `Merc` (theorems `buy_fill_profitable`, `sell_fill_profitable`, exit loss).
- lean-checker HTTP: `POST /check`, `GET /health` ([docs/PROOFS.md](../docs/PROOFS.md#6-lean-checker-api)).

## Structure
- `Merc/`: one theorem family per file. `Merc.lean` imports all.
- `checker/`: Rust server, Dockerfile, `templates/` (per plan kind), `statements/` (for LLM proof bodies).

## Rules
- Core Lean only. No Mathlib. No `sorry`, `admit`, `axiom`, `native_decide`.
- Never weaken a statement to make it compile. Statement changes need an ADR.
- Hypothesis names match the docs and the checker error mapping.

## Test
```bash
lake build
```

## Links
[PROOFS.md](../docs/PROOFS.md), ADR [0008](../docs/adr/0008-lean-proof-gate.md).
