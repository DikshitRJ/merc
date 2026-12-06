//! Graph settings: what to observe, thresholds, limits and HCS topics.
//!
//! The `merc` binary reads the environment and builds a [`GraphConfig`]. This crate never
//! reads environment variables.
//!
//! Imports: `merc-domain` (units, addresses).
//! Exports: [`GraphConfig`], [`Target`], [`Topics`], [`OffchainLimits`], [`RfqConfig`].

use std::collections::BTreeMap;

use merc_domain::{Amount, EvmAddress, Price, Prob, Token};

/// One token the agent quotes and the places Observe reads for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// The token.
    pub token: Token,
    /// Its EVM address (the vault keys its rate by it).
    pub evm: EvmAddress,
    /// Its HTS id (`0.0.n`), for keys and supply on the mirror node.
    pub token_id: String,
    /// The main pool (EVM address).
    pub pool: String,
    /// Contracts whose bytecode hash Observe watches (ids or EVM addresses).
    pub contracts: Vec<String>,
}

/// The HCS topic ids, one per stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topics {
    /// Cards, plans, proof hashes.
    pub decisions: String,
    /// Triage answers and labels.
    pub judgments: String,
    /// Daily books and payments.
    pub ledger: String,
    /// Post-mortems and lessons.
    pub playbook: String,
    /// Watchdog trips, failures, mode changes.
    pub ops: String,
}

/// The off-chain limits (`LIMIT_*`). Guard uses the stricter of these and the vault's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffchainLimits {
    /// Largest buy band, in bps of NAV.
    pub inventory_nav_bps: u16,
    /// Largest loss bound, in bps of NAV.
    pub daily_loss_bps: u16,
    /// A band at or above this size needs the guardian.
    pub guardian_above: Amount,
}

/// Settings of the RFQ desk (`RFQ_*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RfqConfig {
    /// Counter-offers Merc makes before it takes the seller's price or walks away
    /// (`RFQ_MAX_ROUNDS`).
    pub max_rounds: u32,
    /// Seconds a signed quote stays valid (`RFQ_QUOTE_TTL_SECS`).
    pub quote_ttl_secs: u64,
    /// Seconds after which an unanswered RFQ no longer blocks its seller
    /// (`RFQ_SESSION_TTL_SECS`).
    pub session_ttl_secs: u64,
    /// Most one seller may ask to sell of one token in 24 hours, in base units
    /// (`RFQ_DAILY_CAP`).
    pub daily_cap: Amount,
}

/// Settings of the tick graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphConfig {
    /// Tokens to observe.
    pub targets: Vec<Target>,
    /// HCS topics.
    pub topics: Topics,
    /// The vault proxy address.
    pub vault_address: EvmAddress,
    /// EVM chain id (296 testnet, 295 mainnet).
    pub chain_id: u64,
    /// Triage `p` at or above this starts Investigate (`TRIAGE_THRESHOLD`).
    pub triage_threshold: Prob,
    /// A gap of at least this many bps reaches Triage (`TRIAGE_GAP_BPS`).
    pub triage_gap_bps: u32,
    /// Judge `p` within this distance of 0.5 earns a second look (`SECOND_LOOK_BAND`).
    pub second_look_band: Prob,
    /// Second looks per tick (`SECOND_LOOK_MAX`).
    pub second_look_max: u32,
    /// Hours the rate must hold (`JUDGE_HORIZON_HOURS`).
    pub judge_horizon_h: u32,
    /// Plan and Prove attempts per tick (`PROVE_MAX_ATTEMPTS`).
    pub prove_max_attempts: u32,
    /// Loss L the Gate assumes, in bps (the exit slippage bound).
    pub gate_loss_bps: u16,
    /// Margin m, 1e8 (`MARGIN_M_E8`).
    pub margin: Price,
    /// Off-chain limits.
    pub limits: OffchainLimits,
    /// SHA-256 of each prompt file, by name. Goes into every card.
    pub prompt_hashes: BTreeMap<String, String>,
    /// Swaps Observe reads per pool.
    pub swap_window: u32,
    /// RFQ desk settings.
    pub rfq: RfqConfig,
}

impl GraphConfig {
    /// A config with the defaults of `deploy/.env.example`.
    ///
    /// # Panics
    /// Never: the constants are inside the probability range.
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn new(
        targets: Vec<Target>,
        topics: Topics,
        vault_address: EvmAddress,
        chain_id: u64,
    ) -> Self {
        Self {
            targets,
            topics,
            vault_address,
            chain_id,
            triage_threshold: Prob::new(500_000).expect("0.5"),
            triage_gap_bps: 30,
            second_look_band: Prob::new(150_000).expect("0.15"),
            second_look_max: 1,
            judge_horizon_h: 30,
            prove_max_attempts: 3,
            gate_loss_bps: 500,
            margin: Price::new(1_000_000),
            limits: OffchainLimits {
                inventory_nav_bps: 3000,
                daily_loss_bps: 200,
                guardian_above: Amount::new(5_000_000_000_000),
            },
            prompt_hashes: BTreeMap::new(),
            swap_window: 20,
            rfq: RfqConfig {
                max_rounds: 4,
                quote_ttl_secs: 60,
                session_ttl_secs: 600,
                daily_cap: Amount::new(50_000_000_000_000),
            },
        }
    }

    /// The target for `token`.
    #[must_use]
    pub fn target(&self, token: Token) -> Option<&Target> {
        self.targets.iter().find(|t| t.token == token)
    }
}
