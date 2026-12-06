import Merc.Rfq
open Merc
theorem stmt_rfq_v1 (q cost R rmin price bound m : Nat)
    (hcost : cost ≤ price * q) (hR : rmin ≤ R) (hprice : price ≤ bound)
    (hgap : bound + m ≤ rmin) :
    cost + m * q ≤ R * q := by
  {{PROOF}}
