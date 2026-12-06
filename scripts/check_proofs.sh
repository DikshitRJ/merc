#!/usr/bin/env bash
# Gate for the Lean library: no sorry, no axiom, no compiler shortcut.
# Run `lake build` in the proofs folder first. CI and verify.sh call this script.
# Usage: scripts/check_proofs.sh [--only text|axioms] [PROOFS_DIR]   (default: proofs/ of this repo)
#   text    fast grep over Merc.lean and Merc/ for forbidden words
#   axioms  asks Lean for the axioms of every Merc declaration (scripts/lean/CheckAxioms.lean)
#
# Imports:
# - none
# Exports:
# - none
# Functions:
# - die: prints an error and exits
# - text_gate: greps the Lean sources
# - axioms_gate: runs the Lean axiom check
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
only="all"
if [[ "${1:-}" == --only ]]; then
  only="${2:-}"
  [[ "$only" == text || "$only" == axioms ]] || { echo "check_proofs: --only needs text or axioms" >&2; exit 2; }
  shift 2
fi
proofs="${1:-$here/../proofs}"
proofs="$(cd "$proofs" && pwd)"

# Prints an error and stops. $*: the message.
die() {
  echo "check_proofs: $*" >&2
  exit 1
}

# Greps Merc.lean and Merc/ for words that give a proof a way around the kernel.
text_gate() {
  local hits
  hits="$(cd "$proofs" && grep -rnE '\b(sorry|sorryAx|admit|axiom|native_decide|bv_decide|implemented_by|extern|unsafe|opaque)\b|ofReduce|trustCompiler|\+[[:space:]]*native' Merc.lean Merc || true)"
  [[ -z "$hits" ]] || die "forbidden word in the Lean sources:
$hits"
}

# Lean reports every Merc declaration that depends on a non-standard axiom.
axioms_gate() {
  [[ -d "$proofs/.lake/build" ]] || die "no build in $proofs: run lake build there first"
  (cd "$proofs" && lake env lean "$here/lean/CheckAxioms.lean") || die "the axiom check failed"
}

[[ "$only" == axioms ]] || text_gate
[[ "$only" == text ]] || axioms_gate
echo "check_proofs: ok"
