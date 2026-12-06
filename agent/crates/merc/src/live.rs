//! The live chain client: one value that serves every chain trait the graph needs.
//!
//! It joins the vault client (alloy), the mirror node client, the HCS publisher (hiero) and the
//! local quote signer, and the `SaucerSwap` V2 pool reader (JSON-RPC for the pool state, the
//! mirror node for swaps). Guardian schedules have no live client yet, so they return
//! [`ChainError::Unsupported`]. The graph then fails the step instead of guessing.
//!
//! [`DepositSide`] is the small client of the UCP checkout: vault reads and scheduled deposits.
//!
//! Imports: `merc-chain` (clients and traits), `merc-domain` (units), `alloy` (provider).
//! Exports: [`LiveChain`], [`connect`], [`DepositSide`], [`deposit_side`].

use std::time::Duration;

use alloy::providers::{ProviderBuilder, RootProvider};
use alloy::signers::local::PrivateKeySigner;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use merc_chain::hcs::HieroHcs;
use merc_chain::mirror::MirrorClient;
use merc_chain::pool::{SaucerPool, swap_from_log};
use merc_chain::schedule::HieroSchedule;
use merc_chain::vault::{AlloyVault, LocalQuoteSigner};
use merc_chain::{
    AccountInfo, AccountTx, BandArgs, ChainError, ContractInfo, ContractLog, DepositScheduler,
    GuardianScheduler, HcsPublisher, HcsReceipt, MirrorReader, PoolReader, QuoteArgs, QuoteSigner,
    ScheduleRef, TokenInfo, TxRef, VaultLimits, VaultReader, VaultWriter,
};
use merc_domain::{Amount, EvmAddress, Hash32, PoolState, Price, SwapEvent};

use crate::settings::{LiveSettings, Settings};

/// The chain clients of the agent, joined.
#[derive(Debug)]
pub struct LiveChain<V> {
    vault: V,
    pool: SaucerPool<RootProvider>,
    mirror: MirrorClient,
    hcs: HieroHcs,
    signer: LocalQuoteSigner,
}

/// Builds the live chain from the settings.
///
/// Call it inside a tokio runtime (the hiero client starts tasks).
///
/// # Errors
/// Returns an error for a bad key, URL or address. The error never contains the key.
pub fn connect(
    settings: &Settings,
    live: &LiveSettings,
) -> Result<LiveChain<impl VaultReader + VaultWriter + use<>>> {
    let key: PrivateKeySigner = live
        .key
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("HEDERA_AGENT_PRIVATE_KEY is not a valid key"))?;
    let url = live
        .rpc_url
        .parse()
        .context("HEDERA_JSON_RPC_URL is not a URL")?;
    let provider = ProviderBuilder::new().wallet(key).connect_http(url);
    let vault = AlloyVault::new(&settings.graph.vault_address, provider)?;
    let tokens: Vec<EvmAddress> = settings
        .graph
        .targets
        .iter()
        .map(|t| t.evm.clone())
        .collect();
    let reader = RootProvider::new_http(
        live.rpc_url
            .parse()
            .context("HEDERA_JSON_RPC_URL is not a URL")?,
    );
    Ok(LiveChain {
        vault,
        pool: SaucerPool::new(reader, &tokens)?,
        mirror: MirrorClient::new(&live.mirror_url, Duration::from_secs(10))?,
        hcs: HieroHcs::new(&live.network, &live.operator, &live.key)?,
        signer: LocalQuoteSigner::from_hex(&live.key)?,
    })
}

/// The deposit side of the UCP checkout: vault reads without a wallet, and the scheduler.
#[derive(Debug)]
pub struct DepositSide {
    vault: AlloyVault<RootProvider>,
    schedule: HieroSchedule,
}

/// Builds the deposit side from the settings.
///
/// Call it inside a tokio runtime (the hiero client starts tasks).
///
/// # Errors
/// Returns an error for a bad key, URL or address. The error never contains the key.
pub fn deposit_side(settings: &Settings, live: &LiveSettings) -> Result<DepositSide> {
    let url = live
        .rpc_url
        .parse()
        .context("HEDERA_JSON_RPC_URL is not a URL")?;
    Ok(DepositSide {
        vault: AlloyVault::new(&settings.graph.vault_address, RootProvider::new_http(url))?,
        schedule: HieroSchedule::new(&live.network, &live.operator, &live.key)?,
    })
}

impl VaultReader for DepositSide {
    fn rate_of(
        &self,
        token: &EvmAddress,
    ) -> impl Future<Output = Result<Price, ChainError>> + Send {
        self.vault.rate_of(token)
    }

    fn limits(&self) -> impl Future<Output = Result<VaultLimits, ChainError>> + Send {
        self.vault.limits()
    }

    fn nav(&self) -> impl Future<Output = Result<Amount, ChainError>> + Send {
        self.vault.nav()
    }

    fn share_price(&self) -> impl Future<Output = Result<Price, ChainError>> + Send {
        self.vault.share_price()
    }
}

impl DepositScheduler for DepositSide {
    fn schedule_deposit(
        &self,
        vault: &EvmAddress,
        depositor: &str,
        amount: Amount,
        expires_at: DateTime<Utc>,
    ) -> impl Future<Output = Result<ScheduleRef, ChainError>> + Send {
        self.schedule
            .schedule_deposit(vault, depositor, amount, expires_at)
    }
}

impl<V: VaultReader> VaultReader for LiveChain<V> {
    fn rate_of(
        &self,
        token: &EvmAddress,
    ) -> impl Future<Output = Result<Price, ChainError>> + Send {
        self.vault.rate_of(token)
    }

    fn limits(&self) -> impl Future<Output = Result<VaultLimits, ChainError>> + Send {
        self.vault.limits()
    }

    fn nav(&self) -> impl Future<Output = Result<Amount, ChainError>> + Send {
        self.vault.nav()
    }

    fn share_price(&self) -> impl Future<Output = Result<Price, ChainError>> + Send {
        self.vault.share_price()
    }
}

impl<V: VaultWriter> VaultWriter for LiveChain<V> {
    fn set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        self.vault.set_bands(token, buy_band, sell_band, proof_hash)
    }

    fn pull_buy_side(
        &self,
        token: &EvmAddress,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        self.vault.pull_buy_side(token)
    }

    fn redeem(
        &self,
        token: &EvmAddress,
        amount: Amount,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        self.vault.redeem(token, amount)
    }

    fn mint_at_value(
        &self,
        token: &EvmAddress,
        underlying: Amount,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        self.vault.mint_at_value(token, underlying)
    }

    fn heartbeat(&self) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        self.vault.heartbeat()
    }

    fn watchdog(&self) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        self.vault.watchdog()
    }
}

impl<V: Send + Sync> QuoteSigner for LiveChain<V> {
    fn sign_quote(
        &self,
        quote: &QuoteArgs,
        vault: &EvmAddress,
        chain_id: u64,
    ) -> impl Future<Output = Result<Vec<u8>, ChainError>> + Send {
        self.signer.sign_quote(quote, vault, chain_id)
    }
}

impl<V: Send + Sync> HcsPublisher for LiveChain<V> {
    fn submit(
        &self,
        topic: &str,
        message: Vec<u8>,
    ) -> impl Future<Output = Result<HcsReceipt, ChainError>> + Send {
        self.hcs.submit(topic, message)
    }
}

impl<V: Send + Sync> MirrorReader for LiveChain<V> {
    fn token_info(
        &self,
        token_id: &str,
    ) -> impl Future<Output = Result<TokenInfo, ChainError>> + Send {
        self.mirror.token_info(token_id)
    }

    fn account_info(
        &self,
        account: &str,
    ) -> impl Future<Output = Result<AccountInfo, ChainError>> + Send {
        self.mirror.account_info(account)
    }

    fn account_transactions(
        &self,
        account: &str,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<AccountTx>, ChainError>> + Send {
        self.mirror.account_transactions(account, limit)
    }

    fn contract_info(
        &self,
        contract: &str,
    ) -> impl Future<Output = Result<ContractInfo, ChainError>> + Send {
        self.mirror.contract_info(contract)
    }

    fn contract_logs(
        &self,
        contract: &str,
        since: chrono::DateTime<chrono::Utc>,
        limit: u32,
    ) -> impl Future<Output = Result<Vec<ContractLog>, ChainError>> + Send {
        self.mirror.contract_logs(contract, since, limit)
    }
}

impl<V: Send + Sync> PoolReader for LiveChain<V> {
    fn pool_state(&self, pool: &str) -> impl Future<Output = Result<PoolState, ChainError>> + Send {
        self.pool.state(pool)
    }

    /// The pool's swaps of the last day from the mirror node, newest first, at most `limit`.
    async fn recent_swaps(&self, pool: &str, limit: u32) -> Result<Vec<SwapEvent>, ChainError> {
        let token_is_0 = self.pool.token_is_0(pool).await?;
        let since = Utc::now()
            .checked_sub_signed(chrono::Duration::days(1))
            .unwrap_or_else(Utc::now);
        let logs = self.mirror.contract_logs(pool, since, 100).await?;
        let mut swaps: Vec<SwapEvent> = logs
            .iter()
            .filter_map(|l| swap_from_log(l, token_is_0))
            .collect();
        swaps.reverse();
        swaps.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
        Ok(swaps)
    }
}

impl<V: Send + Sync> GuardianScheduler for LiveChain<V> {
    fn schedule_set_bands(
        &self,
        _token: &EvmAddress,
        _buy_band: BandArgs,
        _sell_band: BandArgs,
        _proof_hash: Hash32,
    ) -> impl Future<Output = Result<TxRef, ChainError>> + Send {
        std::future::ready(Err(ChainError::Unsupported(
            "guardian schedules need the hiero schedule client",
        )))
    }
}
