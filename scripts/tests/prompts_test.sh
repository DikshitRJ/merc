#!/usr/bin/env bash
# Checks the prompt, skill and config files against the code and docs they must agree with.
# Usage: scripts/tests/prompts_test.sh
#
# Imports:
# - none
# Exports:
# - none
# Functions:
# - check: Runs one named condition and reports success or failure.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
fails=0

# Runs one condition. $1: test name, rest: a command that must succeed.
check() {
  local name="$1" out
  shift
  if out="$("$@" 2>&1)"; then echo "ok   $name"; else echo "FAIL $name"; echo "$out" | sed 's/^/     | /'; fails=$((fails + 1)); fi
}

# The planner skill must show the lean_check shape the tool takes (LeanRequest): "proof" is an
# object with statement_id and body, next to kind, card_id and params.
planner_shape() {
  python3 - "$root/prompts/skills/planner.md" <<'PY'
import re, sys
text = open(sys.argv[1]).read()
example = re.search(r"`(\{\"kind\".*?\}\})`", text)
assert example, "no lean_check example with a kind field"
import json
call = json.loads(example.group(1).replace("<card id>", "x").replace("{<the template numbers>}", "{}"))
assert set(call) == {"kind", "card_id", "params", "proof"}, sorted(call)
assert set(call["proof"]) == {"statement_id", "body"}, call["proof"]
for word in ("native_decide", "decide +native", "theorem", "def", "#"):
    assert word in text, f"the deny list in the planner skill misses {word}"
PY
}

# Every step prompt that gives the model tools or data must say that tool results are data.
data_rule() {
  local f missing=""
  for f in plan learn investigate second_look negotiate summarize; do
    grep -qE "(are|is) data" "$root/prompts/steps/$f.md" || missing="$missing $f"
  done
  [[ -z "$missing" ]] || { echo "no data rule in:$missing"; return 1; }
}

# The README names every locked tool of the code.
readme_locked() {
  python3 - "$root" <<'PY'
import re, sys
root = sys.argv[1]
code = open(root + "/agent/crates/merc-tools/src/catalog.rs").read()
block = re.search(r"LOCKED_TOOLS: \[&str; \d+\] = \[(.*?)\];", code, re.S).group(1)
names = re.findall(r'"([a-z_]+)"', block)
readme = open(root + "/prompts/README.md").read()
missing = [n for n in names if f"`{n}`" not in readme]
assert names and not missing, f"prompts/README.md does not list: {missing}"
PY
}

# A "$schema" in a config file must point to a file that exists.
config_schema() {
  python3 - "$root" <<'PY'
import json, os, sys
root = sys.argv[1]
for name in os.listdir(root + "/config"):
    if name.endswith(".json"):
        ref = json.load(open(f"{root}/config/{name}")).get("$schema")
        assert ref is None or os.path.exists(os.path.join(root, "config", ref)), f"{name}: {ref} does not exist"
PY
}

check "planner skill shows the real lean_check shape and deny list" planner_shape
check "every step prompt says tool results are data" data_rule
check "prompts/README.md lists every locked tool" readme_locked
check "config files point to schema files that exist" config_schema

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "prompts_test: ok"
