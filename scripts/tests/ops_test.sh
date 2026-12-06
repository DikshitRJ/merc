#!/usr/bin/env bash
# Integration test for scripts/ops.sh. It puts stub forge, merc, docker and curl on PATH,
# runs the real script, and checks which commands it called. No network, no transaction.
# Usage: scripts/tests/ops_test.sh
#
# Imports:
# - none
# Exports:
# - none
# Functions:
# - ops_run: Runs the script and captures output and exit code.
# - check: Validates a command and reports success or failure.
# - called: Checks if a string exists in the call log.
# - not_called: Checks if a string does not exist in the call log.
# - failed: Checks if the exit code is non-zero.
# - succeeded: Checks if the exit code is zero.
# - not_said: Checks if a string does not exist in the output.
# - said: Checks if a string exists in the output.
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ops="$here/../ops.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
log="$tmp/calls.log"
fails=0

# One stub per tool: it logs "name args" and exits with $STUB_EXIT (default 0).
for tool in forge merc docker curl cast; do
  cat >"$tmp/bin/$tool" <<'STUB'
#!/usr/bin/env bash
echo "$(basename "$0") $*" >>"$STUB_LOG"
if [[ "$(basename "$0")" == docker ]]; then echo "env MERC_ENV_FILE=${MERC_ENV_FILE:-}" >>"$STUB_LOG"; fi
if [[ "$(basename "$0")" == forge ]]; then
  echo "env SELL_HBARX=${SELL_HBARX:-} SELL_MIN_WHBAR_OUT=${SELL_MIN_WHBAR_OUT:-}" >>"$STUB_LOG"
  # The plan functions print what the real scripts print: one line each, with the log indent.
  case "$*" in
    *"printProxyCreationCode(address)"*) echo "  PROXY_CREATION_CODE 0xc0de01c0de02" ;;
    *"printGuardianCalls()"*)
      echo "  xSAUCE skipped: pool is not set"
      echo "  CALL 0x00000000000000000000000000000000004a3b2d 0 0xaaaa0001"
      echo "  CALL 0x00000000000000000000000000000000004a3b2d 1000000000 0xaaaa0002"
      ;;
    *"printAgentCalls()"*)
      echo "  CALL 0x00000000000000000000000000000000004a3b2d 0 0xbbbb0001"
      echo "  CALL 0x00000000000000000000000000000000004a3b2d 0 0xbbbb0002"
      ;;
  esac
  # A broadcast of Deploy writes the file forge writes: a local guess and the chain receipt differ.
  if [[ "$*" == *"script/Deploy.s.sol"* && "$*" == *"--broadcast"* ]]; then
    f="$MERC_BROADCAST_DIR/Deploy.s.sol/${STUB_CHAIN_ID:-296}/run-latest.json"
    mkdir -p "$(dirname "$f")"
    cat >"$f" <<JSON
{"transactions":[{"hash":"0xaa","transactionType":"CREATE","contractName":"MercVault","contractAddress":"0x00000000000000000000000000000000000010ca"}],
 "receipts":[{"transactionHash":"0xaa","status":"${STUB_IMPL_STATUS:-0x1}","contractAddress":"0x0000000000000000000000000000000000c0ffee"}]}
JSON
  fi
fi
if [[ "$(basename "$0")" == docker && "$*" == *"ps --status running --services"* ]]; then printf '%s' "${STUB_RUNNING:-}"; fi
if [[ "$(basename "$0")" == curl ]]; then echo '{"balance":{"balance":42},"contract_id":"0.0.7"}'; fi
if [[ "$(basename "$0")" == cast ]]; then
  case "$*" in
    "send "*"--create "*) echo "{\"status\":\"${STUB_SEND_STATUS:-0x1}\",\"contractAddress\":\"0x0000000000000000000000000000000000facade\",\"transactionHash\":\"0xbb\"}" ;;
    "send "*) echo "{\"status\":\"${STUB_SEND_STATUS:-0x1}\",\"transactionHash\":\"0xcc\"}" ;;
    *) echo "${STUB_CHAIN_ID:-296}" ;;
  esac
fi
exit "${STUB_EXIT:-0}"
STUB
  chmod +x "$tmp/bin/$tool"
done

cat >"$tmp/testnet.env" <<'ENV'
HEDERA_NETWORK=testnet
HEDERA_JSON_RPC_URL=https://testnet.example/api
HEDERA_MIRROR_REST_URL=https://mirror.example
HEDERA_AGENT_ACCOUNT_ID=0.0.1234
HEDERA_AGENT_PRIVATE_KEY=0xsecret-key-value
VAULT_ADDRESS=0x00000000000000000000000000000000004a3b2d
GUARDIAN_EVM_ADDRESS=0x00000000000000000000000000000000000000a1
AGENT_EVM_ADDRESS=0x00000000000000000000000000000000000000a2
POSTGRES_PASSWORD=pw
ENV
sed 's/testnet$/mainnet/' "$tmp/testnet.env" >"$tmp/mainnet.env"

# Runs ops.sh with the stubs. Sets $out (stdout and stderr) and $code. Clears the call log.
ops_run() {
  : >"$log"
  rm -rf "$tmp/broadcast"
  out="$(env PATH="$tmp/bin:$PATH" STUB_LOG="$log" MERC_BIN="$tmp/bin/merc" MERC_BROADCAST_DIR="$tmp/broadcast" "$ops" "$@" 2>&1)"
  code=$?
}

# Checks one condition. $1: test name, rest: a command that must succeed.
check() {
  local name="$1"
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; echo "$out" | sed 's/^/     | /'; fails=$((fails + 1)); fi
}
# Checks if a string exists in the log file.
# $1: String to find.
# Output: Exit status.
called() { grep -q -- "$1" "$log"; }
# Checks if a string does not exist in the log file.
# $1: String to find.
# Output: Exit status.
not_called() { ! grep -q -- "$1" "$log"; }
# Checks if the exit code is not zero.
# $code: Exit code.
# Output: Exit status.
failed() { [[ $code -ne 0 ]]; }
# Checks if the exit code is zero.
# $code: Exit code.
# Output: Exit status.
succeeded() { [[ $code -eq 0 ]]; }
# Checks if a string does not exist in the output variable.
# $1: String to find.
# Output: Exit status.
not_said() { ! grep -q -- "$1" <<<"$out"; }
# Checks if a string exists in the output variable.
# $1: String to find.
# Output: Exit status.
said() { grep -q -- "$1" <<<"$out"; }

E="$tmp/testnet.env"

ops_run deploy --env-file "$E"
check "deploy is a dry run by default" bash -c "grep -q 'script/Deploy.s.sol' '$log' && ! grep -q -- '--broadcast' '$log'"
check "deploy passes the rpc url from the env file" called "--rpc-url https://testnet.example/api"

ops_run deploy --env-file "$E" --execute
check "deploy --execute without an account fails" failed
check "deploy --execute without an account sends nothing" not_called "forge"

ops_run deploy --env-file "$E" --execute --account deployer
check "deploy --execute --account broadcasts" called "--broadcast"
check "deploy --execute passes the keystore name" called "--account deployer"

# Issue 73: forge deploys only the implementation. The proxy goes out with cast, because
# initialize reaches HTS (0x167), which has no code on forge's local EVM.
ops_run deploy --env-file "$E"
check "deploy dry run sends nothing with cast" not_called "cast send"
check "deploy dry run still plans the proxy creation code" called "--sig printProxyCreationCode(address) 0x0000000000000000000000000000000000000001"
check "deploy dry run says the implementation is a placeholder" said "placeholder"
check "deploy dry run prints the cast command" said "dry run (nothing is sent): cast send"
check "deploy dry run hides the RPC url" not_said "testnet.example"

ops_run deploy --env-file "$E" --execute --account deployer
check "deploy --execute succeeds" succeeded
check "deploy --execute plans the creation code from the receipt address, not the local one" called "printProxyCreationCode(address) 0x0000000000000000000000000000000000c0ffee"
check "deploy --execute never uses the local contract address" not_called "00000000000000000000000000000000000010ca"
check "deploy --execute sends the proxy with cast send --create" called "cast send --rpc-url https://testnet.example/api --json --account deployer --create 0xc0de01c0de02"
check "deploy --execute prints the proxy address from the cast receipt" said "VAULT_ADDRESS, from the receipt): 0x0000000000000000000000000000000000facade"
check "deploy --execute never passes a private key" not_called "private-key"
check "deploy runs forge before cast" bash -c "[[ \$(grep -n 'script/Deploy.s.sol.*--broadcast' '$log' | head -1 | cut -d: -f1) -lt \$(grep -n 'cast send' '$log' | head -1 | cut -d: -f1) ]]"
check "deploy --execute does not hand the broadcast flag to the plan" bash -c "! grep 'printProxyCreationCode' '$log' | grep -q -- '--broadcast'"
STUB_IMPL_STATUS=0x0 ops_run deploy --env-file "$E" --execute --account deployer
check "deploy stops when the implementation receipt failed" failed
check "deploy sends no proxy after a failed implementation" not_called "cast send"
STUB_SEND_STATUS=0x0 ops_run deploy --env-file "$E" --execute --account deployer
check "deploy fails when the proxy creation failed" failed
check "a failed proxy creation prints no VAULT_ADDRESS" not_said "VAULT_ADDRESS, from"

ops_run deploy --env-file "$E" --private-key 0xabc
check "a private key flag is refused" failed
check "a private key flag reaches no tool" not_called "forge"
check "a refused key is not echoed" not_said 0xabc

ops_run configure --env-file "$E" --role guardian
check "configure guardian plans with printGuardianCalls" called "--sig printGuardianCalls()"
check "configure dry run succeeds" succeeded
check "configure dry run sends nothing with cast" not_called "cast send"
check "configure dry run never broadcasts" not_called "--broadcast"
check "configure dry run prints each call" bash -c "[[ \$(grep -c 'dry run (nothing is sent): cast send' <<<'$out') -eq 2 ]]"
check "configure passes the forge log on" said "xSAUCE skipped"
ops_run configure --env-file "$E" --role guardian --execute --account guardian
check "configure --execute succeeds" succeeded
check "configure --execute never lets forge broadcast" not_called "--broadcast"
check "configure --execute never gives forge the keystore" not_called "forge script script/Configure.s.sol.*--account"
check "configure --execute sends the first call with the keystore and no value" called "cast send --rpc-url https://testnet.example/api --json --account guardian 0x00000000000000000000000000000000004a3b2d --data 0xaaaa0001"
check "configure --execute sends the fee call with its value" called "--account guardian --value 1000000000 0x00000000000000000000000000000000004a3b2d --data 0xaaaa0002"
check "configure --execute sends the calls in the planned order" bash -c "[[ \$(grep -n 0xaaaa0001 '$log' | cut -d: -f1) -lt \$(grep -n 0xaaaa0002 '$log' | cut -d: -f1) ]]"
check "configure --execute never passes a private key" not_called "private-key"
check "configure --execute hides the RPC url in the log" not_said "testnet.example"
STUB_SEND_STATUS=0x0 ops_run configure --env-file "$E" --role guardian --execute --account guardian
check "configure stops when a call failed" failed
check "configure does not send the next call after a failure" not_called "0xaaaa0002"
ops_run configure --env-file "$E" --role agent --execute --account agent
check "configure agent plans with printAgentCalls" called "--sig printAgentCalls()"
check "configure agent sends heartbeat then watchdog" bash -c "[[ \$(grep -n 0xbbbb0001 '$log' | cut -d: -f1) -lt \$(grep -n 0xbbbb0002 '$log' | cut -d: -f1) ]]"
ops_run configure --env-file "$E" --role agent
check "configure agent dry run sends nothing" not_called "cast send"
ops_run configure --env-file "$E" --execute --role guardian
check "configure --execute without an account fails" failed
check "configure --execute without an account sends nothing" not_called "cast send"
ops_run configure --env-file "$E"
check "configure without a role fails" failed
STUB_CHAIN_ID=295 ops_run configure --env-file "$E" --role guardian --execute --account guardian
check "configure refuses a chain id that does not match the network" failed
check "configure chain id refusal sends nothing" not_called "cast send"

ops_run upgrade --env-file "$E"
check "upgrade runs Upgrade.s.sol as the guardian" called "script/Upgrade.s.sol"

ops_run deploy --env-file "$tmp/mainnet.env" --account deployer --execute
check "mainnet env without --mainnet is refused" failed
check "mainnet refusal sends nothing" not_called "forge"
ops_run deploy --env-file "$E" --mainnet
check "--mainnet on a testnet env is refused" failed
ops_run deploy --env-file "$tmp/mainnet.env" --mainnet
check "mainnet dry run with --mainnet is allowed" succeeded

# The bypasses a reviewer found: flags after "--", a mainnet RPC URL, a odd network name.
for bad in --broadcast --resume --unlocked --private-key=0xabc --private-keys --mnemonics --session-private-key --account --rpc-url -i; do
  ops_run deploy --env-file "$E" -- "$bad" 0xabc
  check "extra forge arg $bad is refused" failed
  check "extra forge arg $bad reaches no tool" not_called "forge"
  check "extra forge arg $bad is not echoed" not_said 0xabc
done
ops_run deploy --env-file "$E" -- -vvv --legacy --gas-estimate-multiplier 130
check "allowed extra forge args pass" succeeded
check "allowed extra forge args reach forge" called "--legacy --gas-estimate-multiplier 130"
ops_run deploy --env-file "$E" -- 130
check "a bare number after -- is refused" failed

sed 's#^HEDERA_JSON_RPC_URL=.*#HEDERA_JSON_RPC_URL=https://mainnet.hashio.io/api#' "$tmp/testnet.env" >"$tmp/rpc_mainnet.env"
ops_run deploy --env-file "$tmp/rpc_mainnet.env" --execute --account deployer
check "a mainnet RPC URL on a testnet env is refused" failed
check "a mainnet RPC URL refusal sends nothing" not_called "forge"
sed 's/testnet$/Mainnet/' "$tmp/testnet.env" >"$tmp/caps.env"
ops_run deploy --env-file "$tmp/caps.env" --execute --account deployer
check "HEDERA_NETWORK=Mainnet is treated as mainnet" failed
check "HEDERA_NETWORK=Mainnet refusal sends nothing" not_called "forge"
sed 's/testnet$/mainet/' "$tmp/testnet.env" >"$tmp/typo.env"
ops_run deploy --env-file "$tmp/typo.env"
check "an unknown network name is refused" failed
STUB_CHAIN_ID=295 ops_run deploy --env-file "$E" --execute --account deployer
check "a chain id that is not the network is refused" failed
check "a chain id mismatch sends nothing" not_called "forge"

ops_run deploy --env-file "$tmp/missing.env"
check "a missing env file is named" said missing.env

ops_run run --env-file "$E"
check "run checks the config first, offline" called "merc check-config --offline"
check "run is a dry run by default" not_called "docker compose"
ops_run run --env-file "$E" --execute
check "run --execute starts the stack from the GHCR images" called "up -d --pull always"
check "run without a tunnel token file publishes the API on localhost only" called "docker-compose.local.yml"
check "run without a tunnel token file starts no tunnel" not_called "--profile tunnel"
printf 'TUNNEL_TOKEN=tok-secret-value\n' >"$tmp/tunnel.env"
MERC_TUNNEL_ENV_FILE="$tmp/tunnel.env" ops_run run --env-file "$E" --execute
check "run with a tunnel token file starts the tunnel profile" called "--profile tunnel"
check "run with the tunnel publishes no host port" not_called "docker-compose.local.yml"
check "run never prints the tunnel token" not_said tok-secret-value
STUB_EXIT=1 ops_run run --env-file "$E" --execute
check "run stops when check-config fails" failed
ops_run run --env-file "$E" --demo
check "run --demo runs one fake tick" called "merc --demo tick --once"
ops_run run --env-file "$E" --execute --build
check "run --build builds the images from this checkout" called "docker-compose.build.yml"
check "run --build builds instead of pulling" called "up -d --build"
check "run --build pulls nothing" not_called "--pull always"
ops_run run --env-file "$E" --execute
check "run without --build uses no build override" not_called "docker-compose.build.yml"

# Without MERC_BIN: a merc file on PATH is used; without one, cargo runs the agent.
mkdir -p "$tmp/nomerc"
for tool in forge docker curl cast; do cp "$tmp/bin/$tool" "$tmp/nomerc/$tool"; done
cat >"$tmp/nomerc/cargo" <<'STUB'
#!/usr/bin/env bash
echo "cargo $* SQLX_OFFLINE=${SQLX_OFFLINE:-}" >>"$STUB_LOG"
STUB
chmod +x "$tmp/nomerc/cargo"
: >"$log"
out="$(env PATH="$tmp/nomerc:$PATH" STUB_LOG="$log" MERC_BROADCAST_DIR="$tmp/broadcast" "$ops" run --env-file "$E" 2>&1)"; code=$?
check "without a merc binary, run falls back to cargo" called "cargo run -q"
check "the cargo fallback runs check-config" called "check-config --offline"
check "the cargo fallback builds with the sqlx offline cache" called "SQLX_OFFLINE=true"
check "the merc function never calls itself" not_said "command not found"
: >"$log"
out="$(env PATH="$tmp/bin:$PATH" STUB_LOG="$log" MERC_BROADCAST_DIR="$tmp/broadcast" "$ops" run --env-file "$E" 2>&1)"; code=$?
check "a merc binary on PATH is used" called "merc check-config --offline"
check "run --demo starts no stack" not_called "docker"

ops_run status --env-file "$E"
check "status reads the config" called "merc check-config"
check "status checks offline when the agent container is down (Postgres has no host port)" called "merc check-config --offline"
STUB_RUNNING=$'postgres\nagent\n' ops_run status --env-file "$E"
check "status checks the live config inside the running agent container" called "exec -T agent merc check-config"
check "status does not reach Postgres from the host when the agent runs" not_called "^merc check-config"
check "status asks the mirror node about the agent" called "https://mirror.example/api/v1/accounts/0.0.1234"
check "status shows the balance" said "42"
check "status never broadcasts or starts anything" bash -c "! grep -qE -- '--broadcast|up -d' '$log'"
check "status never prints the key" not_said secret-key-value

ops_run status --env-file "$here/../../deploy/.env.example"
check "the shipped .env.example loads" succeeded

# The file that passed the gate is the file the container loads (review-ops.md, finding 2).
ops_run run --env-file "$E" --execute
check "run exports the checked env file to compose" called "env MERC_ENV_FILE=$E"
(cd "$tmp" && ops_run run --env-file testnet.env --execute; echo "$out" >"$tmp/rel.out"; cp "$log" "$tmp/rel.log")
check "a relative env file is exported as an absolute path" grep -q "env MERC_ENV_FILE=$tmp/testnet.env" "$tmp/rel.log"
ops_run run --env-file "$tmp/mainnet.env" --execute
check "run with a mainnet env file and no --mainnet is refused" failed
check "the mainnet refusal starts no container" not_called "docker compose"

# The RPC URL can hold an API key, so the log line does not show it.
ops_run deploy --env-file "$E"
check "the dry run line hides the rpc url" not_said "testnet.example"
check "the dry run line names the placeholder" said "<HEDERA_JSON_RPC_URL>"

# A keystore name that looks like a flag is refused and not echoed.
ops_run deploy --env-file "$E" --execute --account --private-key=0xabc
check "an --account value that starts with a dash is refused" failed
check "a dash account reaches no tool" not_called "forge"
check "a dash account is not echoed" not_said 0xabc
ops_run deploy --env-file "$E" --execute --account "bad name"
check "an --account value with a space is refused" failed

grep -v '^HEDERA_MIRROR_REST_URL=' "$tmp/testnet.env" >"$tmp/nomirror.env"
ops_run status --env-file "$tmp/nomirror.env"
check "status without a mirror url says unavailable" said "unavailable"
check "status without a mirror url has no shell error" not_said "unbound"

# ---- testnet stand-ins: testnet-setup, sim-sell, topics (issue 69)
ops_run testnet-setup --env-file "$E"
check "testnet-setup without --step fails" failed
check "testnet-setup without --step runs no tool" not_called "forge"
ops_run testnet-setup --env-file "$E" --step bogus
check "testnet-setup with an unknown step fails" failed

ops_run testnet-setup --env-file "$E" --step stader
check "testnet-setup stader runs TestnetSetup.s.sol" called "script/TestnetSetup.s.sol"
check "testnet-setup stader runs deployStader()" called "--sig deployStader()"
check "testnet-setup is a dry run by default" not_called "--broadcast"
check "testnet-setup skips the local simulation (HTS has no code there)" called "--skip-simulation"
ops_run testnet-setup --env-file "$E" --step liquidity --execute
check "testnet-setup --execute without an account fails" failed
check "testnet-setup --execute without an account sends nothing" not_called "forge"
ops_run testnet-setup --env-file "$E" --step liquidity --execute --account deployer
check "testnet-setup liquidity --execute broadcasts" called "--broadcast"
check "testnet-setup liquidity runs addLiquidity()" called "--sig addLiquidity()"
check "testnet-setup passes the keystore name" called "--account deployer"
ops_run testnet-setup --env-file "$E" --step env --execute
check "testnet-setup env needs no keystore" succeeded
check "testnet-setup env runs printEnv()" called "--sig printEnv()"
check "testnet-setup env never broadcasts" not_called "--broadcast"
ops_run testnet-setup --env-file "$E" --step stader --private-key 0xabc
check "testnet-setup refuses a private key" failed
check "testnet-setup refused key is not echoed" not_said 0xabc
ops_run testnet-setup --env-file "$tmp/mainnet.env" --step stader --mainnet
check "testnet-setup refuses a mainnet env even with --mainnet" failed
check "testnet-setup mainnet refusal runs no tool" not_called "forge"
ops_run testnet-setup --env-file "$tmp/mainnet.env" --step stader
check "testnet-setup refuses a mainnet env" failed
STUB_CHAIN_ID=295 ops_run testnet-setup --env-file "$E" --step stader --execute --account deployer
check "testnet-setup refuses a chain id that is not 296" failed
check "testnet-setup chain id refusal sends nothing" not_called "forge"
ops_run testnet-setup --env-file "$tmp/rpc_mainnet.env" --step stader
check "testnet-setup refuses a mainnet RPC URL on a testnet env" failed
ops_run testnet-setup --env-file "$E" --step stader -- --broadcast
check "testnet-setup refuses --broadcast after --" failed

ops_run sim-sell --env-file "$E" --amount 25
check "sim-sell runs TestnetSell.s.sol" called "script/TestnetSell.s.sol"
check "sim-sell hands the amount to the script" called "env SELL_HBARX=25 "
check "sim-sell is a dry run by default" not_called "--broadcast"
check "sim-sell skips the local simulation" called "--skip-simulation"
ops_run sim-sell --env-file "$E" --amount 25 --min-out 3000000000
check "sim-sell hands the minimum out to the script" called "SELL_MIN_WHBAR_OUT=3000000000"
ops_run sim-sell --env-file "$E" --amount 25 --execute --account seller
check "sim-sell --execute broadcasts with the keystore" called "--broadcast"
ops_run sim-sell --env-file "$E" --amount 25 --execute
check "sim-sell --execute without an account fails" failed
for bad in "" 0 -5 1.5 abc "1;rm"; do
  ops_run sim-sell --env-file "$E" --amount "$bad"
  check "sim-sell refuses the amount '$bad'" failed
  check "sim-sell amount '$bad' reaches no tool" not_called "forge"
done
ops_run sim-sell --env-file "$E"
check "sim-sell without --amount fails" failed
ops_run sim-sell --env-file "$E" --amount 25 --min-out x
check "sim-sell refuses a minimum that is not a number" failed
ops_run sim-sell --env-file "$tmp/mainnet.env" --amount 25 --mainnet
check "sim-sell refuses mainnet" failed
check "sim-sell mainnet refusal runs no tool" not_called "forge"
STUB_CHAIN_ID=295 ops_run sim-sell --env-file "$E" --amount 25 --execute --account seller
check "sim-sell refuses a chain id that is not 296" failed

ops_run topics --env-file "$E"
check "topics is a dry run by default" called "merc topics create"
check "topics dry run does not confirm" not_called "--confirm"
ops_run topics --env-file "$E" --execute
check "topics --execute confirms" called "merc topics create --confirm"
check "topics checks the chain id first" called "cast chain-id"
check "topics never prints the operator key" not_said secret-key-value
STUB_CHAIN_ID=295 ops_run topics --env-file "$E" --execute
check "topics refuses a chain id that is not 296" failed
check "topics chain id refusal creates nothing" not_called "merc topics"
ops_run topics --env-file "$tmp/mainnet.env" --mainnet --execute
check "topics refuses mainnet" failed
check "topics mainnet refusal creates nothing" not_called "merc topics"
ops_run topics --env-file "$E" --private-key 0xabc
check "topics refuses a private key flag" failed

ops_run
check "no command prints usage and fails" failed
ops_run bogus
check "an unknown command fails" failed

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "ops_test: ok"
