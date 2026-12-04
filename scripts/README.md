# scripts/

One-off operator scripts. They are not part of the agent binary.

| Script (planned) | Does |
|---|---|
| `create_topics` | creates the five HCS topics and prints their ids for `deploy/.env` |
| `measure_flow` | reads HBARX and xSAUCE pool trades from the mirror node and reports sell size and frequency |
| `sim_seller` | sells test HBARX into the testnet band for demos and testnet checks |
| `fund_base` | prints the Base USDC balance and logs a manual top-up to the HCS ledger topic |

Developer script:

| Script | Does |
|---|---|
| `verify.sh` | runs the local gate (CONTRIBUTING.md §10) for the areas a branch changed; `--all` runs every area. `tf finish` calls it |

Rules:
- Read settings from `deploy/.env`. Never hard-code keys.
- Default to testnet. Mainnet needs an explicit `--mainnet` flag.
