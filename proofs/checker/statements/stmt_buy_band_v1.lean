import Merc.BuyFill
open Merc
theorem stmt_buy_band_v1 (q cost R rmin b m : Nat)
    (hcost : cost ≤ b * q) (hR : rmin ≤ R) (hgap : b + m ≤ rmin) :
    cost + m * q ≤ R * q := by
  {{PROOF}}
