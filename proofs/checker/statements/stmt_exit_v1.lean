import Merc.ExitLoss
open Merc
theorem stmt_exit_v1 (value proceeds fees s c : Nat)
    (hexit : value * (BPS - s) ≤ proceeds * BPS) (hfee : fees ≤ c) :
    (value + fees) * BPS ≤ proceeds * BPS + value * s + c * BPS := by
  {{PROOF}}
