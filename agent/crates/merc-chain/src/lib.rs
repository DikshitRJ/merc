//! Hedera and EVM clients for Merc behind small async traits.
//!
//! The traits ([`VaultReader`], [`VaultWriter`], [`QuoteSigner`], [`HcsPublisher`],
//! [`MirrorReader`], [`PoolReader`], [`GuardianScheduler`]) are what `merc-tools` and `merc-graph` use. The real clients are the
//! alloy vault bindings in [`vault`], the `SaucerSwap` V2 pool reader in [`pool`], the mirror node REST client in [`mirror`] and the
//! hiero-sdk HCS client in [`hcs`]. `fake::FakeChain` (feature `fake`) serves fixtures and
//! records every call in order, for tests.
//!
//! This crate must not contain trading logic or read environment variables. See
//! `docs/CODEBASE.md` and `agent/crates/merc-chain/AGENTS.md`.
//!
//! Imports: `merc-domain` (units, hashes, addresses), `alloy`, `hiero-sdk`, `reqwest`,
//! `serde`, `chrono`, `thiserror`.
//!
//! Every network call has a timeout ([`Timeouts`]). Reads retry with capped backoff
//! ([`RetryPolicy`]); sends never retry.
//!
//! Exports: the traits above, the call and result types in [`types`], [`ChainError`],
//! [`Timeouts`], [`RetryPolicy`], and
//! the modules [`vault`], [`mirror`], [`hcs`] and `fake`.

mod error;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod hcs;
pub mod identity;
pub mod mirror;
mod net;
pub mod pool;
pub mod schedule;
mod traits;
pub mod types;
pub mod vault;

pub use error::ChainError;
pub use net::{RetryPolicy, Timeouts};
pub use traits::{
    DepositScheduler, GuardianScheduler, HcsPublisher, MirrorReader, PoolReader, QuoteSigner,
    VaultReader, VaultWriter,
};
pub use types::{
    AccountInfo, AccountTx, BandArgs, ContractInfo, ContractLog, HcsReceipt, QuoteArgs,
    ScheduleRef, TokenInfo, TxRef, VaultLimits,
};
