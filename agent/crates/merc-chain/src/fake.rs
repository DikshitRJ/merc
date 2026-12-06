//! A fake chain for tests: scripted reads and an ordered log of every call.
//!
//! Graph and tool tests check the log to prove ordering rules, for example that the HCS
//! commit happens before `setBands`. Enabled by the `fake` feature.
//!
//! Imports: the chain traits and types, `merc-domain` units, `chrono`.
//! Exports: [`FakeChain`], [`ChainCall`].

// The fake answers at once, so its async trait methods have nothing to await.
#![allow(clippy::unused_async_trait_impl)]

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Utc};
use merc_domain::{Amount, EvmAddress, Hash32, PoolState, Price, SwapEvent};

use crate::types::{
    AccountInfo, AccountTx, BandArgs, ContractInfo, ContractLog, HcsReceipt, QuoteArgs,
    ScheduleRef, TokenInfo, TxRef, VaultLimits,
};
use crate::{
    ChainError, DepositScheduler, GuardianScheduler, HcsPublisher, MirrorReader, PoolReader,
    QuoteSigner, VaultReader, VaultWriter,
};

/// One call the fake chain received, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainCall {
    /// An HCS message reached consensus.
    HcsSubmit {
        /// Topic id.
        topic: String,
        /// Sequence number.
        seq: u64,
        /// Message bytes.
        message: Vec<u8>,
    },
    /// `setBands`.
    SetBands {
        /// Token.
        token: EvmAddress,
        /// Buy band.
        buy: BandArgs,
        /// Sell band.
        sell: BandArgs,
        /// Proof hash.
        proof_hash: Hash32,
    },
    /// `pullBuySide`.
    PullBuySide {
        /// Token.
        token: EvmAddress,
    },
    /// `redeem`.
    Redeem {
        /// Token.
        token: EvmAddress,
        /// Amount.
        amount: Amount,
    },
    /// `mintAtValue`.
    MintAtValue {
        /// Token.
        token: EvmAddress,
        /// Underlying spent.
        underlying: Amount,
    },
    /// `heartbeat`.
    Heartbeat,
    /// `watchdog`.
    Watchdog,
    /// A quote signature.
    SignQuote {
        /// Quote nonce.
        nonce: u64,
    },
    /// A scheduled `deposit()` for a depositor to sign.
    ScheduleDeposit {
        /// Vault address.
        vault: EvmAddress,
        /// Depositor account id, the payer of the schedule.
        depositor: String,
        /// Value in tinybars.
        amount: Amount,
        /// Schedule expiry.
        expires_at: DateTime<Utc>,
    },
    /// A scheduled `setBands` for the guardian to sign.
    ScheduleSetBands {
        /// Token.
        token: EvmAddress,
        /// Buy band.
        buy: BandArgs,
        /// Sell band.
        sell: BandArgs,
        /// Proof hash.
        proof_hash: Hash32,
    },
}

/// Mutable state behind the fake.
#[derive(Debug, Default)]
struct State {
    calls: Vec<ChainCall>,
    rates: HashMap<String, Price>,
    limits: Option<VaultLimits>,
    nav: Option<Amount>,
    share_price: Option<Price>,
    pools: HashMap<String, (PoolState, Vec<SwapEvent>)>,
    hcs_seq: HashMap<String, u64>,
    tokens: HashMap<String, TokenInfo>,
    accounts: HashMap<String, (AccountInfo, Vec<AccountTx>)>,
    contracts: HashMap<String, (ContractInfo, Vec<ContractLog>)>,
    fail_writes: Option<String>,
    operator: Option<String>,
    clock: Option<DateTime<Utc>>,
}

/// A scripted chain. Cheap to share behind an `Arc`.
#[derive(Debug, Default)]
pub struct FakeChain {
    state: Mutex<State>,
}

impl FakeChain {
    /// An empty fake chain.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Locks the state; a poisoned lock still yields the data (tests only).
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets the rate `rate_of(token)` returns.
    #[must_use]
    pub fn with_rate(self, token: &EvmAddress, rate: Price) -> Self {
        self.state()
            .rates
            .insert(token.as_str().to_lowercase(), rate);
        self
    }

    /// Sets the limits `limits()` returns.
    #[must_use]
    pub fn with_limits(self, limits: VaultLimits) -> Self {
        self.state().limits = Some(limits);
        self
    }

    /// Sets the NAV `nav()` returns.
    #[must_use]
    pub fn with_nav(self, nav: Amount) -> Self {
        self.state().nav = Some(nav);
        self
    }

    /// Sets the operator account. A scheduled deposit with it as payer fails, like on Hedera.
    #[must_use]
    pub fn with_operator(self, account: &str) -> Self {
        self.state().operator = Some(account.to_owned());
        self
    }

    /// Sets the share price `share_price()` returns, 1e8.
    #[must_use]
    pub fn with_share_price(self, price: Price) -> Self {
        self.state().share_price = Some(price);
        self
    }

    /// Adds a pool and its recent swaps (newest first) for the pool reads.
    #[must_use]
    pub fn with_pool(self, state: PoolState, swaps: Vec<SwapEvent>) -> Self {
        self.set_pool(state, swaps);
        self
    }

    /// Replaces a pool's state and swaps, for tests that move the market between ticks.
    pub fn set_pool(&self, state: PoolState, swaps: Vec<SwapEvent>) {
        self.state()
            .pools
            .insert(state.address.to_lowercase(), (state, swaps));
    }

    /// Adds a token for `token_info`.
    #[must_use]
    pub fn with_token(self, info: TokenInfo) -> Self {
        self.state().tokens.insert(info.token_id.clone(), info);
        self
    }

    /// Adds an account and its transactions.
    #[must_use]
    pub fn with_account(self, info: AccountInfo, txs: Vec<AccountTx>) -> Self {
        self.state()
            .accounts
            .insert(info.account.clone(), (info, txs));
        self
    }

    /// Adds a contract and its logs, keyed by contract id and EVM address.
    #[must_use]
    pub fn with_contract(self, info: ContractInfo, logs: Vec<ContractLog>) -> Self {
        let mut state = self.state();
        state.contracts.insert(
            info.evm_address.to_lowercase(),
            (info.clone(), logs.clone()),
        );
        state
            .contracts
            .insert(info.contract_id.clone(), (info, logs));
        drop(state);
        self
    }

    /// Fixes the consensus time HCS receipts report.
    #[must_use]
    pub fn with_clock(self, at: DateTime<Utc>) -> Self {
        self.state().clock = Some(at);
        self
    }

    /// Makes every later state-changing call fail with `reason` (HCS included).
    pub fn fail_writes(&self, reason: &str) {
        self.state().fail_writes = Some(reason.to_owned());
    }

    /// Every call so far, in order.
    #[must_use]
    pub fn calls(&self) -> Vec<ChainCall> {
        self.state().calls.clone()
    }

    /// Records a write, or fails it when scripted to.
    fn write(&self, call: ChainCall) -> Result<TxRef, ChainError> {
        let mut state = self.state();
        if let Some(reason) = &state.fail_writes {
            return Err(ChainError::Fake(reason.clone()));
        }
        state.calls.push(call);
        Ok(TxRef {
            tx_id: format!("0xfake{:04}", state.calls.len()),
        })
    }
}

impl VaultReader for FakeChain {
    async fn rate_of(&self, token: &EvmAddress) -> Result<Price, ChainError> {
        self.state()
            .rates
            .get(&token.as_str().to_lowercase())
            .copied()
            .ok_or_else(|| ChainError::Fake(format!("no rate for {token}")))
    }

    async fn limits(&self) -> Result<VaultLimits, ChainError> {
        self.state()
            .limits
            .ok_or_else(|| ChainError::Fake("no limits".to_owned()))
    }

    async fn nav(&self) -> Result<Amount, ChainError> {
        self.state()
            .nav
            .ok_or_else(|| ChainError::Fake("no nav".to_owned()))
    }

    async fn share_price(&self) -> Result<Price, ChainError> {
        self.state()
            .share_price
            .ok_or_else(|| ChainError::Fake("no share price".to_owned()))
    }
}

impl DepositScheduler for FakeChain {
    async fn schedule_deposit(
        &self,
        vault: &EvmAddress,
        depositor: &str,
        amount: Amount,
        expires_at: DateTime<Utc>,
    ) -> Result<ScheduleRef, ChainError> {
        if self.state().operator.as_deref() == Some(depositor) {
            return Err(ChainError::InvalidInput("depositor account"));
        }
        self.write(ChainCall::ScheduleDeposit {
            vault: vault.clone(),
            depositor: depositor.to_owned(),
            amount,
            expires_at,
        })?;
        Ok(ScheduleRef {
            schedule_id: format!(
                "0.0.{}",
                7_000_000_usize.saturating_add(self.state().calls.len())
            ),
            expires_at,
        })
    }
}

impl PoolReader for FakeChain {
    async fn pool_state(&self, pool: &str) -> Result<PoolState, ChainError> {
        self.state()
            .pools
            .get(&pool.to_lowercase())
            .map(|(state, _)| state.clone())
            .ok_or_else(|| ChainError::Fake(format!("no pool {pool}")))
    }

    async fn recent_swaps(&self, pool: &str, limit: u32) -> Result<Vec<SwapEvent>, ChainError> {
        let state = self.state();
        let (_, swaps) = state
            .pools
            .get(&pool.to_lowercase())
            .ok_or_else(|| ChainError::Fake(format!("no pool {pool}")))?;
        Ok(swaps
            .iter()
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .cloned()
            .collect())
    }
}

impl GuardianScheduler for FakeChain {
    async fn schedule_set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> Result<TxRef, ChainError> {
        self.write(ChainCall::ScheduleSetBands {
            token: token.clone(),
            buy: buy_band,
            sell: sell_band,
            proof_hash,
        })
    }
}

impl VaultWriter for FakeChain {
    async fn set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> Result<TxRef, ChainError> {
        self.write(ChainCall::SetBands {
            token: token.clone(),
            buy: buy_band,
            sell: sell_band,
            proof_hash,
        })
    }

    async fn pull_buy_side(&self, token: &EvmAddress) -> Result<TxRef, ChainError> {
        self.write(ChainCall::PullBuySide {
            token: token.clone(),
        })
    }

    async fn redeem(&self, token: &EvmAddress, amount: Amount) -> Result<TxRef, ChainError> {
        self.write(ChainCall::Redeem {
            token: token.clone(),
            amount,
        })
    }

    async fn mint_at_value(
        &self,
        token: &EvmAddress,
        underlying: Amount,
    ) -> Result<TxRef, ChainError> {
        self.write(ChainCall::MintAtValue {
            token: token.clone(),
            underlying,
        })
    }

    async fn heartbeat(&self) -> Result<TxRef, ChainError> {
        self.write(ChainCall::Heartbeat)
    }

    async fn watchdog(&self) -> Result<TxRef, ChainError> {
        self.write(ChainCall::Watchdog)
    }
}

impl QuoteSigner for FakeChain {
    async fn sign_quote(
        &self,
        quote: &QuoteArgs,
        _vault: &EvmAddress,
        _chain_id: u64,
    ) -> Result<Vec<u8>, ChainError> {
        self.write(ChainCall::SignQuote { nonce: quote.nonce })?;
        let mut sig = vec![0_u8; 65];
        if let Some(head) = sig.get_mut(..8) {
            head.copy_from_slice(&quote.nonce.to_be_bytes());
        }
        Ok(sig)
    }
}

impl HcsPublisher for FakeChain {
    async fn submit(&self, topic: &str, message: Vec<u8>) -> Result<HcsReceipt, ChainError> {
        let mut state = self.state();
        if let Some(reason) = &state.fail_writes {
            return Err(ChainError::Fake(reason.clone()));
        }
        let seq = state
            .hcs_seq
            .entry(topic.to_owned())
            .and_modify(|s| *s = s.saturating_add(1))
            .or_insert(1);
        let seq = *seq;
        let consensus_at = state.clock.unwrap_or_else(Utc::now);
        state.calls.push(ChainCall::HcsSubmit {
            topic: topic.to_owned(),
            seq,
            message,
        });
        Ok(HcsReceipt {
            topic: topic.to_owned(),
            seq,
            consensus_at,
        })
    }
}

impl MirrorReader for FakeChain {
    async fn token_info(&self, token_id: &str) -> Result<TokenInfo, ChainError> {
        self.state()
            .tokens
            .get(token_id)
            .cloned()
            .ok_or_else(|| ChainError::Fake(format!("no token {token_id}")))
    }

    async fn account_info(&self, account: &str) -> Result<AccountInfo, ChainError> {
        self.state()
            .accounts
            .get(account)
            .map(|(info, _)| info.clone())
            .ok_or_else(|| ChainError::Fake(format!("no account {account}")))
    }

    async fn account_transactions(
        &self,
        account: &str,
        limit: u32,
    ) -> Result<Vec<AccountTx>, ChainError> {
        let state = self.state();
        let (_, txs) = state
            .accounts
            .get(account)
            .ok_or_else(|| ChainError::Fake(format!("no account {account}")))?;
        Ok(txs
            .iter()
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .cloned()
            .collect())
    }

    async fn contract_info(&self, contract: &str) -> Result<ContractInfo, ChainError> {
        self.state()
            .contracts
            .get(&contract.to_lowercase())
            .map(|(info, _)| info.clone())
            .ok_or_else(|| ChainError::Fake(format!("no contract {contract}")))
    }

    async fn contract_logs(
        &self,
        contract: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<ContractLog>, ChainError> {
        let state = self.state();
        let (_, logs) = state
            .contracts
            .get(&contract.to_lowercase())
            .ok_or_else(|| ChainError::Fake(format!("no contract {contract}")))?;
        Ok(logs
            .iter()
            .filter(|l| l.at >= since)
            .take(usize::try_from(limit).unwrap_or(usize::MAX))
            .cloned()
            .collect())
    }
}
#[cfg(test)]
mod tests {
    use merc_domain::{Bps, Side};

    use super::*;

    fn pool(address: &str) -> PoolState {
        PoolState {
            address: address.to_owned(),
            price: Price::new(130_000_000),
            fee_bps: Bps::new(30).unwrap(),
            reserve_token: Amount::new(1_000),
            reserve_underlying: Amount::new(1_300),
        }
    }

    fn swap(tx: &str) -> SwapEvent {
        SwapEvent {
            tx_id: tx.to_owned(),
            account: "0.0.1".to_owned(),
            side: Side::Sell,
            amount: Amount::new(5),
            price: Price::new(129_000_000),
            at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn pool_nav_and_schedule_are_scripted_and_logged() {
        let chain = FakeChain::new()
            .with_nav(Amount::new(77))
            .with_pool(pool("0xAbC"), vec![swap("a"), swap("b")]);
        assert_eq!(chain.nav().await.unwrap(), Amount::new(77));
        assert_eq!(chain.pool_state("0xabc").await.unwrap().address, "0xAbC");
        assert_eq!(chain.recent_swaps("0xABC", 1).await.unwrap().len(), 1);
        assert!(chain.pool_state("0xdef").await.is_err());

        let token = EvmAddress::parse(&format!("0x{}", "11".repeat(20))).unwrap();
        chain
            .schedule_set_bands(&token, BandArgs::EMPTY, BandArgs::EMPTY, Hash32([3; 32]))
            .await
            .unwrap();
        assert!(matches!(
            chain.calls().as_slice(),
            [ChainCall::ScheduleSetBands { proof_hash, .. }] if *proof_hash == Hash32([3; 32])
        ));
    }

    #[tokio::test]
    async fn deposit_schedule_and_share_price_are_scripted() {
        let chain = FakeChain::new().with_share_price(Price::new(110_000_000));
        assert_eq!(chain.share_price().await.unwrap(), Price::new(110_000_000));

        let vault = EvmAddress::parse(&format!("0x{}", "22".repeat(20))).unwrap();
        let expiry = DateTime::from_timestamp(1_765_000_600, 0).unwrap();
        let schedule = chain
            .schedule_deposit(&vault, "0.0.1234", Amount::new(2_000_000_000_000), expiry)
            .await
            .unwrap();
        assert!(schedule.schedule_id.starts_with("0.0."));
        assert_eq!(schedule.expires_at, expiry);
        assert!(matches!(
            chain.calls().as_slice(),
            [ChainCall::ScheduleDeposit { depositor, amount, .. }]
                if depositor == "0.0.1234" && amount.get() == 2_000_000_000_000
        ));
    }
}
