//! The chain traits. Generic code uses them; the fake and real clients implement them.
//!
//! Each method returns a `Send` future so callers can run it on tokio.
//!
//! Imports: `merc-domain` units and pool types, [`crate::types`], [`ChainError`].
//! Exports: [`VaultReader`], [`VaultWriter`], [`QuoteSigner`], [`HcsPublisher`],
//! [`MirrorReader`], [`PoolReader`], [`GuardianScheduler`], [`DepositScheduler`].

use std::future::Future;

use chrono::{DateTime, Utc};
use merc_domain::{Amount, EvmAddress, Hash32, PoolState, Price, SwapEvent};

use crate::ChainError;
use crate::types::{
    AccountInfo, AccountTx, BandArgs, ContractInfo, ContractLog, HcsReceipt, QuoteArgs,
    ScheduleRef, TokenInfo, TxRef, VaultLimits,
};

/// Read-only vault calls (`eth_call`).
pub trait VaultReader: Send + Sync {
    /// The recorded redemption value of `token`, 1e8, rounded down.
    fn rate_of(&self, token: &EvmAddress)
    -> impl Future<Output = Result<Price, ChainError>> + Send;

    /// The current on-chain limits.
    fn limits(&self) -> impl Future<Output = Result<VaultLimits, ChainError>> + Send;

    /// The vault's net asset value in base units of the underlying (`MercVault.nav()`).
    fn nav(&self) -> impl Future<Output = Result<Amount, ChainError>> + Send;

    /// The mHBAR share price, 1e8 (`MercVault.sharePrice()`).
    ///
    /// The default answer is [`ChainError::Unsupported`], so existing readers keep compiling.
    fn share_price(&self) -> impl Future<Output = Result<Price, ChainError>> + Send {
        std::future::ready(Err(ChainError::Unsupported("share price")))
    }
}

/// Vault calls that change state. Only the locked tools in `merc-tools` call these.
pub trait VaultWriter: Send + Sync {
    /// `MercVault.setBands(token, buy, sell, proofHash)`.
    fn set_bands(
        &self,
        token: &EvmAddress,
        buy: BandArgs,
        sell: BandArgs,
        proof_hash: Hash32,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send;

    /// `MercVault.pullBuySide(token)`.
    fn pull_buy_side(
        &self,
        token: &EvmAddress,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send;

    /// `MercVault.redeem(token, amount)`.
    fn redeem(
        &self,
        token: &EvmAddress,
        amount: Amount,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send;

    /// `MercVault.mintAtValue(token, underlyingAmount)`.
    fn mint_at_value(
        &self,
        token: &EvmAddress,
        underlying: Amount,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send;

    /// `MercVault.heartbeat()`.
    fn heartbeat(&self) -> impl Future<Output = Result<TxRef, ChainError>> + Send;

    /// `MercVault.watchdog()`.
    fn watchdog(&self) -> impl Future<Output = Result<TxRef, ChainError>> + Send;
}

/// Signs RFQ quotes with the agent key (EIP-712, domain `MercVault` version `1`).
pub trait QuoteSigner: Send + Sync {
    /// Returns the 65-byte signature of the quote digest for `vault` on `chain_id`.
    fn sign_quote(
        &self,
        quote: &QuoteArgs,
        vault: &EvmAddress,
        chain_id: u64,
    ) -> impl Future<Output = Result<Vec<u8>, ChainError>> + Send;
}

/// Submits messages to HCS topics and waits for consensus.
pub trait HcsPublisher: Send + Sync {
    /// Submits `message` to `topic` and returns once it reached consensus.
    fn submit(
        &self,
        topic: &str,
        message: Vec<u8>,
    ) -> impl Future<Output = Result<HcsReceipt, ChainError>> + Send;
}

/// Mirror node reads.
pub trait MirrorReader: Send + Sync {
    /// Token keys, supply and pause state.
    fn token_info(
        &self,
        token_id: &str,
    ) -> impl Future<Output = Result<TokenInfo, ChainError>> + Send;

    /// Account data.
    fn account_info(
        &self,
        account: &str,
    ) -> impl Future<Output = Result<AccountInfo, ChainError>> + Send;

    /// The first page of an account's transactions, newest first.
    fn account_transactions(
        &self,
        account: &str,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<AccountTx>, ChainError>> + Send;

    /// Contract data with the bytecode hash.
    fn contract_info(
        &self,
        contract: &str,
    ) -> impl Future<Output = Result<ContractInfo, ChainError>> + Send;

    /// Logs of a contract since `since`, oldest first.
    fn contract_logs(
        &self,
        contract: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<ContractLog>, ChainError>> + Send;
}

/// Reads of a DEX pool: its state and the swaps it saw. Observe uses it.
pub trait PoolReader: Send + Sync {
    /// Price, fee and reserves of `pool` now.
    fn pool_state(&self, pool: &str) -> impl Future<Output = Result<PoolState, ChainError>> + Send;

    /// The newest `limit` swaps of `pool`, newest first.
    fn recent_swaps(
        &self,
        pool: &str,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<SwapEvent>, ChainError>> + Send;
}

/// Creates the scheduled transaction that the guardian signs to approve a big move.
///
/// Only the locked tools in `merc-tools` call it, and only after the decision is on HCS.
pub trait GuardianScheduler: Send + Sync {
    /// Schedules `MercVault.setBands(token, buy, sell, proofHash)` for the guardian to sign.
    fn schedule_set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send;
}

/// Creates the scheduled `deposit()` that a depositor signs to join the pool (UCP checkout).
///
/// The depositor is the payer of the schedule, so the vault never holds an unsigned claim on
/// their HBAR. Nothing moves until the depositor signs.
pub trait DepositScheduler: Send + Sync {
    /// Schedules `MercVault.deposit()` with `amount` tinybars of value.
    ///
    /// `depositor` is a Hedera account id (`0.0.n`). The schedule expires at `expires_at`.
    fn schedule_deposit(
        &self,
        vault: &EvmAddress,
        depositor: &str,
        amount: Amount,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<ScheduleRef, ChainError>> + Send;
}

impl<T: DepositScheduler + ?Sized> DepositScheduler for &T {
    fn schedule_deposit(
        &self,
        vault: &EvmAddress,
        depositor: &str,
        amount: Amount,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<ScheduleRef, ChainError>> + Send {
        (**self).schedule_deposit(vault, depositor, amount, expires_at)
    }
}

/// Shared references delegate, so one client can serve several roles.
impl<T: VaultReader + ?Sized> VaultReader for &T {
    fn rate_of(
        &self,
        token: &EvmAddress,
    ) -> impl Future<Output = Result<Price, ChainError>> + Send {
        (**self).rate_of(token)
    }

    fn limits(&self) -> impl Future<Output = Result<VaultLimits, ChainError>> + Send {
        (**self).limits()
    }

    fn nav(&self) -> impl Future<Output = Result<Amount, ChainError>> + Send {
        (**self).nav()
    }

    fn share_price(&self) -> impl Future<Output = Result<Price, ChainError>> + Send {
        (**self).share_price()
    }
}

impl<T: PoolReader + ?Sized> PoolReader for &T {
    fn pool_state(&self, pool: &str) -> impl Future<Output = Result<PoolState, ChainError>> + Send {
        (**self).pool_state(pool)
    }

    fn recent_swaps(
        &self,
        pool: &str,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<SwapEvent>, ChainError>> + Send {
        (**self).recent_swaps(pool, limit)
    }
}

impl<T: GuardianScheduler + ?Sized> GuardianScheduler for &T {
    fn schedule_set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).schedule_set_bands(token, buy_band, sell_band, proof_hash)
    }
}

impl<T: VaultWriter + ?Sized> VaultWriter for &T {
    fn set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).set_bands(token, buy_band, sell_band, proof_hash)
    }

    fn pull_buy_side(
        &self,
        token: &EvmAddress,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).pull_buy_side(token)
    }

    fn redeem(
        &self,
        token: &EvmAddress,
        amount: Amount,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).redeem(token, amount)
    }

    fn mint_at_value(
        &self,
        token: &EvmAddress,
        underlying: Amount,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).mint_at_value(token, underlying)
    }

    fn heartbeat(&self) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).heartbeat()
    }

    fn watchdog(&self) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        (**self).watchdog()
    }
}

impl<T: QuoteSigner + ?Sized> QuoteSigner for &T {
    fn sign_quote(
        &self,
        quote: &QuoteArgs,
        vault: &EvmAddress,
        chain_id: u64,
    ) -> impl Future<Output = Result<Vec<u8>, ChainError>> + Send {
        (**self).sign_quote(quote, vault, chain_id)
    }
}

impl<T: HcsPublisher + ?Sized> HcsPublisher for &T {
    fn submit(
        &self,
        topic: &str,
        message: Vec<u8>,
    ) -> impl Future<Output = Result<HcsReceipt, ChainError>> + Send {
        (**self).submit(topic, message)
    }
}

impl<T: MirrorReader + ?Sized> MirrorReader for &T {
    fn token_info(
        &self,
        token_id: &str,
    ) -> impl Future<Output = Result<TokenInfo, ChainError>> + Send {
        (**self).token_info(token_id)
    }

    fn account_info(
        &self,
        account: &str,
    ) -> impl Future<Output = Result<AccountInfo, ChainError>> + Send {
        (**self).account_info(account)
    }

    fn account_transactions(
        &self,
        account: &str,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<AccountTx>, ChainError>> + Send {
        (**self).account_transactions(account, limit)
    }

    fn contract_info(
        &self,
        contract: &str,
    ) -> impl Future<Output = Result<ContractInfo, ChainError>> + Send {
        (**self).contract_info(contract)
    }

    fn contract_logs(
        &self,
        contract: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<ContractLog>, ChainError>> + Send {
        (**self).contract_logs(contract, since, limit)
    }
}
