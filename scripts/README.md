# scripts/

One-off operator scripts. They are not part of the agent binary.

| Script (planned) | Does |
|---|---|
| `create_topics` | creates the five HCS topics and prints their ids for `deploy/.env` |
| `measure_flow` | reads HBARX and xSAUCE pool trades from the mirror node and reports sell size and frequency |
| `sim_seller` | sells test HBARX into the testnet band for demos and testnet checks |
| `fund_base` | prints the Base USDC balance and logs a manual top-up to the HCS ledger topic |

Operator script (task 7.1):

| Script | Does |
|---|---|
| `ops.sh deploy` | `forge script Deploy.s.sol` |
| `ops.sh configure --role guardian\|agent` | `forge script Configure.s.sol` (`runGuardian()` or `runAgent()`) |
| `ops.sh upgrade` | `forge script Upgrade.s.sol` as the guardian |
| `ops.sh run [--demo]` | `merc check-config --offline`, then `docker compose up -d --build`; `--demo` runs one fake tick |
| `ops.sh status` | read-only: `merc check-config`, `docker compose ps`, agent balance and vault id from the mirror node |

Options: `--execute`, `--account NAME`, `--mainnet`, `--env-file PATH`, and `-- <extra forge args>`.
- Without `--execute`, `deploy`, `configure`, `upgrade` and `run` only print and simulate. Nothing is sent.
- `--execute` needs a forge keystore (`--account NAME`, made with `cast wallet import`). The script refuses `--private-key`.
- `HEDERA_NETWORK=mainnet` needs `--mainnet`, and `--mainnet` needs `HEDERA_NETWORK=mainnet`. Use it only with the human's go-ahead.
- Extra forge args after `--` pass only from a short allow-list (verbosity, `--legacy`, `--slow`, `--skip-simulation`, gas flags with a number). `--broadcast`, key, keystore and RPC flags are refused.
- The network name must be `mainnet`, `testnet` or `previewnet`. `HEDERA_JSON_RPC_URL` must not name mainnet on another network, and with `--execute` the node's chain id must match (`cast chain-id`).
- `merc` runs from `agent/`, so `PROMPTS_DIR=../prompts` resolves. `run` checks the config with `--offline` because Postgres starts after the check.
- The env file that passes these checks is the file the agent container loads. `ops.sh` exports `MERC_ENV_FILE` (an absolute path) and `deploy/docker-compose.yml` reads it (`env_file`).
- The log lines show `<HEDERA_JSON_RPC_URL>` instead of the RPC URL, which can hold an API key. `--account` takes a keystore name only (letters, digits, `.`, `_`, `-`).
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
