#!/usr/bin/env bash
# Integration test for scripts/ops.sh. It puts stub forge, merc, docker and curl on PATH,
# runs the real script, and checks which commands it called. No network, no transaction.
# Usage: scripts/tests/ops_test.sh
set -uo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ops="$here/../ops.sh"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/bin"
log="$tmp/calls.log"
fails=0

# One stub per tool: it logs "name args" and exits with $STUB_EXIT (default 0).
for tool in forge merc docker curl; do
  cat >"$tmp/bin/$tool" <<'STUB'
#!/usr/bin/env bash
echo "$(basename "$0") $*" >>"$STUB_LOG"
if [[ "$(basename "$0")" == curl ]]; then echo '{"balance":{"balance":42},"contract_id":"0.0.7"}'; fi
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
  out="$(env PATH="$tmp/bin:$PATH" STUB_LOG="$log" MERC_BIN="$tmp/bin/merc" "$ops" "$@" 2>&1)"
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

ops_run deploy --env-file "$E" --private-key 0xabc
check "a private key flag is refused" failed
check "a private key flag reaches no tool" not_called "forge"
check "a refused key is not echoed" bash -c "! grep -q 0xabc <<<'$out'"

ops_run configure --env-file "$E" --role guardian
check "configure guardian runs runGuardian" called "--sig runGuardian()"
check "configure guardian sends as the guardian" called "--sender 0x00000000000000000000000000000000000000a1"
ops_run configure --env-file "$E" --role agent --execute --account agent
check "configure agent runs runAgent" called "--sig runAgent()"
ops_run configure --env-file "$E"
check "configure without a role fails" failed

ops_run upgrade --env-file "$E"
check "upgrade runs Upgrade.s.sol as the guardian" called "script/Upgrade.s.sol"

ops_run deploy --env-file "$tmp/mainnet.env" --account deployer --execute
check "mainnet env without --mainnet is refused" failed
check "mainnet refusal sends nothing" not_called "forge"
ops_run deploy --env-file "$E" --mainnet
check "--mainnet on a testnet env is refused" failed
ops_run deploy --env-file "$tmp/mainnet.env" --mainnet
check "mainnet dry run with --mainnet is allowed" succeeded

ops_run deploy --env-file "$tmp/missing.env"
check "a missing env file is named" bash -c "grep -q missing.env <<<'$out'"

ops_run run --env-file "$E"
check "run checks the config first" called "merc check-config"
check "run is a dry run by default" not_called "docker compose"
ops_run run --env-file "$E" --execute
check "run --execute starts the stack" called "up -d --build"
STUB_EXIT=1 ops_run run --env-file "$E" --execute
check "run stops when check-config fails" failed
ops_run run --env-file "$E" --demo
check "run --demo runs one fake tick" called "merc --demo tick --once"
check "run --demo starts no stack" not_called "docker"

ops_run status --env-file "$E"
check "status reads the config" called "merc check-config"
check "status asks the mirror node about the agent" called "https://mirror.example/api/v1/accounts/0.0.1234"
check "status shows the balance" said "42"
check "status never broadcasts or starts anything" bash -c "! grep -qE -- '--broadcast|up -d' '$log'"
check "status never prints the key" bash -c "! grep -q secret-key-value <<<'$out'"

ops_run status --env-file "$here/../../deploy/.env.example"
check "the shipped .env.example loads" succeeded

ops_run
check "no command prints usage and fails" failed
ops_run bogus
check "an unknown command fails" failed

if [[ $fails -ne 0 ]]; then echo "$fails check(s) failed"; exit 1; fi
echo "ops_test: ok"
