/-
Fixed-point units shared with Rust (`merc-math`) and Solidity (`MercVault`).
Prices are `Nat` scaled by `SCALE`; ratios are parts of `BPS`.
-/
namespace Merc

/-- Price scale: 1.0 = 100000000. -/
def SCALE : Nat := 100000000

/-- Basis-point denominator: 100% = 10000. -/
def BPS : Nat := 10000

end Merc
