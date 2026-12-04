/-
Theorem 2, exit: if the models' assumption breaks, the loss of an exit is capped.
Spec: docs/PROOFS.md §3. Units: `value`, `proceeds`, `fees` and `c` are in the
same quote unit (price × amount, 1e8 scale); `s` is slippage in basis points of `BPS`.
-/
import Merc.Units

namespace Merc

/-- Theorem 2 (exit). If the exit sells a position of cost `value` with slippage at
most `s` basis points (`hexit`), and the exit fees are at most `c` (`hfee`), then
the loss `value + fees - proceeds` is at most `value · s / BPS + c`.

Both sides are multiplied by `BPS` (10000), so the statement needs no division.
That the exit fires in time is a hypothesis of the trade, not of this theorem:
the scheduled watchdog makes `hexit` hold in practice. -/
theorem exit_loss_bounded (value proceeds fees s c : Nat)
    (hexit : value * (BPS - s) ≤ proceeds * BPS)
    (hfee : fees ≤ c) :
    (value + fees) * BPS ≤ proceeds * BPS + value * s + c * BPS := by
  have h0 : BPS ≤ BPS - s + s := by omega
  have h1 : value * BPS ≤ value * (BPS - s + s) := Nat.mul_le_mul_left value h0
  rw [Nat.mul_add] at h1
  have h2 : value * BPS ≤ proceeds * BPS + value * s :=
    Nat.le_trans h1 (Nat.add_le_add_right hexit (value * s))
  have h3 : fees * BPS ≤ c * BPS := Nat.mul_le_mul_right BPS hfee
  rw [Nat.add_mul]
  exact Nat.add_le_add h2 h3

/-- Theorem 2 with the plan's loss limit. If `value · s + c · BPS ≤ lmax · BPS`
(`hloss`, the instance check), the exit loss is at most `lmax`, in the same
quote unit as `value`. -/
theorem exit_loss_le_max (value proceeds fees s c lmax : Nat)
    (hexit : value * (BPS - s) ≤ proceeds * BPS)
    (hfee : fees ≤ c)
    (hloss : value * s + c * BPS ≤ lmax * BPS) :
    (value + fees) * BPS ≤ proceeds * BPS + lmax * BPS := by
  have h1 := exit_loss_bounded value proceeds fees s c hexit hfee
  rw [Nat.add_assoc] at h1
  exact Nat.le_trans h1 (Nat.add_le_add_left hloss (proceeds * BPS))

end Merc
