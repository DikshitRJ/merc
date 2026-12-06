# Post-merge code review of PR #30 (issue #17)

Reviewed PR #30 (`test: Operator scripts and ignored testnet end-to-end tests`, commits `feat(scripts): add ops.sh for deploy, configure, upgrade, run and status` and `chore(openspec): record task #17`) against `docs/` (`scripts/README.md`, `docs/TESTING.md` §5, `docs/CONTRIBUTING.md`, `docs/contracts/MercVault.md` §9, `deploy/.env.example`) and `openspec/changes/m7-demo/` in `/mnt/Data/merc.worktrees/fix-32-fix-post-merge-review-findings-in-28-29`.

## Findings

### 1. [blocker] `--` pass-through bypasses both the `--execute` gate and the private-key refusal
- **Location**: `scripts/ops.sh:42-45`, `scripts/ops.sh:81-83`
- **What is wrong**: Option parsing stops at `--` (`--) shift; extra=("$@"); break ;;`) and `run_forge()` appends `${extra[@]}` directly to `forge` without inspecting it. Any Forge flag placed after `--` bypasses the `--private-key*|--mnemonic*` check on line 81 and the `--execute` check on line 42.
- **Concrete failing scenario**:
  - `scripts/ops.sh deploy -- --broadcast` (or `-- --resume` or `-- --unlocked`) keeps `execute=0`, prints `dry run (nothing is sent): forge script script/Deploy.s.sol ... --broadcast`, and invokes `forge` with `--broadcast`, sending transactions without `--execute` or `--account`.
  - `scripts/ops.sh deploy -- --private-key 0xabc` (or `-- --private-keys ...`, `-- --mnemonics ...`, `-- --session-private-key ...`, `-- --session-mnemonic ...`) bypasses line 81, echoes `0xabc` to stdout via `forge ${args[*]}`, and passes the raw key on the `forge` command line.

### 2. [blocker] `--mainnet` gate can be bypassed via `HEDERA_JSON_RPC_URL` or non-canonical `HEDERA_NETWORK`
- **Location**: `scripts/ops.sh:38`, `scripts/ops.sh:101-109`
- **What is wrong**: The mainnet guard only checks exact lowercase equality `[[ "$network" == mainnet ]]` on `HEDERA_NETWORK`. It does not inspect `HEDERA_JSON_RPC_URL` (which `run_forge()` actually passes to `forge --rpc-url`) or normalize/validate `HEDERA_NETWORK`.
- **Concrete failing scenario**: If `deploy/.env` leaves `HEDERA_NETWORK=testnet` (the default in `deploy/.env.example:9`) while `HEDERA_JSON_RPC_URL=https://mainnet.hashio.io/api`, or sets `HEDERA_NETWORK=Mainnet`, running `scripts/ops.sh deploy --execute --account deployer` passes the gate without `--mainnet` and broadcasts to Hedera mainnet.

### 3. [major] `ops.sh` runs `merc` in the wrong working directory for `deploy/.env.example` and runs online `check-config` before starting Postgres
- **Location**: `scripts/ops.sh:49-57`, `scripts/ops.sh:138`, `scripts/ops.sh:141`, `scripts/ops.sh:152` (with `deploy/.env.example:115` and `agent/crates/merc/src/runner.rs:53-68`)
- **What is wrong**:
  1. Unlike `run_forge()` (which runs inside `$root/contracts`), `merc()` runs from the caller's working directory. Sourcing `deploy/.env` (`set -a`) exports `PROMPTS_DIR=../prompts` (`deploy/.env.example:115`), which is relative to `agent/`. When `scripts/ops.sh status`, `run`, or `run --demo` is run from the repo root, `merc` resolves `../prompts/tools/scopes.json` outside the repository and fails at `runner.rs:67` (`cannot load tools/scopes.json`).
  2. `scripts/ops.sh:141` runs `merc check-config` (online, without `--offline`) before `docker compose ... up -d --build` (line 145). Because online `check-config` connects to Postgres first (`runner.rs:57`), `ops.sh run --execute` aborts with `cannot connect to Postgres` whenever the Docker stack is not already running. (`ops_test.sh` missed both because it stubs `merc`.)
- **Concrete failing scenario**: Copy `deploy/.env.example` to `deploy/.env` with valid values and run `scripts/ops.sh run --execute` or `scripts/ops.sh status` from the repository root; `merc check-config` fails with `cannot connect to Postgres` (before `docker compose up`) or `cannot load tools/scopes.json` (when Postgres is up and `PROMPTS_DIR=../prompts`).

### 4. [major] OpenSpec task `7.1` / issue `#17` closed without tests or implementation for the `testnet-demo` spec scenario
- **Location**: `openspec/changes/m7-demo/tasks.md:6-10`, `openspec/changes/m7-demo/specs/testnet-demo/spec.md:6-8`, `docs/TESTING.md:31`, `docs/TESTING.md:177`
- **What is wrong**: `tasks.md:6` marks task `7.1` complete (`[x]`) and PR #30 closes `#17`, but `scripts/create_topics`, `scripts/sim_seller`, `scripts/measure_flow`, `agent/crates/merc/tests/testnet_tick.rs`, and `agent/crates/merc/tests/testnet_rfq.rs` were all omitted. Nothing in the repo implements or tests the sole spec scenario `testnet-demo / Testnet story / Seller hits the band` (`WHEN sim_seller sells into the live buy band THEN the HCS card sequence number is earlier than the fill's consensus time`). `scripts/tests/ops_test.sh` covers `ops.sh` with stubs only.
- **Concrete failing scenario**: Running `cargo test -p merc --test testnet_tick -- --ignored` (`docs/TESTING.md:100`) or `scripts/sim_seller` (`docs/TESTING.md:177`, `specs/testnet-demo/spec.md:7`) fails because neither exists, yet task `7.1` is ticked `[x]` and `#17` is closed.

### 5. [minor] `docs/TESTING.md` §5 omits `--execute --account` for `configure`
- **Location**: `docs/TESTING.md:174`
- **What is wrong**: The checklist instructs the operator to run `scripts/ops.sh deploy --execute --account deployer`, then `configure --role guardian` and `configure --role agent`, omitting `--execute --account guardian` and `--execute --account agent`.
- **Concrete failing scenario**: Running `scripts/ops.sh configure --role guardian` and `scripts/ops.sh configure --role agent` as written performs dry runs (`dry run (nothing is sent)`) and leaves the testnet vault unconfigured.

### 6. [minor] `mirror_value` runs `curl` without a timeout
- **Location**: `scripts/ops.sh:60-63`
- **What is wrong**: `curl -fsS "$HEDERA_MIRROR_REST_URL/api/v1/$1"` sets neither `--connect-timeout` nor `--max-time`, violating `docs/CONTRIBUTING.md:162` ("Every network call has a timeout").
- **Concrete failing scenario**: If `$HEDERA_MIRROR_REST_URL` accepts a TCP connection and stalls without responding, `scripts/ops.sh status` hangs indefinitely on line 154 instead of failing over to `unavailable`.

### 7. [minor] `ops_test.sh` interpolates `$out` inside single quotes in `bash -c`
- **Location**: `scripts/tests/ops_test.sh:90`, `scripts/tests/ops_test.sh:112`, `scripts/tests/ops_test.sh:130`
- **What is wrong**: Three checks pass `bash -c "... <<<'$out'"` with `$out` expanded inside double quotes around single quotes instead of using a shell helper like `said()` (line 71).
- **Concrete failing scenario**: Any `ops.sh` output containing an apostrophe `'` (such as line 104's `with the human's go-ahead`) breaks the single-quoted literal inside `bash -c` and fails with a shell syntax error or executes text after the quote.

Counts: 2 blocker, 2 major, 3 minor

## Orchestrator notes

- 1: fixed. Extra forge args after `--` now pass an allow-list (`check_extra`). The refusal never echoes the value.
- 2: fixed. The network name is lower-cased and must be mainnet, testnet or previewnet. A mainnet RPC URL on another network is refused. With `--execute`, `cast chain-id` must match the network.
- 3: fixed. `merc` runs from `agent/`. `run` uses `check-config --offline` because Postgres starts after it.
- 4: not fixed here. The scripts need a funded testnet wallet. `tasks.md` and `docs/TESTING.md` already say they are a follow-up. The finding is correct that the task box is ticked while they are missing.
- 5: fixed in `docs/TESTING.md` section 5.
- 6: fixed. `curl` has `--connect-timeout 5 --max-time 15`.
- 7: fixed. The three checks use `said` and `not_said` helpers.
