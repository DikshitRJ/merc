/-
RFQ theorem: Theorem 1 specialised to a quoted price.
The vault checks `price ≤ bound` and `bound + minMargin ≤ rate` when it signs a quote.
Spec: docs/PROOFS.md §3. Units: prices are Nat scaled by 1e8, amounts are base units.
-/
import Merc.BuyFill

namespace Merc

/-- RFQ theorem. If the redemption rate `R` stays at or above `rmin`, a fill of
`q` at a quoted `price` no higher than `bound` (`hprice`), where `bound` is at
least `m` below `rmin` (`hgap`), earns at least `m` per unit.

`cost` is the total paid (price × amount, 1e8 scale). -/
theorem rfq_fill_profitable (q cost R rmin price bound m : Nat)
    (hcost : cost ≤ price * q)
    (hR : rmin ≤ R)
    (hprice : price ≤ bound)
    (hgap : bound + m ≤ rmin) :
    cost + m * q ≤ R * q :=
  buy_fill_profitable q cost R rmin price m hcost hR
    (Nat.le_trans (Nat.add_le_add_right hprice m) hgap)

end Merc
