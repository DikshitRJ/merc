#!/usr/bin/env bash
# Checks for the image pipeline (issue #61): hardened Dockerfiles, .dockerignore, hardened compose
# and the images.yml workflow. No network, no daemon: it reads the files and asks compose to print
# its resolved config.
# Usage: scripts/tests/images_test.sh
#
# Imports:
# - none
# Exports:
# - none
# Functions:
# - check: Runs one named condition and reports success or failure.
# - py: Runs a Python check on the repository files.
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

# Runs a Python check. $1: the check name. The script is read from stdin.
py() {
  python3 - "$root" "$1" <<'PY'
import json, re, sys
root, what = sys.argv[1], sys.argv[2]
DOCKERFILES = ["deploy/Dockerfile.agent", "proofs/checker/Dockerfile"]

def read(path):
    return open(root + "/" + path).read()

def stages(path):
    """Returns the Dockerfile as a list of (from_line, [lines of the stage])."""
    out = []
    for line in read(path).splitlines():
        if line.startswith("FROM "):
            out.append((line, [line]))
        elif out:
            out[-1][1].append(line)
    return out

def runtime(path):
    return "\n".join(stages(path)[-1][1])

if what == "digests":
    for path in DOCKERFILES:
        names = set()
        for line, _ in stages(path):
            m = re.match(r"FROM (\S+)(?: AS (\S+))?", line)
            image, alias = m.groups()
            if image in names:
                continue
            assert re.search(r"@sha256:[0-9a-f]{64}$", image), f"{path}: base image {image} has no digest"
            if alias:
                names.add(alias)
elif what == "nonroot":
    for path in DOCKERFILES:
        users = re.findall(r"^USER (\S+)", runtime(path), re.M)
        assert users, f"{path}: the runtime stage sets no USER"
        assert re.match(r"^[1-9][0-9]*(:[1-9][0-9]*)?$", users[-1]), f"{path}: USER {users[-1]} must be a numeric non-root id"
elif what == "minimal":
    for path in DOCKERFILES:
        text = re.sub(r"(?m)^\s*#.*$", "", runtime(path))
        for bad in ("curl", "wget", "git", "gcc", "build-essential", "pkg-config", "protobuf", "sudo", "openssh"):
            assert not re.search(r"\b" + bad + r"\b", text), f"{path}: the runtime stage mentions {bad}"
elif what == "healthcheck":
    for path in DOCKERFILES:
        assert re.search(r"^HEALTHCHECK ", runtime(path), re.M), f"{path}: no HEALTHCHECK in the runtime stage"
elif what == "labels":
    for path in DOCKERFILES:
        text = runtime(path)
        for key in ("org.opencontainers.image.source", "org.opencontainers.image.revision"):
            assert key in text, f"{path}: label {key} is missing"
elif what == "no_secret_inputs":
    for path in DOCKERFILES:
        for line in read(path).splitlines():
            if re.match(r"^(ARG|ENV|LABEL)\b", line) and re.search(r"(?i)token|secret|password|passwd|private|api_?key|credential", line):
                raise AssertionError(f"{path}: secret-like name in: {line}")
elif what == "elan_pinned":
    text = read("proofs/checker/Dockerfile")
    assert "elan-init.sh" not in text and not re.search(r"\|\s*(ba)?sh\b", text), "the elan installer is piped into a shell"
    assert re.search(r"releases/download/v\d+\.\d+\.\d+/", text), "elan is not pinned to a release version"
    assert re.search(r"[0-9a-f]{64}", text) and "sha256sum -c" in text, "the elan download is not checked against a sha256"
elif what == "dockerignore":
    lines = [l.strip() for l in read(".dockerignore").splitlines() if l.strip() and not l.startswith("#")]
    for need in (".git", "**/target", "**/.env*", "**/keystore", "**/secrets", "*.pem", "*.key", "contracts/out", "proofs/.lake", "node_modules"):
        assert need in lines, f".dockerignore lacks {need}"
    # The excludes must come after the allow list, because the last matching rule wins.
    last_allow = max(i for i, l in enumerate(lines) if l.startswith("!"))
    assert lines.index("**/.env*") > last_allow, "**/.env* must come after the ! rules"
    inner = [l.strip() for l in read("proofs/.dockerignore").splitlines() if l.strip() and not l.startswith("#")]
    for need in (".lake", "**/.env*", "*.pem", "*.key"):
        assert need in inner, f"proofs/.dockerignore lacks {need}"
elif what.startswith("compose:"):
    cfg = json.load(open(what.split(":", 1)[1]))
    for name in ("agent", "lean-checker", "postgres"):
        svc = cfg["services"][name]
        assert svc.get("read_only") is True, f"{name}: read_only is not set"
        assert svc.get("cap_drop") == ["ALL"], f"{name}: cap_drop must be ALL"
        assert "no-new-privileges:true" in svc.get("security_opt", []), f"{name}: no-new-privileges is not set"
        assert svc.get("healthcheck", {}).get("test"), f"{name}: no healthcheck"
        assert svc.get("tmpfs"), f"{name}: no tmpfs"
        assert not svc.get("privileged"), f"{name}: privileged"
    for dep in ("postgres", "lean-checker"):
        assert cfg["services"]["agent"]["depends_on"][dep]["condition"] == "service_healthy", f"agent does not wait for {dep}"
    assert "cap_add" not in cfg["services"]["agent"] and "cap_add" not in cfg["services"]["lean-checker"], "cap_add on a service that needs none"
elif what == "workflow":
    import yaml
    wf = yaml.safe_load(read(".github/workflows/images.yml"))
    on = wf.get("on", wf.get(True))
    assert "pull_request_target" not in on, "pull_request_target is not allowed"
    assert set(on["push"]["branches"]) == {"development", "main"}, "push must run on development and main only"
    assert "pull_request" in on, "PRs must build the images"
    assert wf["permissions"] == {"contents": "read"}, f"top-level permissions: {wf['permissions']}"
    text = read(".github/workflows/images.yml")
    for m in re.finditer(r"uses:\s*(\S+)", text):
        ref = m.group(1)
        assert re.search(r"@[0-9a-f]{40}$", ref), f"action not pinned by commit SHA: {ref}"
    jobs = wf["jobs"]
    publish = [j for j in jobs.values() if j.get("permissions", {}).get("packages") == "write"]
    assert len(publish) == 1, "exactly one job may have packages: write"
    pub = publish[0]
    assert pub["permissions"].get("id-token") == "write", "the publish job needs id-token: write for cosign"
    assert "github.event_name == 'push'" in str(pub.get("if")), "the publish job must run on push only"
    for name, job in jobs.items():
        if job is not pub:
            perms = job.get("permissions", {})
            assert perms.get("packages") != "write" and perms.get("id-token") != "write", f"job {name} has write permissions"
    for need in ("deploy/Dockerfile.agent", "proofs/checker/Dockerfile", "merc-agent", "merc-lean-checker",
                 "ghcr.io/", "exit-code", "HIGH,CRITICAL", "ignore-unfixed", "scanners", "secret",
                 "sbom", "provenance", "cosign sign", "type=sha", "type=ref,event=branch", "latest"):
        assert need in text, f"images.yml lacks {need}"
else:
    raise SystemExit("unknown check " + what)
PY
}

check "base images are pinned by digest" py digests
check "runtime stages run as a numeric non-root user" py nonroot
check "runtime stages hold no curl, git or build tools" py minimal
check "runtime stages have a HEALTHCHECK" py healthcheck
check "runtime stages carry OCI source and revision labels" py labels
check "no ARG, ENV or LABEL carries a secret-like name" py no_secret_inputs
check "the elan installer is pinned and checksummed" py elan_pinned
check ".dockerignore keeps secrets and build output out of the context" py dockerignore
check "the images workflow is least privilege, pinned and publishes on push only" py workflow

if docker compose version >/dev/null 2>&1; then
  printf 'POSTGRES_PASSWORD=pw\n' >"$tmp/min.env"
  if MERC_ENV_FILE="$tmp/min.env" docker compose -f "$root/deploy/docker-compose.yml" --env-file "$tmp/min.env" config --format json >"$tmp/c.json" 2>"$tmp/c.err"; then
    check "compose services are hardened (read_only, cap_drop, no-new-privileges, healthcheck, tmpfs)" py "compose:$tmp/c.json"
  else
    check "compose prints its config" cat "$tmp/c.err" /nonexistent
  fi
else
  echo "skip compose checks (docker compose is not installed)"
fi

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "images_test: ok"
