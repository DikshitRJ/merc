# merc-chain

Hedera and EVM clients behind traits, and a fake chain for tests.

## Public interface
- Traits: `VaultReader` (rate, limits, NAV), `VaultWriter`, `QuoteSigner`, `HcsPublisher`, `MirrorReader`, `PoolReader` (pool state and swaps), `GuardianScheduler` (scheduled `setBands` for the guardian). `&T` implements each trait that `T` implements.
- `vault::AlloyVault` (JSON-RPC relay), `vault::LocalQuoteSigner` (EIP-712, domain `MercVault` version `1`), `vault::quote_digest`, `vault::IMercVault` (generated bindings).
- `mirror::MirrorClient` and the pure parsers `parse_token`, `parse_account`, `parse_transactions`, `parse_contract`, `parse_logs`, `parse_timestamp`.
- `hcs::HieroHcs`: topic submits through hiero-sdk.
- `fake::FakeChain` (feature `fake`): fixtures for every trait and a log of write calls in order. `with_nav`, `with_pool` and `set_pool` script NAV and pools.
- `PoolReader` and `GuardianScheduler` have no live client yet. `ChainError::Unsupported` is the answer until the SaucerSwap reader and the hiero schedule client land.
- Types: `BandArgs`, `QuoteArgs`, `VaultLimits`, `TxRef`, `HcsReceipt`, `TokenInfo`, `AccountInfo`, `AccountTx`, `ContractInfo`, `ContractLog`. Error: `ChainError`.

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
- Every network call runs under a `Timeouts` limit. Reads (`rate_of`, `limits`, every mirror GET) retry transient errors (`ChainError::is_transient`) with capped exponential backoff (`RetryPolicy`). Sends and HCS submits never retry.
- Live network tests are `#[ignore]`. CI never sends a transaction.

## Test
```bash
cd agent
cargo test -p merc-chain --features fake
```

## Links
[docs/ARCHITECTURE.md](../../../docs/ARCHITECTURE.md), [docs/contracts/ABI.md](../../../docs/contracts/ABI.md), [ADR 0020](../../../docs/adr/0020-observe-polling-and-mirror-grpc.md).
