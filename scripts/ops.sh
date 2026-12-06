#!/usr/bin/env bash
# Operator entry point: deploy, configure and upgrade the vault, run the agent, and show status.
# It wraps the forge scripts in contracts/script and the merc binary. It never reads a private
# key. Every command that can send a transaction or start the agent is a dry run until you
# pass --execute. A mainnet run also needs --mainnet.
#
# Usage: scripts/ops.sh <command> [options] [-- extra forge args]
# Extra forge args are limited to a short allow-list (see check_extra): no key, keystore,
# broadcast or RPC flag can pass through them.
#   deploy                      forge script Deploy.s.sol (libraries and implementation), then cast send --create
#                               (the proxy: its initialize call reaches HTS, so forge cannot send it)
#   configure --role R          forge script Configure.s.sol plans the calls, then cast send sends each one
#                               (R is guardian or agent; setTokenConfig, createShareToken, watchdog reach HTS or HSS)
#   upgrade                     forge script Upgrade.s.sol (as the guardian)
#   run [--demo] [--build]      merc check-config, then start the stack from the GHCR images; --build builds
#                               them from this checkout (deploy/docker-compose.build.yml); --demo runs one fake tick
#   status                      read-only: config, containers, agent account and vault on the mirror node
#   testnet-setup --step S      testnet stand-ins (testnet only): S is stader (Stader stand-in and its HBARX
#                               token), liquidity (HBARX/WHBAR pool and position) or env (read-only: prints
#                               the deploy/.env lines). Run the steps in that order
#   sim-sell --amount N         testnet only: sell N whole test HBARX through the SaucerSwap V2 router
#   topics                      testnet only: merc topics create (the five HCS topics); --execute confirms
# Options:
#   --execute        send transactions (forge --broadcast, cast send) or start the stack
#   --build          run: build the agent and lean-checker images here instead of pulling them from GHCR
#   --account NAME   forge keystore name (or MERC_FORGE_ACCOUNT); needed with --execute. cast reads the same
#                    keystore and asks for its password once for each transaction
#   --mainnet        allow HEDERA_NETWORK=mainnet; refused on any other network
#   --env-file PATH  settings file (default deploy/.env, or MERC_ENV_FILE)
#   --step S         testnet-setup step: stader, liquidity or env
#   --amount N       sim-sell: whole HBARX to sell (a positive integer)
#   --min-out N      sim-sell: least WHBAR to accept, in base units (default 0)
# Environment: MERC_BIN overrides the merc command (default: merc on PATH, else cargo run).
# MERC_BROADCAST_DIR is where forge writes its broadcast files (default contracts/broadcast). deploy reads
# the implementation address from the receipt in there, never from the local run.
# The settings file that passes the checks below is also the file the agent container loads:
# the script exports MERC_ENV_FILE and docker-compose.yml reads it.
# run starts the Cloudflare Tunnel (profile tunnel, no host port) when the tunnel token file
# exists: MERC_TUNNEL_ENV_FILE, default deploy/.env.tunnel with TUNNEL_TOKEN=... Without it,
# run publishes the API on API_PUBLISH (127.0.0.1:8080) through deploy/docker-compose.local.yml.
#
# Imports:
# - none
# Exports:
# - PATH: adds foundry and cargo binary paths
# - DATABASE_URL: sets the postgres connection string
# Functions:
# - die: prints an error and exits
# - usage: prints the help text
# - check_extra: validates extra forge arguments
# - run_forge: executes a forge script
# - plan_forge: runs a forge script that only prints, and passes its output on
# - send_tx: sends one transaction with cast, or prints it in a dry run
# - receipt_field: reads a field of a cast receipt
# - broadcast_address: reads a created address from a forge broadcast file receipt
# - merc: runs the merc binary
# - mirror_value: returns a value from the mirror node
# - check_chain: checks the RPC chain id against HEDERA_NETWORK
# - need_forge: checks if forge is required
# - need_testnet: refuses every network but testnet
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

# Stops unless every extra forge arg is on the allow-list: verbosity (-v..-vvvvv), --legacy,
# --slow, --skip-simulation, and the gas flags with a number. Anything else could bypass the
# --execute gate or carry a key. $@: the extra args.
check_extra() {
  local arg prev=""
  for arg in "$@"; do
    case "$arg" in
      -v|-vv|-vvv|-vvvv|-vvvvv|--legacy|--slow|--skip-simulation) ;;
      --gas-estimate-multiplier|--with-gas-price|--priority-gas-price|--gas-limit) ;;
      *[!0-9]*) die "an extra forge arg is not allowed (the value is not shown; allowed: -v.., --legacy, --slow, --skip-simulation, gas flags)" ;;
      *) case "$prev" in
        --gas-estimate-multiplier|--with-gas-price|--priority-gas-price|--gas-limit) ;;
        *) die "an extra forge arg is not allowed (the value is not shown)" ;;
      esac ;;
    esac
    prev="$arg"
  done
}

# Runs a forge script from contracts/. $1: script name, $2: --sig value or "", $3: sender or "".
# Adds --broadcast only with --execute. Extra forge args come from $extra.
run_forge() {
  local args=(script "script/$1.s.sol" --rpc-url "$HEDERA_JSON_RPC_URL")
  [[ -n "$2" ]] && args+=(--sig "$2")
  [[ -n "$3" ]] && args+=(--sender "$3")
  [[ -n "$account" ]] && args+=(--account "$account")
  ((execute)) && args+=(--broadcast)
  ((${#fixed[@]})) && args+=("${fixed[@]}")
  ((${#extra[@]})) && args+=("${extra[@]}")
  # The RPC URL can carry an API key, so the log line shows a placeholder.
  local shown=("${args[@]}") i
  for i in "${!shown[@]}"; do
    if [[ "${shown[i]}" == --rpc-url ]]; then shown[i + 1]="<HEDERA_JSON_RPC_URL>"; fi
  done
  if ((execute)); then echo "executing: forge ${shown[*]}"; else echo "dry run (nothing is sent): forge ${shown[*]}"; fi
  (cd "$root/contracts" && forge "${args[@]}")
}

# Runs a forge script that only prints (no --broadcast, no keystore) and prints what it logged.
# $1: script name, $2: --sig value, $3..: the script arguments. The log line hides the RPC URL.
plan_forge() {
  local name="$1" sig="$2"
  shift 2
  echo "planning: forge script script/$name.s.sol --rpc-url <HEDERA_JSON_RPC_URL> --sig $sig $*" >&2
  (cd "$root/contracts" && forge script "script/$name.s.sol" --rpc-url "$HEDERA_JSON_RPC_URL" --sig "$sig" "$@")
}

# Reads a field from a JSON receipt.
# $1: receipt JSON
# $2: field name
# Output: Prints the field value.
# Error: Exits if status is not success.
receipt_field() {
  python3 -c '
import json, sys
r = json.loads(sys.argv[1])
if str(r.get("status")) not in ("0x1", "1", "True", "true"):
    sys.exit("transaction failed: status " + str(r.get("status")))
print(r[sys.argv[2]])' "$1" "$2"
}

# Prints the address a forge broadcast file recorded in the receipt of the last CREATE of a
# contract. The receipt comes from the chain. The "contractAddress" of the transaction is a local
# guess and is not used. $1: broadcast file, $2: contract name.
broadcast_address() {
  [[ -f "$1" ]] || return 1
  python3 -c '
import json, sys
d = json.load(open(sys.argv[1]))
hashes = [t["hash"] for t in d["transactions"] if t.get("transactionType") == "CREATE" and t.get("contractName") == sys.argv[2]]
for r in d["receipts"]:
    if hashes and r["transactionHash"] == hashes[-1] and str(r.get("status")) in ("0x1", "1"):
        print(r["contractAddress"])' "$1" "$2"
}

# Sends one transaction with cast, which estimates gas on the Hedera relay where HTS and HSS are
# real. Without --execute it prints the command and sends nothing. The RPC URL is hidden in the
# log. Prints the receipt JSON with --execute.
# $1: to, or "--create", $2: value in wei ("0" for none), $3: call data or creation code.
send_tx() {
  local to="$1" value="$2" data="$3"
  local args=(send --rpc-url "$HEDERA_JSON_RPC_URL" --json)
  [[ -n "$account" ]] && args+=(--account "$account")
  [[ "$value" != 0 ]] && args+=(--value "$value")
  if [[ "$to" == --create ]]; then args+=(--create "$data"); else args+=("$to" --data "$data"); fi
  local shown=("${args[@]}") i
  for i in "${!shown[@]}"; do
    if [[ "${shown[i]}" == --rpc-url ]]; then shown[i + 1]="<HEDERA_JSON_RPC_URL>"; fi
    if [[ "${shown[i]}" == "$data" && ${#data} -gt 140 ]]; then shown[i]="<${#data} hex characters>"; fi
  done
  if ((execute)); then
    echo "executing: cast ${shown[*]}" >&2
    cast "${args[@]}"
  else
    echo "dry run (nothing is sent): cast ${shown[*]}" >&2
  fi
}

# Runs the merc binary from agent/, because the paths in deploy/.env (PROMPTS_DIR=../prompts)
# are relative to that folder. $@: its arguments.
merc() {
  (
    cd "$root/agent"
    if [[ -n "${MERC_BIN:-}" ]]; then
      "$MERC_BIN" "$@"
    elif bin="$(type -P merc)"; then
      # type -P finds only a file on PATH, never this function.
      "$bin" "$@"
    else
      # The sqlx query cache in agent/.sqlx: the build needs no running Postgres.
      SQLX_OFFLINE=true cargo run -q --manifest-path "$root/agent/Cargo.toml" -p merc -- "$@"
    fi
  )
}

# Prints one value from a mirror node path. $1: path, $2: python expression on "d". Never fails.
mirror_value() {
  [[ -n "${HEDERA_MIRROR_REST_URL:-}" ]] || { echo "unavailable"; return 0; }
  curl -fsS --connect-timeout 5 --max-time 15 "$HEDERA_MIRROR_REST_URL/api/v1/$1" 2>/dev/null \
    | python3 -c "import json,sys; d=json.load(sys.stdin); print($2)" 2>/dev/null || echo "unavailable"
}

[[ $# -gt 0 ]] || { usage >&2; exit 2; }
cmd="$1"
shift

execute=0 mainnet=0 demo=0 build=0 role="" step="" amount="" min_out=""
account="${MERC_FORGE_ACCOUNT:-}"
env_file="${MERC_ENV_FILE:-$root/deploy/.env}"
broadcast_dir="${MERC_BROADCAST_DIR:-$root/contracts/broadcast}"
chain_id=""
extra=()
# Flags that the script itself adds (for the testnet scripts: --skip-simulation).
fixed=()
while (($#)); do
  case "$1" in
    --execute) execute=1 ;;
    --mainnet) mainnet=1 ;;
    --demo) demo=1 ;;
    --build) build=1 ;;
    --account) [[ $# -ge 2 ]] || die "--account needs a name"; account="$2"; shift ;;
    --role) [[ $# -ge 2 ]] || die "--role needs guardian or agent"; role="$2"; shift ;;
    --env-file) [[ $# -ge 2 ]] || die "--env-file needs a path"; env_file="$2"; shift ;;
    --step) [[ $# -ge 2 ]] || die "--step needs stader, liquidity or env"; step="$2"; shift ;;
    --amount) [[ $# -ge 2 ]] || die "--amount needs a number"; amount="$2"; shift ;;
    --min-out) [[ $# -ge 2 ]] || die "--min-out needs a number"; min_out="$2"; shift ;;
    --private-key*|--mnemonic*) die "never pass a key to this script: use a forge keystore (--account NAME)" ;;
    -h|--help) usage; exit 0 ;;
    --) shift; check_extra "$@"; extra=("$@"); break ;;
    *) die "unknown option: $1" ;;
  esac
  shift
done

case "$cmd" in
  deploy|configure|upgrade|run|status|testnet-setup|sim-sell|topics) ;;
  -h|--help|help) usage; exit 0 ;;
  *) usage >&2; die "unknown command: $cmd" ;;
esac

# A keystore name never starts with "-": forge would read such a value as another flag.
if [[ -n "$account" && ! "$account" =~ ^[A-Za-z0-9][A-Za-z0-9._-]*$ ]]; then
  die "--account must be a forge keystore name (letters, digits, dot, underscore, hyphen; the value is not shown)"
fi

[[ -f "$env_file" ]] || die "settings file not found: $env_file (copy deploy/.env.example to deploy/.env)"
# docker-compose.yml loads this same file into the agent container (env_file: MERC_ENV_FILE).
env_file="$(cd "$(dirname "$env_file")" && pwd)/$(basename "$env_file")"
export MERC_ENV_FILE="$env_file"
set -a
# shellcheck disable=SC1090
. "$env_file"
set +a

network="$(tr '[:upper:]' '[:lower:]' <<<"${HEDERA_NETWORK:-testnet}")"
rpc_lower="$(tr '[:upper:]' '[:lower:]' <<<"${HEDERA_JSON_RPC_URL:-}")"
if [[ "$cmd" != status ]]; then
  case "$network" in
    mainnet|testnet|previewnet) ;;
    *) die "HEDERA_NETWORK must be mainnet, testnet or previewnet, not '$network'" ;;
  esac
  # The RPC URL decides where forge sends transactions, so it must agree with HEDERA_NETWORK.
  if [[ "$network" != mainnet && "$rpc_lower" == *mainnet* ]]; then
    die "HEDERA_JSON_RPC_URL looks like mainnet but HEDERA_NETWORK is $network: fix $env_file"
  fi
  if [[ "$network" == mainnet && $mainnet -ne 1 ]]; then
    die "HEDERA_NETWORK is mainnet: pass --mainnet, and only with the human's go-ahead"
  fi
  if ((mainnet)) && [[ "$network" != mainnet ]]; then
    die "--mainnet needs HEDERA_NETWORK=mainnet in $env_file"
  fi
fi

# Stops unless the chain id of the RPC node matches HEDERA_NETWORK (mainnet 295, testnet 296,
# previewnet 297). Reads $network and $HEDERA_JSON_RPC_URL.
check_chain() {
  local want got
  case "$network" in mainnet) want=295 ;; testnet) want=296 ;; *) want=297 ;; esac
  got="$(cast chain-id --rpc-url "$HEDERA_JSON_RPC_URL" 2>/dev/null)" || die "cannot read the chain id from HEDERA_JSON_RPC_URL"
  [[ "$got" == "$want" ]] || die "chain id $got does not match HEDERA_NETWORK=$network (expected $want)"
  chain_id="$got"
}

# The forge commands need an RPC URL, and --execute needs a keystore. With --execute the chain
# id the RPC node reports must match HEDERA_NETWORK.
need_forge() {
  [[ -n "${HEDERA_JSON_RPC_URL:-}" ]] || die "HEDERA_JSON_RPC_URL is not set in $env_file"
  if ((execute)) && [[ -z "$account" ]]; then die "--execute needs a forge keystore: --account NAME"; fi
  if ((execute)); then check_chain; fi
}

# The testnet stand-ins never run on another network, even with --mainnet. The chain id check
# (296) follows with --execute, in need_forge or in the topics command.
need_testnet() {
  [[ "$network" == testnet ]] || die "$cmd runs on testnet only (HEDERA_NETWORK is $network)"
}

# Host-side default. Postgres has no host port in docker-compose.yml, so this only works with
# deploy/docker-compose.test.yml or a database of your own.
export DATABASE_URL="${DATABASE_URL:-postgres://merc:${POSTGRES_PASSWORD:-}@127.0.0.1:5432/merc}"

case "$cmd" in
  deploy)
    need_forge
    # Phase 1, forge: the libraries and the implementation. Neither reaches HTS.
    broadcast_file="$broadcast_dir/Deploy.s.sol/$chain_id/run-latest.json"
    if ((execute)); then rm -f "$broadcast_file"; fi
    run_forge Deploy "" ""
    # Phase 2: the implementation address comes from the chain receipt, never from the local run.
    if ((execute)); then
      impl="$(broadcast_address "$broadcast_file" MercVault)" || impl=""
      [[ "$impl" =~ ^0x[0-9a-fA-F]{40}$ ]] || die "no successful MercVault receipt in $broadcast_file"
      echo "MercVault implementation (from the receipt): $impl"
    else
      impl="0x0000000000000000000000000000000000000001" # placeholder: the dry run sends nothing
      echo "dry run: the implementation address is a placeholder"
    fi
    # Phase 3, cast: the proxy. initialize associates the position NFT through HTS (0x167).
    creation="$(plan_forge Deploy "printProxyCreationCode(address)" "$impl" | awk '$1 == "PROXY_CREATION_CODE" { print $2 }')"
    [[ "$creation" =~ ^0x[0-9a-fA-F]+$ ]] || die "Deploy.s.sol printed no proxy creation code"
    receipt="$(send_tx --create 0 "$creation")"
    if ((execute)); then
      proxy="$(receipt_field "$receipt" contractAddress)" || die "the proxy creation failed"
      [[ "$proxy" =~ ^0x[0-9a-fA-F]{40}$ ]] || die "the proxy creation receipt has no contract address"
      echo "MercVault proxy (VAULT_ADDRESS, from the receipt): $proxy"
    fi
    ;;
  configure)
    need_forge
    case "$role" in
      guardian) sig="printGuardianCalls()" ;;
      agent) sig="printAgentCalls()" ;;
      *) die "configure needs --role guardian or --role agent" ;;
    esac
    # Forge only plans: it prints one "CALL <to> <value> <data>" line per call and sends nothing.
    # Cast sends each call, because setTokenConfig, createShareToken, heartbeat and watchdog reach
    # HTS (0x167) or HSS (0x16b), which have no code on forge's local EVM.
    plan="$(plan_forge Configure "$sig")"
    grep -vE '^[[:space:]]*CALL ' <<<"$plan" | sed 's/^/  /' || true
    mapfile -t planned < <(awk '$1 == "CALL" { print $2 " " $3 " " $4 }' <<<"$plan")
    ((${#planned[@]})) || die "Configure.s.sol planned no call"
    for line in "${planned[@]}"; do
      read -r call_to call_value call_data <<<"$line"
      [[ "$call_to" =~ ^0x[0-9a-fA-F]{40}$ && "$call_value" =~ ^[0-9]+$ && "$call_data" =~ ^0x[0-9a-fA-F]+$ ]] \
        || die "Configure.s.sol printed a call line that is not valid"
      receipt="$(send_tx "$call_to" "$call_value" "$call_data")"
      if ((execute)); then receipt_field "$receipt" transactionHash >/dev/null || die "a configure call failed: stopping"; fi
    done
    ;;
  upgrade)
    need_forge
    run_forge Upgrade "" "${GUARDIAN_EVM_ADDRESS:-}"
    ;;
  testnet-setup)
    need_testnet
    case "$step" in
      stader) sig="deployStader()" ;;
      liquidity) sig="addLiquidity()" ;;
      env) sig="printEnv()"; execute=0; account="" ;; # reads the chain, never sends
      *) die "testnet-setup needs --step stader, liquidity or env" ;;
    esac
    need_forge
    # Forge runs the script on a local EVM where HTS has no code, so the script sends its
    # system-contract calls as low-level calls, and the on-chain simulation is skipped.
    fixed=(--skip-simulation)
    run_forge TestnetSetup "$sig" ""
    ;;
  sim-sell)
    need_testnet
    [[ "$amount" =~ ^[1-9][0-9]*$ ]] || die "sim-sell needs --amount N (whole HBARX, a positive integer)"
    [[ -z "$min_out" || "$min_out" =~ ^[0-9]+$ ]] || die "--min-out must be a whole number of base units"
    need_forge
    export SELL_HBARX="$amount"
    if [[ -n "$min_out" ]]; then export SELL_MIN_WHBAR_OUT="$min_out"; fi
    fixed=(--skip-simulation)
    run_forge TestnetSell "" ""
    ;;
  topics)
    need_testnet
    # merc signs with HEDERA_AGENT_PRIVATE_KEY from the settings file, as the agent does. The key
    # is never printed. With --execute the RPC node must be testnet (chain id 296).
    if ((execute)); then
      [[ -n "${HEDERA_JSON_RPC_URL:-}" ]] || die "HEDERA_JSON_RPC_URL is not set in $env_file"
      check_chain
    fi
    topics_args=(topics create)
    if ((execute)); then
      topics_args+=(--confirm)
      echo "executing: merc ${topics_args[*]}"
    else
      echo "dry run (nothing is sent): merc ${topics_args[*]}"
    fi
    merc "${topics_args[@]}"
    ;;
  run)
    if ((demo)); then
      merc --demo tick --once
      exit 0
    fi
    merc check-config --offline
    tunnel_env="${MERC_TUNNEL_ENV_FILE:-$root/deploy/.env.tunnel}"
    files=(-f "$root/deploy/docker-compose.yml")
    # --build: build the images from this checkout. Default: pull the GHCR images (ADR 0044).
    start=(up -d --pull always)
    if ((build)); then
      files+=(-f "$root/deploy/docker-compose.build.yml")
      start=(up -d --build)
    fi
    if [[ -f "$tunnel_env" ]]; then
      export MERC_TUNNEL_ENV_FILE="$tunnel_env"
      compose=(docker compose "${files[@]}" --profile tunnel --env-file "$env_file" "${start[@]}")
    else
      compose=(docker compose "${files[@]}" -f "$root/deploy/docker-compose.local.yml" --env-file "$env_file" "${start[@]}")
    fi
    if ((execute)); then
      echo "executing: ${compose[*]}"
      "${compose[@]}"
    else
      echo "dry run (nothing started): ${compose[*]}"
    fi
    ;;
  status)
    status=0
    compose=(docker compose -f "$root/deploy/docker-compose.yml" --env-file "$env_file")
    # Postgres is only on the internal db network, so the live check runs inside the agent container.
    if "${compose[@]}" ps --status running --services 2>/dev/null | grep -qx agent; then
      "${compose[@]}" exec -T agent merc check-config || status=1
    else
      echo "agent container is not running: offline config check only"
      merc check-config --offline || status=1
    fi
    "${compose[@]}" ps 2>/dev/null || echo "containers: unavailable"
    echo "agent account ${HEDERA_AGENT_ACCOUNT_ID:-unset} balance (tinybars): $(mirror_value "accounts/${HEDERA_AGENT_ACCOUNT_ID:-0}" 'd["balance"]["balance"]')"
    echo "vault ${VAULT_ADDRESS:-unset} contract id: $(mirror_value "contracts/${VAULT_ADDRESS:-0x}" 'd["contract_id"]')"
    exit "$status"
    ;;
esac
