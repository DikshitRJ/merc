/-
Axiom gate for the Merc library. Run with `lake env lean` from proofs/ after `lake build`.
It walks every constant of every module named `Merc*` and fails when one depends on an axiom
other than propext, Quot.sound and Classical.choice. This catches sorryAx, native_decide,
decide +native, bv_decide and a declared axiom, whatever their spelling.
-/
import Lean
import Merc

open Lean Elab Command

#eval show CommandElabM Unit from do
  let env ← getEnv
  let standard : List Name := [`propext, `Quot.sound, `Classical.choice]
  let mut checked : Nat := 0
  let mut bad : Array String := #[]
  for (name, _) in env.constants.map₁.toList do
    let some idx := env.getModuleIdxFor? name | continue
    if env.header.moduleNames[idx.toNat]!.getRoot != `Merc then continue
    checked := checked + 1
    let axioms ← collectAxioms name
    let extra := axioms.filter (fun a => !standard.contains a)
    unless extra.isEmpty do
      bad := bad.push s!"{name} uses {extra}"
  if checked == 0 then throwError "no Merc declaration found: build the library first"
  unless bad.isEmpty do
    throwError "non-standard axioms:\n{"\n".intercalate bad.toList}"
  logInfo m!"axiom check: {checked} Merc declarations use only standard axioms"
