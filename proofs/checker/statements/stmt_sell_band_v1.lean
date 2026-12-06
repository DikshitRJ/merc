import Merc.SellFill
open Merc
theorem stmt_sell_band_v1 (q revenue R a m : Nat)
    (hrev : a * q ≤ revenue) (hgap : R + m ≤ a) :
    R * q + m * q ≤ revenue := by
  {{PROOF}}
