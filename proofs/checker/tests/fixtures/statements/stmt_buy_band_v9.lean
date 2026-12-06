import Merc.BuyFill
open Merc
-- Test fixture: a statement file that smuggles in an extra axiom.
-- The checker must reject any result that depends on it.
axiom cheat : False
theorem stmt_buy_band_v9 (q cost R rmin b m : Nat)
    (hcost : cost ≤ b * q) (hR : rmin ≤ R) (hgap : b + m ≤ rmin) :
    cost + m * q ≤ R * q := by
  {{PROOF}}
