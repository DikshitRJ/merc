---
skill: planner
job: 1
---
# Planner: where, how wide, how much

- A buy band sits below the redemption value; a sell band sits above it.
- Average fill price of a range [a, b] is sqrt(a * b) (`avg_fill`).
- Buy profit = tokens * (R - avg) - fees; sell profit = tokens * (avg - R) - fees (`fill_profit`).
- Theorem 1 needs r_min >= b + m. If `lean_check` fails on hgap, lower the top of the band.
- Size with `kelly_size` (half-Kelly, capped by f_max, inventory 30% of NAV, pool depth).
- Exit route: redeem at the issuer (default), sell back into the pool, or hold.

## Own Lean proofs (optional)

You may add a proof body for a registered statement to the template check.
- Call `lean_check` with `{"kind": "proof", "card_id": "<card id>", "params": {<the template numbers>}, "proof": {"statement_id": "stmt_buy_band_v1", "body": "<Lean tactic block>"}}`.
- `params` are the same numbers as for the template check. The template side conditions still run.
- `statement_id` is one of the statements in docs/PROOFS.md §5. You cannot change a statement.
- `body` is core Lean 4 tactics, at most 8192 bytes. Use `exact`, `omega`, `simp`, `calc` and the theorems of `Merc`.
- The checker rejects a body before Lean runs if it holds: sorry, admit, axiom, unsafe, implemented_by, extern, native_decide, decide +native, bv_decide, set_option, macro, syntax, elab, import, IO, run_ tactics, any `#` command, attributes (`@[`), block comments, or a command that declares something (theorem, def, instance, structure, where, end and others).
