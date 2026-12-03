/-
Theorem 1, buy side: if the redemption rate holds, every buy-band fill profits.
Spec: docs/PROOFS.md §3.
-/
namespace Merc

/-- Theorem 1 (buy side). If the redemption rate `R` stays at or above `rmin`,
every fill inside a buy band whose top `b` is at least `m` below `rmin`
earns at least `m` per unit.

`q` is the filled amount, `cost` the total paid (price × amount, same scale). -/
theorem buy_fill_profitable (q cost R rmin b m : Nat)
    (hcost : cost ≤ b * q)
    (hR : rmin ≤ R)
    (hgap : b + m ≤ rmin) :
    cost + m * q ≤ R * q := by
  have h1 : (b + m) * q ≤ R * q := Nat.mul_le_mul_right q (Nat.le_trans hgap hR)
  have h2 : (b + m) * q = b * q + m * q := Nat.add_mul b m q
  have h3 : cost + m * q ≤ b * q + m * q := Nat.add_le_add_right hcost (m * q)
  rw [h2] at h1
  exact Nat.le_trans h3 h1

end Merc
