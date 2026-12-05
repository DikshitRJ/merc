#!/usr/bin/env bash
# Checks for deploy/: the agent image layout, the compose file and .env.example. No network,
# no daemon: the image layout is replayed from the Dockerfile COPY lines, and compose is only
# asked to print its resolved config.
# Usage: scripts/tests/deploy_test.sh
#
# Imports:
# - none
# Exports:
# - none
# Functions:
# - check: Runs one named condition and reports success or failure.
# - compose_json: Prints the resolved compose config as JSON.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
root="$(cd "$here/../.." && pwd)"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fails=0

# Runs one condition. $1: test name, rest: a command that must succeed.
check() {
  local name="$1" out
  shift
  if out="$("$@" 2>&1)"; then echo "ok   $name"; else echo "FAIL $name"; echo "$out" | sed 's/^/     | /'; fails=$((fails + 1)); fi
}

# Replays the first stage of deploy/Dockerfile.agent on the repository files and checks that
# every file a build script reads is in the image at the path the script expects.
image_layout() {
  python3 - "$root" <<'PY'
import posixpath, re, subprocess, sys
root = sys.argv[1]

def tracked(prefix):
    out = subprocess.run(["git", "ls-files", prefix], cwd=root, capture_output=True, text=True, check=True)
    return out.stdout.split()

# .dockerignore: later patterns win, "!" re-includes. Only the forms used in this repo.
rules = []
try:
    ignore_lines = open(root + "/.dockerignore").read().splitlines()
except FileNotFoundError:
    ignore_lines = []
for line in ignore_lines:
    line = line.strip()
    if line and not line.startswith("#"):
        rules.append(line)

def matches(pattern, path):
    parts = path.split("/")
    if pattern == "*":
        return True
    if pattern.startswith("**/"):
        return pattern[3:] in parts
    return path == pattern or path.startswith(pattern + "/")

def sent(path):
    keep = True
    for rule in rules:
        neg = rule.startswith("!")
        pat = rule[1:] if neg else rule
        # "*" matches the top level only, so a "!" rule for a nested file needs its parents kept.
        if matches(pat, path) or (neg and path.startswith(pat.split("/")[0] + "/") and pat.startswith(path.split("/")[0])):
            keep = neg
    return keep

stage, workdir, vfs = 0, "/", {}
for line in open(root + "/deploy/Dockerfile.agent").read().splitlines():
    if line.startswith("FROM "):
        stage += 1
        if stage > 1:
            break
    if line.startswith("WORKDIR "):
        workdir = posixpath.normpath(posixpath.join(workdir, line.split()[1]))
    m = re.match(r"COPY (?!--from)(\S+) (\S+)\s*$", line)
    if m:
        src, dest = m.groups()
        dest_abs = posixpath.normpath(posixpath.join(workdir, dest))
        is_dir_dest = dest.endswith("/") or dest in (".", "./")
        if src.endswith("/"):
            for f in tracked(src):
                if sent(f):
                    vfs[posixpath.join(dest_abs, f[len(src):])] = f
        else:
            if sent(src):
                vfs[posixpath.join(dest_abs, posixpath.basename(src)) if is_dir_dest else dest_abs] = src

builds = [p for p in vfs if p.endswith("crates/merc-chain/build.rs")]
if not builds:
    sys.exit("the image does not contain agent/crates/merc-chain/build.rs")
manifest = posixpath.dirname(builds[0])
text = open(root + "/agent/crates/merc-chain/build.rs").read()
rel = re.search(r'join\("(\.\./[^"]+)"\)', text)
if not rel:
    sys.exit("build.rs reads no relative path: update this test")
needed = posixpath.normpath(posixpath.join(manifest, rel.group(1)))
if needed not in vfs:
    sys.exit(f"build.rs needs {needed} but the image build stage does not copy it")
for must in ("/src/agent/Cargo.toml", "/src/agent/Cargo.lock"):
    if must not in vfs:
        sys.exit(f"{must} is not in the build stage (check .dockerignore)")
if any("/target/" in p for p in vfs):
    sys.exit("a target folder is copied into the build stage")
if sent("deploy/.env"):
    sys.exit("deploy/.env is sent to the daemon: add it to .dockerignore")
print("ok")
PY
}

# Prints the resolved compose config as JSON. $1: the env file for compose and for the agent.
compose_json() {
  MERC_ENV_FILE="$1" docker compose -f "$root/deploy/docker-compose.yml" --env-file "$1" config --format json
}

check "the agent image copies every file build.rs reads" image_layout

if docker compose version >/dev/null 2>&1; then
  cp "$root/deploy/.env.example" "$tmp/example.env"
  printf 'POSTGRES_PASSWORD=pw\nHEDERA_NETWORK=marker-network\nLEAN_TIMEOUT_SECS=30\nLEAN_RUN_TIMEOUT_SECS=10\n' >"$tmp/marker.env"

  compose_json "$tmp/marker.env" >"$tmp/marker.json" 2>"$tmp/marker.err"
  compose_json "$tmp/example.env" >"$tmp/example.json" 2>"$tmp/example.err"
  check "compose accepts a custom env file with no deploy/.env needed" test -s "$tmp/marker.json"
  check "compose accepts the shipped .env.example" test -s "$tmp/example.json"

  # Validates configuration file values.
  # $1: Path to JSON configuration file.
  # $2: Type of check to perform.
  # Exits with error if the check fails.
  cfg_check() { python3 - "$1" "$2" <<'PY'
import json, sys
cfg = json.load(open(sys.argv[1]))
what = sys.argv[2]
agent, lean = cfg["services"]["agent"], cfg["services"]["lean-checker"]
env_a, env_l = agent.get("environment", {}), lean.get("environment", {})
if what == "env_file":
    got = env_a.get("HEDERA_NETWORK")
    assert got == "marker-network", f"the agent loaded HEDERA_NETWORK={got!r}, not the file given to ops.sh"
elif what == "timeouts":
    a, l = int(env_a["LEAN_TIMEOUT_SECS"]), int(env_l["LEAN_TIMEOUT_SECS"])
    assert a > l, f"agent HTTP wait {a} s must exceed the Lean run limit {l} s"
elif what == "healthy":
    cond = agent["depends_on"]["lean-checker"]["condition"]
    assert cond == "service_healthy", f"depends_on condition is {cond}"
elif what == "locked":
    assert lean.get("read_only") is True, "lean-checker must be read_only"
    assert set(lean["networks"]) == {"lean"}, f"lean-checker networks: {list(lean['networks'])}"
    assert cfg["networks"]["lean"].get("internal") is True, "the lean network must be internal"
    assert not lean.get("ports"), "lean-checker must not publish ports"
PY
  }
  check "the agent container loads the env file that ops.sh checked" cfg_check "$tmp/marker.json" env_file
  check "the agent waits longer for lean-checker than the Lean run limit" cfg_check "$tmp/example.json" timeouts
  check "the agent starts after lean-checker is healthy" cfg_check "$tmp/example.json" healthy
  check "lean-checker stays read-only, internal and unpublished" cfg_check "$tmp/example.json" locked
else
  echo "skip compose checks (docker compose is not installed)"
fi

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "deploy_test: ok"
