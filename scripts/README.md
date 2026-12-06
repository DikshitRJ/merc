# scripts/

One-off operator scripts. They are not part of the agent binary.

Operator script:

| Script | Does |
|---|---|
| `ops.sh deploy` | `forge script Deploy.s.sol` (libraries and implementation), then `cast send --create` (the proxy) |
| `ops.sh configure --role guardian\|agent` | `forge script Configure.s.sol` plans the calls (`printGuardianCalls()` or `printAgentCalls()`), then `cast send` sends each one |
| `ops.sh upgrade` | `forge script Upgrade.s.sol` as the guardian |
| `ops.sh run [--demo] [--build]` | `merc check-config --offline`, then `docker compose up -d --pull always` (the GHCR images). `--build` builds them from this checkout instead (needed until the first release reaches `main`). `--demo` runs one fake tick |
| `ops.sh status` | read-only: `merc check-config`, `docker compose ps`, agent balance and vault id from the mirror node |
| `ops.sh testnet-setup --step stader\|liquidity\|env` | testnet stand-ins: `TestnetSetup.s.sol` (see below) |
| `ops.sh sim-sell --amount N [--min-out N]` | testnet demo seller: `TestnetSell.s.sol` sells N whole test HBARX through the V2 router |
| `ops.sh topics` | testnet: `merc topics create`, the five HCS topics; `--execute` adds `--confirm` |

Options: `--execute`, `--account NAME`, `--mainnet`, `--env-file PATH`, `--step S`, `--amount N`, `--min-out N` and `-- <extra forge args>`.
- Without `--execute`, `deploy`, `configure`, `upgrade`, `run`, `testnet-setup`, `sim-sell` and `topics` only print and simulate. Nothing is sent. `testnet-setup --step env` never sends.
- `--execute` needs a forge keystore (`--account NAME`, made with `cast wallet import`). The script refuses `--private-key`.
- `HEDERA_NETWORK=mainnet` needs `--mainnet`, and `--mainnet` needs `HEDERA_NETWORK=mainnet`. Use it only with the human's go-ahead.
- `deploy` and `configure` send the calls that reach HTS or HSS with `cast send`, because forge runs them on a local EVM where 0x167 and 0x16b have no code ([ADR 0039](../docs/adr/0039-hts-calls-go-out-with-cast.md)). Forge sends only the libraries and the implementation. Cast reads the same keystore (`--account`), asks for its password once for each transaction, and never gets a private key. Without `--execute`, `ops.sh` prints each cast command and sends nothing.
- `deploy --execute` reads the implementation address from the receipt in `contracts/broadcast` (`MERC_BROADCAST_DIR` changes the folder) and the proxy address from the cast receipt. It prints the proxy as `VAULT_ADDRESS`. It stops on a failed receipt.
- Extra forge args after `--` apply to the forge phase of `deploy` only. They pass only from a short allow-list (verbosity, `--legacy`, `--slow`, `--skip-simulation`, gas flags with a number). `--broadcast`, key, keystore and RPC flags are refused.
- The network name must be `mainnet`, `testnet` or `previewnet`. `HEDERA_JSON_RPC_URL` must not name mainnet on another network, and with `--execute` the node's chain id must match (`cast chain-id`).
- `merc` runs from `agent/`, so `PROMPTS_DIR=../prompts` resolves. `run` checks the config with `--offline` because Postgres starts after the check.
- The env file that passes these checks is the file the agent container loads. `ops.sh` exports `MERC_ENV_FILE` (an absolute path) and `deploy/docker-compose.yml` reads it (`env_file`).
- The log lines show `<HEDERA_JSON_RPC_URL>` instead of the RPC URL, which can hold an API key. `--account` takes a keystore name only (letters, digits, `.`, `_`, `-`).
- `testnet-setup`, `sim-sell` and `topics` run on testnet only. A mainnet settings file is refused, with or without `--mainnet`. With `--execute` the RPC node must report chain id 296. The scripts refuse any other chain again.
- `sim-sell --amount` takes a positive integer. `--min-out` takes digits only. Anything else is refused and not echoed.
- Forge scripts that call HTS need `--skip-simulation`: `ops.sh` adds it. It is not enough alone. Forge also runs the script on a local EVM, where 0x167 has no code, so the testnet scripts send every system-contract call as a low-level call and never branch on its result.
- `topics` signs with `HEDERA_AGENT_PRIVATE_KEY` from the settings file, as the agent does. It prints no key. A forge keystore cannot create HCS topics.
- Test: `bash scripts/tests/ops_test.sh` (stub `forge`, `merc`, `docker`, `curl` and `cast`; no network).

Developer script:

| Script | Does |
|---|---|
| `verify.sh` | runs the local gate (CONTRIBUTING.md §10) for the areas a branch changed; `--all` runs every area. `tf finish` calls it |
| `check_proofs.sh [--only text\|axioms] [DIR]` | proof gate: greps `Merc.lean` and `Merc/` for forbidden words, then asks Lean (`scripts/lean/CheckAxioms.lean`) for the axioms of every `Merc` declaration. Run `lake build` first |
| `tests/deploy_test.sh` | agent image layout, compose config and `.env.example` |
| `tests/images_test.sh` | Dockerfile pins and non-root user, `.dockerignore`, compose hardening, `images.yml` permissions |
| `tests/prompts_test.sh` | planner skill shape, data rule in step prompts, locked tool list, schema references |
| `tests/check_proofs_test.sh` | proof gate against cheats in a copy of `proofs/` (real Lean) |

Rules:
- Read settings from `deploy/.env`. Never hard-code keys.
- Default to testnet. Mainnet needs an explicit `--mainnet` flag.

## Testnet stand-ins

Stader has no testnet deployment and the testnet HBARX/WHBAR V2 pool is empty ([ADR 0037](../docs/adr/0037-testnet-stand-ins.md)). Use a funded testnet keystore. Run each command without `--execute` first.

1. `ops.sh testnet-setup --step stader --execute --account NAME` deploys `TestnetStader`, creates its HBARX token and funds it. Put the printed address in `STADER_STAKING_CONTRACT`.
2. `ops.sh testnet-setup --step liquidity --execute --account NAME` associates the tokens, stakes, wraps HBAR, creates and initializes the V2 pool (fee 1500) at R and adds a full-range position.
3. `ops.sh testnet-setup --step env` prints the `deploy/.env` lines. xSAUCE and the SAUCE pool stay empty.
4. `ops.sh topics --execute` creates the five HCS topics. Copy its `HCS_TOPIC_*` lines.
5. Deploy and configure the vault as above, then `ops.sh sim-sell --amount 25 --execute --account NAME` sells test HBARX into the pool.

Settings (commented in `deploy/.env.example`): `TESTNET_STADER_RATE_E8` (130000000), `TESTNET_STADER_DELAY_SECS` (3600, at most one day), `TESTNET_STADER_FUND_HBAR` (1000), `TESTNET_LIQ_HBARX` (500), `TESTNET_SELL_STOCK_HBARX` (100), `TESTNET_TOKEN_FEE_HBAR` (20), `TESTNET_V2_FEE_HBAR` (20).
- A top-level transaction value is in weibars, and the EVM sees tinybars. The scripts convert. The defaults need about 2,500 testnet HBAR: 1,000 for the stand-in, 780 to stake, 650 to wrap and 60 in fees.
- Nothing here has run on the live testnet. The contract and script tests use mocks, and `forge script` dry runs read the real testnet without sending. The live steps wait for a funded keystore.
