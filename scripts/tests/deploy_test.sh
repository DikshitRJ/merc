#!/usr/bin/env bash
# Checks for deploy/: the agent image layout, the compose files (GHCR images by default, the build
# override) and .env.example. No network,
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
elif what == "isolated":
    pg, nets = cfg["services"]["postgres"], cfg["networks"]
    assert set(pg["networks"]) == {"db"}, f"postgres networks: {list(pg['networks'])}"
    assert nets["db"].get("internal") is True, "the db network must be internal"
    assert not pg.get("ports"), "postgres must not publish ports"
    assert set(agent["networks"]) == {"egress", "db", "lean", "edge"}, f"agent networks: {list(agent['networks'])}"
    for name, svc in cfg["services"].items():
        assert not svc.get("ports"), f"{name} publishes a port; the main compose file publishes none"
elif what == "local":
    ports = agent.get("ports", [])
    assert len(ports) == 1 and ports[0]["target"] == 8080, f"agent ports: {ports}"
    assert ports[0].get("host_ip") == "127.0.0.1", f"the local override binds {ports[0].get('host_ip')!r}, not 127.0.0.1"
elif what == "public":
    ip = agent["ports"][0].get("host_ip")
    assert ip == "0.0.0.0", f"API_PUBLISH=0.0.0.0:8080 gave host_ip {ip!r}"
elif what == "tunnel":
    t, nets = cfg["services"]["tunnel"], cfg["networks"]
    assert "@sha256:" in t["image"], f"tunnel image not pinned by digest: {t['image']}"
    assert set(t["networks"]) == {"edge"}, f"tunnel networks: {list(t['networks'])}"
    assert nets["edge"].get("internal") is not True, "the tunnel must reach Cloudflare: edge cannot be internal"
    assert not t.get("ports"), "the tunnel must not publish ports"
    assert t.get("read_only") is True and t.get("cap_drop") == ["ALL"], "tunnel is not locked down"
    assert "no-new-privileges:true" in t.get("security_opt", []), "tunnel lacks no-new-privileges"
    assert "ready" in t["healthcheck"]["test"], f"tunnel health check: {t['healthcheck']['test']}"
    assert t["environment"].get("TUNNEL_TOKEN") == "tok-marker", "the tunnel did not load its token file"
    assert "TUNNEL_TOKEN" not in agent.get("environment", {}), "the agent container sees the tunnel token"
    assert t["depends_on"]["agent"]["condition"] == "service_healthy", "the tunnel starts before the agent is healthy"
    for name, svc in cfg["services"].items():
        assert not svc.get("ports"), f"{name} publishes a port with the tunnel profile"
elif what == "tmpfs":
    for name, svc in cfg["services"].items():
        for t in svc.get("tmpfs", []):
            for opt in ("noexec", "nosuid", "nodev"):
                assert opt in t, f"{name}: tmpfs {t!r} lacks {opt}"
elif what == "ghcr":
    for svc, name in ((agent, "merc-agent"), (lean, "merc-lean-checker")):
        assert svc["image"].startswith(f"ghcr.io/dikshitrj/{name}"), f"{name} image is {svc['image']!r}, not GHCR"
        assert "build" not in svc, f"{name}: the main compose file must pull, not build"
elif what == "ghcr_pin":
    assert agent["image"] == "ghcr.io/dikshitrj/merc-agent@sha256:" + "a" * 64, f"agent image {agent['image']!r}"
elif what == "build":
    for svc, name in ((agent, "merc-agent"), (lean, "merc-lean-checker")):
        assert svc.get("build"), f"{name}: the build override has no build section"
        assert svc["image"] == f"{name}:local", f"{name}: the build override tags {svc['image']!r}"
        assert svc.get("pull_policy") == "build", f"{name}: the build override must not pull"
elif what == "scram":
    args = cfg["services"]["postgres"]["environment"].get("POSTGRES_INITDB_ARGS", "")
    assert "--auth-host=scram-sha-256" in args, f"POSTGRES_INITDB_ARGS={args!r}"
PY
  }
  check "the agent container loads the env file that ops.sh checked" cfg_check "$tmp/marker.json" env_file
  check "the agent waits longer for lean-checker than the Lean run limit" cfg_check "$tmp/example.json" timeouts
  check "the agent starts after lean-checker is healthy" cfg_check "$tmp/example.json" healthy
  check "lean-checker stays read-only, internal and unpublished" cfg_check "$tmp/example.json" locked
  check "postgres sits only on the internal db network and the main compose file publishes no port" cfg_check "$tmp/example.json" isolated
  check "every tmpfs is noexec, nosuid and nodev" cfg_check "$tmp/example.json" tmpfs
  check "postgres host connections use scram-sha-256" cfg_check "$tmp/example.json" scram
  check "the agent and lean-checker pull the GHCR images and build nothing" cfg_check "$tmp/example.json" ghcr
  printf 'MERC_AGENT_IMAGE=ghcr.io/dikshitrj/merc-agent@sha256:%s\n' "$(printf 'a%.0s' {1..64})" >>"$tmp/marker.env"
  compose_json "$tmp/marker.env" >"$tmp/pin.json" 2>/dev/null
  check "MERC_AGENT_IMAGE pins the agent image" cfg_check "$tmp/pin.json" ghcr_pin
  MERC_ENV_FILE="$tmp/example.env" docker compose -f "$root/deploy/docker-compose.yml" -f "$root/deploy/docker-compose.build.yml" --env-file "$tmp/example.env" config --format json >"$tmp/build.json" 2>/dev/null
  check "the build override builds both images from this checkout" cfg_check "$tmp/build.json" build
  # Generates a JSON configuration file from docker compose.
  # $1: Path to an environment file.
  # Output: JSON configuration data.
  local_json() { MERC_ENV_FILE="$1" docker compose -f "$root/deploy/docker-compose.yml" -f "$root/deploy/docker-compose.local.yml" --env-file "$1" config --format json; }
  local_json "$tmp/example.env" >"$tmp/local.json" 2>/dev/null
  check "the local override publishes the agent on 127.0.0.1:8080 only" cfg_check "$tmp/local.json" local
  printf 'API_PUBLISH=0.0.0.0:8080\n' >>"$tmp/marker.env"
  local_json "$tmp/marker.env" >"$tmp/public.json" 2>/dev/null
  check "API_PUBLISH opens the API on every interface when asked" cfg_check "$tmp/public.json" public
  printf 'TUNNEL_TOKEN=tok-marker\n' >"$tmp/tunnel.env"
  MERC_ENV_FILE="$tmp/example.env" MERC_TUNNEL_ENV_FILE="$tmp/tunnel.env" docker compose -f "$root/deploy/docker-compose.yml" --profile tunnel --env-file "$tmp/example.env" config --format json >"$tmp/tunnel.json" 2>"$tmp/tunnel.err"
  check "the tunnel profile is pinned, locked down, on edge only, and keeps its token from the agent" cfg_check "$tmp/tunnel.json" tunnel
  check "compose works without a tunnel token file when the profile is off" test -s "$tmp/example.json"
  # The test override is the only file that opens Postgres and lean-checker to the host.
  MERC_ENV_FILE="$tmp/example.env" docker compose -f "$root/deploy/docker-compose.yml" -f "$root/deploy/docker-compose.test.yml" --env-file "$tmp/example.env" config --format json >"$tmp/test.json" 2>/dev/null
  # Verifies that postgres and lean-checker services use port 5432 and 8090 on 127.0.0.1.
  # $1: Path to a JSON file.
  # Output: Exit status 0 if valid, otherwise an assertion error.
  test_override() { python3 - "$1" <<'PY'
import json, sys
s = json.load(open(sys.argv[1]))["services"]
for name, port in (("postgres", 5432), ("lean-checker", 8090)):
    ps = s[name].get("ports", [])
    assert any(p["target"] == port and p.get("host_ip") == "127.0.0.1" for p in ps), f"{name}: {ps}"
PY
  }
  check "the test override publishes postgres and lean-checker on 127.0.0.1 only" test_override "$tmp/test.json"
else
  echo "skip compose checks (docker compose is not installed)"
fi

# The agent loads deploy/.env with dotenvy, which reads a quote in an inline comment as the start
# of a quoted value and drops every line after it. Compose does not, so only this check sees it.
# Output: the offending lines, exit 1 if there are any.
comment_quotes() {
  ! grep -nE "^[A-Z0-9_]+=[^#]*[[:space:]]#.*['\"]" "$root/deploy/.env.example"
}
check ".env.example has no quote in an inline comment (dotenvy stops there)" comment_quotes

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "deploy_test: ok"
