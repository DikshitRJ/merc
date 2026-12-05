//! What the public server needs besides the RFQ desk: the reads, the deposits and the identity.
//!
//! The binary has two chains (fake for `--demo`, live) and two embedders (fake, Cloudflare).
//! Small enums join them, so the server code has one type.
//!
//! Imports: `merc-api` (`StoreReads`, `UcpDeposits`, `Services`), `merc-chain` (identity builders),
//! `merc-models` (embedders), [`crate::live`], [`crate::settings`].
//! Exports: [`Front`], [`AnyEmbedder`], [`AnyDeposits`], [`identity`].
//! Functions: [`identity`], [`Front::new`].

use std::sync::Arc;

use anyhow::{Context, Result};
use merc_api::{
    ApiError, Checkout, CheckoutArgs, Deposits, Offer, PayConfig, StoreReads, UcpDeposits,
};
use merc_chain::fake::FakeChain;
use merc_chain::identity::Identity;
use merc_domain::EvmAddress;
use merc_models::fake::FakeEmbedder;
use merc_models::{CloudflareEmbedder, Embedder, ModelError};
use merc_store::Store;
use serde_json::Value;

use crate::live::DepositSide;
use crate::settings::Settings;

/// The embedder of the playbook route.
#[derive(Debug, Clone)]
pub enum AnyEmbedder {
    /// Scripted vectors, for `--demo` and `--fake-models`.
    Fake(FakeEmbedder),
    /// The paid Cloudflare embedder.
    Real(CloudflareEmbedder),
}

impl Embedder for AnyEmbedder {
    async fn embed(&self, text: &str) -> Result<Vec<f32>, ModelError> {
        match self {
            Self::Fake(e) => e.embed(text).await,
            Self::Real(e) => e.embed(text).await,
        }
    }
}

/// The deposit side: a fake chain in demo mode, the live client otherwise.
pub enum AnyDeposits {
    /// `--demo`.
    Fake(UcpDeposits<FakeChain>),
    /// Live.
    Live(UcpDeposits<DepositSide>),
}

impl Deposits for AnyDeposits {
    async fn offer(&self) -> Result<Offer, ApiError> {
        match self {
            Self::Fake(d) => d.offer().await,
            Self::Live(d) => d.offer().await,
        }
    }

    async fn checkout(&self, args: CheckoutArgs) -> Result<Checkout, ApiError> {
        match self {
            Self::Fake(d) => d.checkout(args).await,
            Self::Live(d) => d.checkout(args).await,
        }
    }
}

/// The parts of the public server that are not the RFQ desk.
pub struct Front {
    /// Paid reads from Postgres.
    pub reads: Arc<StoreReads<AnyEmbedder>>,
    /// The deposit offer and checkout.
    pub deposits: Arc<AnyDeposits>,
    /// The ERC-8004 registration file.
    pub registration: Value,
    /// How the read API charges.
    pub pay: PayConfig,
}

impl Front {
    /// Joins the parts.
    #[must_use]
    pub fn new(
        store: Store,
        embedder: AnyEmbedder,
        deposits: AnyDeposits,
        settings: &Settings,
        agent_address: &EvmAddress,
    ) -> Self {
        let identity = identity(settings, agent_address);
        Self {
            reads: Arc::new(StoreReads::new(store, embedder)),
            deposits: Arc::new(deposits),
            registration: merc_chain::identity::registration_file(&identity),
            pay: settings.pay.clone(),
        }
    }
}

/// What Merc says about itself, from the settings.
#[must_use]
pub fn identity(settings: &Settings, agent_address: &EvmAddress) -> Identity {
    let topics = &settings.graph.topics;
    let chain_id = settings.graph.chain_id;
    Identity {
        name: "Merc".to_owned(),
        description: "Merc buys staked HBAR tokens from sellers at a price it can prove is safe."
            .to_owned(),
        ens_name: settings.identity.ens_name.clone(),
        public_url: settings.api.public_url.clone(),
        vault: settings.graph.vault_address.clone(),
        chain_id,
        topics: [
            ("decisions", &topics.decisions),
            ("judgments", &topics.judgments),
            ("ledger", &topics.ledger),
            ("playbook", &topics.playbook),
            ("ops", &topics.ops),
        ]
        .into_iter()
        .map(|(label, id)| (label.to_owned(), id.clone()))
        .collect(),
        agent_address: agent_address.clone(),
        registry: settings
            .identity
            .registry
            .as_ref()
            .map(|address| format!("eip155:{chain_id}:{address}")),
        agent_id: settings.identity.agent_id,
        version: env!("CARGO_PKG_VERSION").to_owned(),
    }
}

/// The agent's EVM address, from its key. In demo mode there is no key: the zero address.
///
/// # Errors
/// Returns an error for a bad key. The error never contains the key.
pub fn agent_address(settings: &Settings) -> Result<EvmAddress> {
    let text = match &settings.live {
        Some(live) => merc_chain::vault::LocalQuoteSigner::from_hex(&live.key)
            .context("HEDERA_AGENT_PRIVATE_KEY is not a valid key")?
            .address(),
        None => format!("0x{}", "0".repeat(40)),
    };
    EvmAddress::parse(&text).context("the agent address is malformed")
}
