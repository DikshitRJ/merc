//! Call arguments and results shared by the chain traits.
//!
//! Imports: `merc-domain` (units, [`Hash32`], [`EvmAddress`], [`TokenKeys`]), `serde`, `chrono`.
//! Exports: [`BandArgs`], [`QuoteArgs`], [`VaultLimits`], [`TxRef`], [`ScheduleRef`],
//! [`HcsReceipt`], [`TokenInfo`], [`AccountInfo`], [`AccountTx`], [`ContractInfo`],
//! [`ContractLog`].

use chrono::{DateTime, Utc};
use merc_domain::{Amount, Bps, EvmAddress, Hash32, Price, TokenKeys};
use serde::{Deserialize, Serialize};

/// One band for `MercVault.setBands`. A zero amount removes the band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BandArgs {
    /// Lower edge, 1e8.
    pub lower: Price,
    /// Upper edge, 1e8.
    pub upper: Price,
    /// Underlying (buy) or token (sell) amount in base units.
    pub amount: Amount,
}

impl BandArgs {
    /// An empty band (removes the side).
    pub const EMPTY: Self = Self {
        lower: Price::new(0),
        upper: Price::new(0),
        amount: Amount::ZERO,
    };
}

/// The fields of `IMercVault.Quote` that the agent signs (EIP-712).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuoteArgs {
    /// The only address that may fill the quote.
    pub seller: EvmAddress,
    /// Token Merc buys.
    pub token: EvmAddress,
    /// Token amount in base units.
    pub amount: Amount,
    /// Price, 1e8.
    pub price: Price,
    /// Bound proved by Lean, 1e8.
    pub bound: Price,
    /// Single-use nonce.
    pub nonce: u64,
    /// Expiry in Unix seconds.
    pub expiry: u64,
    /// Proof hash posted to HCS.
    pub proof_hash: Hash32,
}

/// The vault's on-chain limits (`IMercVault.Limits`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultLimits {
    /// Largest inventory share of NAV.
    pub inventory_nav_bps: Bps,
    /// Largest loss per settle period, share of NAV.
    pub daily_loss_bps: Bps,
    /// Pool discount that trips the watchdog.
    pub max_pool_discount_bps: Bps,
    /// Performance fee on depositor profit.
    pub performance_fee_bps: Bps,
    /// Smallest margin m, 1e8.
    pub min_margin: Price,
    /// Size (HBAR value, tinybars) above which the guardian must approve.
    pub guardian_above: Amount,
    /// Largest outside deposits, tinybars.
    pub deposit_cap: Amount,
    /// NAV below which the vault winds down, tinybars.
    pub wind_down_floor: Amount,
    /// Seconds without a heartbeat before the watchdog trips.
    pub heartbeat_timeout: u32,
    /// Seconds after a heartbeat at which the dead man's switch fires.
    pub dead_man_delay: u32,
    /// Seconds between watchdog runs.
    pub watchdog_interval: u32,
}

/// A sent transaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxRef {
    /// EVM transaction hash or Hedera transaction id.
    pub tx_id: String,
}

/// A scheduled transaction that waits for signatures.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScheduleRef {
    /// Schedule id (`0.0.n`).
    pub schedule_id: String,
    /// When the schedule expires if nobody signs it.
    pub expires_at: DateTime<Utc>,
}

/// Proof that a message reached consensus on a topic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HcsReceipt {
    /// Topic id (`0.0.n`).
    pub topic: String,
    /// Sequence number on the topic.
    pub seq: u64,
    /// Consensus time.
    pub consensus_at: DateTime<Utc>,
}

/// HTS token data from the mirror node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenInfo {
    /// Token id (`0.0.n`).
    pub token_id: String,
    /// Symbol.
    pub symbol: String,
    /// Decimals.
    pub decimals: u32,
    /// Total supply in base units.
    pub total_supply: Amount,
    /// Keys and pause state.
    pub keys: TokenKeys,
}

/// Account data from the mirror node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    /// Account id (`0.0.n`).
    pub account: String,
    /// EVM address, if any.
    pub evm_address: Option<String>,
    /// Creation time.
    pub created_at: Option<DateTime<Utc>>,
    /// HBAR balance in tinybars.
    pub balance: Amount,
}

/// One transaction of an account (first page only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountTx {
    /// Transaction id.
    pub tx_id: String,
    /// Consensus time.
    pub at: DateTime<Utc>,
    /// Transaction type name (`CRYPTOTRANSFER`, ...).
    pub name: String,
    /// Result (`SUCCESS`, ...).
    pub result: String,
    /// Accounts that sent HBAR or tokens in this transaction.
    pub senders: Vec<String>,
}

/// Contract data from the mirror node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractInfo {
    /// Contract id (`0.0.n`).
    pub contract_id: String,
    /// EVM address.
    pub evm_address: String,
    /// SHA-256 of the runtime bytecode.
    pub bytecode_hash: Hash32,
    /// Admin key, if any.
    pub admin_key: Option<String>,
}

/// A raw contract log from the mirror node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractLog {
    /// Transaction hash.
    pub tx_hash: String,
    /// Consensus time.
    pub at: DateTime<Utc>,
    /// Topics as `0x` hex.
    pub topics: Vec<String>,
    /// Data as `0x` hex.
    pub data: String,
}
