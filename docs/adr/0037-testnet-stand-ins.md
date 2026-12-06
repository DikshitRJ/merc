# 0037. Testnet stand-ins for Stader and the HBARX pool

- Date: 2026-12-05
- Status: Accepted

## Context

- Stader has no testnet deployment. The testnet "HBARX" tokens are plain tokens with no staking contract.
- The testnet HBARX/WHBAR V2 pool has no liquidity.
- The vault associates HBARX as an HTS token. An ERC-20 mock does not work on a live network.
- Forge runs a script on a local EVM before it sends anything. There, HTS (0x167) and the token facades have no usable code: the relay answers 0xfe. A typed call into them reverts, with or without `--skip-simulation`. A low-level call that fails locally is still recorded as a transaction. A dry run against the testnet RPC showed both facts.
- A top-level transaction value is in weibars. The EVM sees tinybars.

## Decision

- `TestnetStader` implements `IStader` on HTS. It creates its own HBARX token (8 decimals, itself as treasury and supply key). The owner sets R and the unstake delay (at most one day, because the vault collects after one day).
- It keeps one request list for each caller, so vault withdrawal id N is request N - 1. It pays the lower of R at unstake and R now.
- `TestnetSetup.s.sol` has three steps: deploy the stand-in, add the HBARX/WHBAR pool and a wide position, print the `deploy/.env` lines. `TestnetSell.s.sol` sells HBARX through the V2 router. `merc topics create` makes the five HCS topics.
- The scripts send every system-contract call as a low-level call and never branch on its result. A value that only the chain knows (the HBARX token id) is read in a later step.
- Every script refuses a chain id other than 296. `ops.sh` adds a dry run by default, a keystore for `--execute`, and a testnet-only check.
- `MercVault` does not change. The stand-ins are not vault dependencies and are never deployed on mainnet.

## Consequences

- The whole system can run on testnet with real HTS tokens, a real V2 pool and real HCS topics.
- R is set by the owner, so a testnet run shows the mechanism, not the real Stader rate. The real `unStake` and `withdraw` from a contract stay unverified until a mainnet run.
- Setup takes three commands, and the pool step needs the token id of the first.
- Nothing here ran on the live testnet. The tests use mocks and call recorders. The fee amounts and the WHBAR, position manager and refund calls follow the SaucerSwap docs.
- `Configure.s.sol` has the same local EVM limit: its typed calls that reach HTS revert in forge's local run. [ADR 0039](0039-hts-calls-go-out-with-cast.md) fixes it.
