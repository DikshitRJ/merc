/-
Theorem 1s, sell side: a sell band at least `m` above the mint rate always profits.
No assumption about the future is needed. Spec: docs/PROOFS.md §3.
-/
namespace Merc

/-- Theorem 1s (sell side). If every unit sold at or above `a`, and `a` is at
least `m` above the mint rate `R`, revenue covers minting plus `m` per unit. -/
theorem sell_fill_profitable (q revenue R a m : Nat)
    (hrev : a * q ≤ revenue)
    (hgap : R + m ≤ a) :
    R * q + m * q ≤ revenue := by
  have h1 : (R + m) * q ≤ a * q := Nat.mul_le_mul_right q hgap
  rw [Nat.add_mul] at h1
  exact Nat.le_trans h1 hrev

end Merc
