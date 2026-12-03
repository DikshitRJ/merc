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

You may send a proof body for a registered statement instead of the template check.
- Send `{"statement_id": "...", "proof": "<Lean tactic block>"}` in `lean_check`.
- Core Lean 4 only. Forbidden: sorry, admit, axiom, unsafe, implemented_by, extern, native_decide, set_option, macro definitions.
- Statements are listed in docs/PROOFS.md. You cannot change a statement.
