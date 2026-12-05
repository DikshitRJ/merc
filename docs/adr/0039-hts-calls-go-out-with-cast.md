# 0039. HTS and HSS calls go out with cast, not forge

- Date: 2026-12-05
- Status: Accepted

## Context

- Forge runs every call of a script on a local EVM before it sends anything. On Hedera, 0x167 (HTS) and 0x16b (HSS) have no code there. A call that reaches them reverts locally and stops the script. `--skip-simulation` skips the on-chain simulation, not this run ([ADR 0037](0037-testnet-stand-ins.md)).
- These deploy and configure calls reach HTS or HSS: the proxy constructor (`initialize` associates the position NFT), `setTokenConfig` (associates tokens), `createShareToken` (creates mHBAR, needs the HTS fee), `heartbeat` and `watchdog` (schedules, key reads).
- The testnet scripts of ADR 0037 use low-level calls that forge records even when they fail locally. That works for a few calls. It hides the gas estimate and the fee check, and `Configure` and `Deploy` need typed, ordered calls.
- Emulating HTS with hedera-forking would not cover HSS, and it would not price the creation fee.

## Decision

- Forge sends only calls that never reach HTS or HSS: the libraries and the MercVault implementation.
- `Deploy.s.sol` prints the proxy creation code (`printProxyCreationCode(address)`). `Configure.s.sol` prints one `CALL <to> <value> <data>` line for each call (`printGuardianCalls()`, `printAgentCalls()`). The scripts send nothing for these.
- `ops.sh` sends the proxy with `cast send --create` and each configure call with `cast send`. Cast estimates gas on the Hedera relay, where HTS and HSS are real.
- `ops.sh` reads the implementation address from the receipt in the forge broadcast file, and the proxy address from the cast receipt. It never uses an address computed on the local EVM.
- The guards stay: testnet by default, `--mainnet` rules, chain id check, keystore only (no `--private-key`), and a dry run that prints the cast commands and sends nothing.
- `MercVault` does not change. `Upgrade.s.sol` stays on forge: the implementation constructor and `upgradeToAndCall` with empty data never reach HTS.

## Consequences

- `deploy` and `configure` work on Hedera. A test runs each forge phase with nothing at 0x167 and 0x16b.
- Cast asks for the keystore password once for each transaction.
- Extra forge args after `--` apply to the forge phase of `deploy` only.
- Nothing here ran on the live testnet. The tests use mocks and stub tools. Linked library addresses come from forge's local nonce guess. Check them on the first live run.
