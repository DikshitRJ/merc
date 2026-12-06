# 0024. lean-checker runs Lean directly and screens proof bodies

- Date: 2026-12-04
- Status: Accepted

## Context

- ADR 0008 puts every plan through lean-checker, with LLM proof bodies, a 10 s timeout and a read-only container.
- `lake env lean` starts `lake`, which starts `lean`. A timeout that kills `lake` can leave `lean` running.
- A temporary file per check needs a writable filesystem.
- A proof body is untrusted text that goes into a Lean file. Lean commands in it could add axioms, run code or hide the axiom check.

## Decision

- At start, lean-checker asks `lean --print-prefix` and `lake env printenv LEAN_PATH` once.
- Each check runs the real `lean --stdin --json` with that `LEAN_PATH` and an empty environment. This equals `lake env lean`.
- At the timeout, the checker kills the `lean` process itself.
- The rendered file goes in on stdin. Messages come back as JSON with line numbers. The first error maps to the theorem that holds that line.
- Template parameters are natural numbers only. `card_id` is limited to `[A-Za-z0-9-_.:]`.
- A proof body must pass a deny list before Lean runs: the PROOFS.md §5 tokens, every `#` command, `run_` tactics, `IO`, attributes, block comments and declaration keywords (`theorem`, `def`, `instance`, `inductive`, `structure`, `class` and others).
- Every theorem in the file gets `#print axioms`. A missing report or a non-standard axiom gives `rejected`.
- Only reports at or after the appended `#print axioms` lines count. A body can print text of the same shape, for example with `trace`, but only above those lines.
- The deny list also names the other ways to reach the compiler: `decide +native`, `bv_decide`, `Lean.ofReduceBool` and `Lean.trustCompiler`.

## Consequences

- A timeout leaves no Lean process behind. The container runs with `--read-only`.
- Failed side conditions come back by name with their values, as Plan needs.
- The deny list can reject a valid proof that uses a blocked word. Statement authors and the Plan prompt must avoid these words.
- A new Lean version can change the JSON message format. The checker tests catch this on a toolchain bump.
