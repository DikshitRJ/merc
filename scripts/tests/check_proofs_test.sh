#!/usr/bin/env bash
# Test for scripts/check_proofs.sh against real Lean: the shipped library passes, and a copy with
# a cheat added fails. Needs lake on PATH. It builds a small copy of proofs/ in a temp folder.
# Usage: scripts/tests/check_proofs_test.sh
#
# Imports:
# - none
# Exports:
# - none
# Functions:
# - check: Runs one named condition and reports success or failure.
# - fresh_copy: copies proofs/ without the checker and the build.
# - fails_with: expects check_proofs.sh to fail and name a word.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
export PATH="$HOME/.elan/bin:$PATH"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fails=0
gate="$root/scripts/check_proofs.sh"

# Runs one condition. $1: test name, rest: a command that must succeed.
check() {
  local name="$1" out
  shift
  if out="$("$@" 2>&1)"; then echo "ok   $name"; else echo "FAIL $name"; echo "$out" | sed 's/^/     | /'; fails=$((fails + 1)); fi
}

# Copies proofs/ without the checker and the build into $tmp/$1 and builds it.
fresh_copy() {
  mkdir -p "$tmp/$1"
  tar -C "$root/proofs" --exclude=./checker --exclude=./.lake -cf - . | tar -C "$tmp/$1" -xf -
}

# Runs the gate on $1 (a folder) with the extra args after it and expects a failure whose
# output contains the text given last. Usage: fails_with DIR TEXT [gate args before DIR...]
fails_with() {
  local dir="$1" text="$2" out
  shift 2
  if out="$(bash "$gate" "$@" "$dir" 2>&1)"; then echo "the gate passed"; return 1; fi
  grep -q -- "$text" <<<"$out" || { echo "the gate failed without '$text':"; echo "$out"; return 1; }
}

check "the shipped library passes both gates" bash "$gate" "$root/proofs"

# A cheat that the word list sees.
fresh_copy native
printf 'namespace Merc\ntheorem cheat_native : (2 : Nat) + 2 = 4 := by decide +native\nend Merc\n' >"$tmp/native/Merc/Cheat.lean"
printf 'import Merc.Cheat\n' >>"$tmp/native/Merc.lean"
(cd "$tmp/native" && lake build >/dev/null 2>&1)
check "decide +native is found by the text gate" fails_with "$tmp/native" "forbidden word" --only text
check "decide +native is found by the axiom gate alone" fails_with "$tmp/native" "non-standard axioms" --only axioms

# sorryAx written as a plain term: the axiom gate sees it even without the word `sorry`.
fresh_copy sorryax
printf 'namespace Merc\ntheorem cheat_sorryax : False := sorryAx False false\nend Merc\n' >"$tmp/sorryax/Merc/SorryAx.lean"
printf 'import Merc.SorryAx\n' >>"$tmp/sorryax/Merc.lean"
(cd "$tmp/sorryax" && lake build >/dev/null 2>&1)
check "sorryAx is found by the axiom gate" fails_with "$tmp/sorryax" "cheat_sorryax" --only axioms

# Classical.choice and propext are standard: a proof that uses them passes.
fresh_copy declared
printf 'namespace Merc\ntheorem uses_classical (p : Prop) : p ∨ ¬p := Classical.em p\nend Merc\n' >"$tmp/declared/Merc/Declared.lean"
printf 'import Merc.Declared\n' >>"$tmp/declared/Merc.lean"
(cd "$tmp/declared" && lake build >/dev/null 2>&1)
check "a proof that uses only Classical.choice and propext still passes" bash "$gate" "$tmp/declared"

# A sorry in Merc.lean itself, which the old gate never scanned.
fresh_copy root_file
printf 'theorem root_sorry : False := sorry\n' >>"$tmp/root_file/Merc.lean"
check "a sorry in Merc.lean is found" fails_with "$tmp/root_file" "forbidden word" --only text

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "check_proofs_test: ok"
