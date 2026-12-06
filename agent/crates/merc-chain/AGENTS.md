# merc-chain

Hedera and EVM clients behind traits, and a fake chain for tests.

## Public interface
- Traits: `VaultReader` (rate, limits, NAV), `VaultWriter`, `QuoteSigner`, `HcsPublisher`, `MirrorReader`, `PoolReader` (pool state and swaps), `GuardianScheduler` (scheduled `setBands` for the guardian), `DepositScheduler` (scheduled `deposit()` that a depositor signs). `VaultReader::share_price` has a default that answers `Unsupported`. `&T` implements each trait that `T` implements.
- `vault::AlloyVault` (JSON-RPC relay), `vault::LocalQuoteSigner` (EIP-712, domain `MercVault` version `1`), `vault::quote_digest`, `vault::IMercVault` (generated bindings).
- `mirror::MirrorClient` and the pure parsers `parse_token`, `parse_account`, `parse_transactions`, `parse_contract`, `parse_logs`, `parse_timestamp`.
- `hcs::HieroHcs`: topic submits through hiero-sdk, and `create_topic` (the submit key is the operator key). A topic create never retries.
- `schedule::HieroSchedule`: `ScheduleCreate` of a vault `deposit()` with the depositor as payer (UCP checkout). `schedule::deposit_calldata` is the selector.
- `identity`: pure builders for the ERC-8004 registration file, the merc.eth text records and stats, the HCS-11 profile and the HCS-14 UAID, plus `namehash` and `ens_multicall`. `IdentityClient` sends the ENS records and the ERC-8004 registration.
- `fake::FakeChain` (feature `fake`): fixtures for every trait and a log of write calls in order. `with_nav`, `with_pool` and `set_pool` script NAV and pools.
- `pool::SaucerPool` is the live `PoolReader` side: pool state over JSON-RPC (`slot0`, `liquidity`, `fee`), swaps from the mirror node `Swap` logs. All math is integer (512-bit where needed).
- `GuardianScheduler` has no live client yet. `ChainError::Unsupported` is the answer until the hiero schedule client lands.
- Types: `BandArgs`, `QuoteArgs`, `VaultLimits`, `TxRef`, `ScheduleRef`, `HcsReceipt`, `TokenInfo`, `AccountInfo`, `AccountTx`, `ContractInfo`, `ContractLog`. Error: `ChainError`.

## Structure
- `build.rs` writes `OUT_DIR/imercvault.rs`: `sol!` over `contracts/src/interfaces/IMercVault.sol` without block comments. The Rust lexer nests block comments, and the interface's `/*////*/` banners never close.
- `src/traits.rs`, `src/types.rs`, `src/error.rs`, `src/net.rs` (timeouts and retries), then one file per client.
- `tests/vault.rs` runs `AlloyVault` reads against a local JSON-RPC relay that fails or stalls.
- `tests/mirror.rs` serves `tests/fixtures/mirror/*.json` with axum.

## Rules
- Writers and the signer are only called from the locked tools in `merc-tools`.
- Bindings come from the interface file, never from `contracts/out`. An interface change breaks this build.
- Errors never contain a private key.
- Mirror ids are `[A-Za-z0-9-]` segments joined by dots, at most 64 bytes. `.`, `..` and empty segments fail, so input cannot change the request path.
- A contract revert is `ChainError::Reverted`, also for errors outside `IMercVault`. An ABI decode failure is `ChainError::Decode`. Only transport errors are `ChainError::Rpc`, and only they retry.
- An HCS submit waits for the receipt of every chunk, not only the last one.
- Every network call runs under a `Timeouts` limit. Reads (`rate_of`, `limits`, every mirror GET) retry transient errors (`ChainError::is_transient`) with capped exponential backoff (`RetryPolicy`). Sends and HCS submits never retry.
- Live network tests are `#[ignore]`. CI never sends a transaction.
- `IdentityClient` and `HieroSchedule` need a funded key. Only the human runs them (`merc identity publish`, a live checkout).

## Test
```bash
cd agent
cargo test -p merc-chain --features fake
```

## Links
[docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), [docs/contracts/ABI.md](../../../docs/contracts/ABI.md), [ADR 0020](../../../docs/adr/0020-observe-polling-and-mirror-grpc.md).
