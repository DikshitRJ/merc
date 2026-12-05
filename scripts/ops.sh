#!/usr/bin/env bash
# Operator entry point: deploy, configure and upgrade the vault, run the agent, and show status.
# It wraps the forge scripts in contracts/script and the merc binary. It never reads a private
# key. Every command that can send a transaction or start the agent is a dry run until you
# pass --execute. A mainnet run also needs --mainnet.
#
# Usage: scripts/ops.sh <command> [options] [-- extra forge args]
#   deploy                      forge script Deploy.s.sol
#   configure --role R          forge script Configure.s.sol (R is guardian or agent)
#   upgrade                     forge script Upgrade.s.sol (as the guardian)
#   run [--demo]                merc check-config, then start the stack; --demo runs one fake tick
#   status                      read-only: config, containers, agent account and vault on the mirror node
# Options:
#   --execute        send transactions (forge --broadcast) or start the stack
#   --account NAME   forge keystore name (or MERC_FORGE_ACCOUNT); needed with --execute
#   --mainnet        allow HEDERA_NETWORK=mainnet; refused on any other network
#   --env-file PATH  settings file (default deploy/.env, or MERC_ENV_FILE)
# Environment: MERC_BIN overrides the merc command (default: merc on PATH, else cargo run).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$PATH:$HOME/.config/.foundry/bin:$HOME/.foundry/bin:$HOME/.cargo/bin"

# Prints an error and stops. $*: the message.
die() {
  echo "ops: $*" >&2
  exit 1
}

# Prints the header comment above as the help text.
usage() {
  sed -n '2,/^set -/p' "${BASH_SOURCE[0]}" | sed '$d' | sed 's/^# \{0,1\}//'
}

# Runs a forge script from contracts/. $1: script name, $2: --sig value or "", $3: sender or "".
# Adds --broadcast only with --execute. Extra forge args come from $extra.
run_forge() {
  local args=(script "script/$1.s.sol" --rpc-url "$HEDERA_JSON_RPC_URL")
  [[ -n "$2" ]] && args+=(--sig "$2")
  [[ -n "$3" ]] && args+=(--sender "$3")
  [[ -n "$account" ]] && args+=(--account "$account")
  ((execute)) && args+=(--broadcast)
  args+=("${extra[@]}")
  if ((execute)); then echo "executing: forge ${args[*]}"; else echo "dry run (nothing is sent): forge ${args[*]}"; fi
  (cd "$root/contracts" && forge "${args[@]}")
}

# Runs the merc binary. $@: its arguments.
merc() {
  if [[ -n "${MERC_BIN:-}" ]]; then
    "$MERC_BIN" "$@"
  elif command -v merc >/dev/null 2>&1; then
    command merc "$@"
  else
    cargo run -q --manifest-path "$root/agent/Cargo.toml" -p merc -- "$@"
  fi
}

# Prints one value from a mirror node path. $1: path, $2: python expression on "d". Never fails.
mirror_value() {
  curl -fsS "$HEDERA_MIRROR_REST_URL/api/v1/$1" 2>/dev/null \
    | python3 -c "import json,sys; d=json.load(sys.stdin); print($2)" 2>/dev/null || echo "unavailable"
}

[[ $# -gt 0 ]] || { usage >&2; exit 2; }
cmd="$1"
shift

execute=0 mainnet=0 demo=0 role=""
account="${MERC_FORGE_ACCOUNT:-}"
env_file="${MERC_ENV_FILE:-$root/deploy/.env}"
extra=()
while (($#)); do
  case "$1" in
    --execute) execute=1 ;;
    --mainnet) mainnet=1 ;;
    --demo) demo=1 ;;
    --account) [[ $# -ge 2 ]] || die "--account needs a name"; account="$2"; shift ;;
    --role) [[ $# -ge 2 ]] || die "--role needs guardian or agent"; role="$2"; shift ;;
    --env-file) [[ $# -ge 2 ]] || die "--env-file needs a path"; env_file="$2"; shift ;;
    --private-key*|--mnemonic*) die "never pass a key to this script: use a forge keystore (--account NAME)" ;;
    -h|--help) usage; exit 0 ;;
    --) shift; extra=("$@"); break ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

case "$cmd" in
  deploy|configure|upgrade|run|status) ;;
  -h|--help|help) usage; exit 0 ;;
  *) usage >&2; die "unknown command: $cmd" ;;
esac

[[ -f "$env_file" ]] || die "settings file not found: $env_file (copy deploy/.env.example to deploy/.env)"
set -a
# shellcheck disable=SC1090
. "$env_file"
set +a

network="${HEDERA_NETWORK:-testnet}"
if [[ "$cmd" != status ]]; then
  if [[ "$network" == mainnet && $mainnet -ne 1 ]]; then
    die "HEDERA_NETWORK is mainnet: pass --mainnet, and only with the human's go-ahead"
  fi
  if ((mainnet)) && [[ "$network" != mainnet ]]; then
    die "--mainnet needs HEDERA_NETWORK=mainnet in $env_file"
  fi
fi

# The forge commands need an RPC URL, and --execute needs a keystore.
need_forge() {
  [[ -n "${HEDERA_JSON_RPC_URL:-}" ]] || die "HEDERA_JSON_RPC_URL is not set in $env_file"
  if ((execute)) && [[ -z "$account" ]]; then die "--execute needs a forge keystore: --account NAME"; fi
}

export DATABASE_URL="${DATABASE_URL:-postgres://merc:${POSTGRES_PASSWORD:-}@127.0.0.1:5432/merc}"

case "$cmd" in
  deploy)
    need_forge
    run_forge Deploy "" ""
    ;;
  configure)
    need_forge
    case "$role" in
      guardian) run_forge Configure "runGuardian()" "${GUARDIAN_EVM_ADDRESS:-}" ;;
      agent) run_forge Configure "runAgent()" "${AGENT_EVM_ADDRESS:-}" ;;
      *) die "configure needs --role guardian or --role agent" ;;
    esac
    ;;
  upgrade)
    need_forge
    run_forge Upgrade "" "${GUARDIAN_EVM_ADDRESS:-}"
    ;;
  run)
    if ((demo)); then
      merc --demo tick --once
      exit 0
    fi
    merc check-config
    compose=(docker compose -f "$root/deploy/docker-compose.yml" --env-file "$env_file" up -d --build)
    if ((execute)); then
      echo "executing: ${compose[*]}"
      "${compose[@]}"
    else
      echo "dry run (nothing started): ${compose[*]}"
    fi
    ;;
  status)
    status=0
    merc check-config || status=1
    docker compose -f "$root/deploy/docker-compose.yml" --env-file "$env_file" ps 2>/dev/null || echo "containers: unavailable"
    echo "agent account ${HEDERA_AGENT_ACCOUNT_ID:-unset} balance (tinybars): $(mirror_value "accounts/${HEDERA_AGENT_ACCOUNT_ID:-0}" 'd["balance"]["balance"]')"
    echo "vault ${VAULT_ADDRESS:-unset} contract id: $(mirror_value "contracts/${VAULT_ADDRESS:-0x}" 'd["contract_id"]')"
    exit "$status"
    ;;
esac
