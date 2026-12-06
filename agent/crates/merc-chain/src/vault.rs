//! `MercVault` over JSON-RPC: alloy bindings, the vault client and the quote signer.
//!
//! The bindings come from `contracts/src/interfaces/IMercVault.sol` through `sol!`, so a
//! change to the interface breaks this build instead of a live call. `build.rs` copies the
//! file without block comments, which the Rust lexer cannot read.
//!
//! Imports: `alloy` (`sol!`, provider, local signer, EIP-712), `merc-domain` units,
//! [`crate::types`], `traits`.
//! Exports: [`IMercVault`] (generated), [`AlloyVault`], [`LocalQuoteSigner`],
//! [`quote_digest`].

use std::str::FromStr;

use alloy::primitives::{Address, B256, U256};
use alloy::providers::Provider;
use alloy::signers::Signer;
use alloy::signers::local::PrivateKeySigner;
use alloy::sol_types::{Eip712Domain, SolStruct, eip712_domain};
use merc_domain::{Amount, Bps, EvmAddress, Hash32, Price};

use crate::ChainError;
use crate::net::{RetryPolicy, Timeouts, retry_read, within};
use crate::traits::{QuoteSigner, VaultReader, VaultWriter};
use crate::types::{BandArgs, QuoteArgs, TxRef, VaultLimits};

/// Bindings generated from `IMercVault.sol` by `build.rs` and `sol!`.
#[allow(
    missing_docs,
    clippy::pub_underscore_fields,
    clippy::too_many_arguments,
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]
mod bindings {
    include!(concat!(env!("OUT_DIR"), "/imercvault.rs"));
}

pub use bindings::IMercVault;

/// Parses an [`EvmAddress`] into an alloy [`Address`].
fn address(a: &EvmAddress) -> Result<Address, ChainError> {
    Address::from_str(a.as_str()).map_err(|_| ChainError::InvalidInput("evm address"))
}

/// A `U256` that must fit in `u128`.
fn small(v: U256, what: &str) -> Result<u128, ChainError> {
    u128::try_from(v).map_err(|_| ChainError::Decode(format!("{what} does not fit in u128")))
}

/// A bps value from the vault, checked against 10,000.
fn bps(v: u16) -> Result<Bps, ChainError> {
    Bps::new(v).map_err(|e| ChainError::Decode(e.to_string()))
}

impl From<BandArgs> for IMercVault::Band {
    fn from(b: BandArgs) -> Self {
        Self {
            lower: b.lower.get(),
            upper: b.upper.get(),
            amount: U256::from(b.amount.get()),
        }
    }
}

impl TryFrom<IMercVault::Limits> for VaultLimits {
    type Error = ChainError;

    fn try_from(l: IMercVault::Limits) -> Result<Self, ChainError> {
        Ok(Self {
            inventory_nav_bps: bps(l.inventoryNavBps)?,
            daily_loss_bps: bps(l.dailyLossBps)?,
            max_pool_discount_bps: bps(l.maxPoolDiscountBps)?,
            performance_fee_bps: bps(l.performanceFeeBps)?,
            min_margin: Price::new(l.minMargin),
            guardian_above: Amount::new(small(l.guardianAbove, "guardianAbove")?),
            deposit_cap: Amount::new(small(l.depositCap, "depositCap")?),
            wind_down_floor: Amount::new(small(l.windDownFloor, "windDownFloor")?),
            heartbeat_timeout: l.heartbeatTimeout,
            dead_man_delay: l.deadManDelay,
            watchdog_interval: l.watchdogInterval,
        })
    }
}

/// The `IMercVault.Quote` struct of `quote`.
///
/// # Errors
/// Returns [`ChainError::InvalidInput`] for a bad address.
pub fn sol_quote(quote: &QuoteArgs) -> Result<IMercVault::Quote, ChainError> {
    Ok(IMercVault::Quote {
        seller: address(&quote.seller)?,
        token: address(&quote.token)?,
        amount: U256::from(quote.amount.get()),
        price: quote.price.get(),
        bound: quote.bound.get(),
        nonce: quote.nonce,
        expiry: quote.expiry,
        proofHash: B256::from(quote.proof_hash.0),
    })
}

/// The EIP-712 domain of the vault: name `MercVault`, version `1`.
fn domain(vault: Address, chain_id: u64) -> Eip712Domain {
    eip712_domain! {
        name: "MercVault",
        version: "1",
        chain_id: chain_id,
        verifying_contract: vault,
    }
}

/// The digest `IMercVault.quoteDigest` returns for `quote`.
///
/// # Errors
/// Returns [`ChainError::InvalidInput`] for a bad address.
pub fn quote_digest(
    quote: &QuoteArgs,
    vault: &EvmAddress,
    chain_id: u64,
) -> Result<Hash32, ChainError> {
    let digest = sol_quote(quote)?.eip712_signing_hash(&domain(address(vault)?, chain_id));
    Ok(Hash32(digest.0))
}

/// Maps an alloy error to a [`ChainError`].
///
/// - A revert is [`ChainError::Reverted`], with the decoded vault error, the `Error(string)`
///   or `Panic` reason, or the raw revert data. A revert is final, so reads must not retry it.
/// - An ABI decode failure or an empty answer is [`ChainError::Decode`]. It is final too.
/// - Anything else is a transport problem: [`ChainError::Rpc`], which reads may retry.
fn rpc(e: &alloy::contract::Error) -> ChainError {
    if let Some(decoded) = e.as_decoded_interface_error::<IMercVault::IMercVaultErrors>() {
        return ChainError::Reverted {
            tx: String::new(),
            reason: format!("{decoded:?}"),
        };
    }
    if let Some(data) = e.as_revert_data() {
        let reason = alloy::sol_types::decode_revert_reason(&data)
            .unwrap_or_else(|| format!("revert data {data}"));
        return ChainError::Reverted {
            tx: String::new(),
            reason,
        };
    }
    match e {
        alloy::contract::Error::ZeroData(..) | alloy::contract::Error::AbiError(_) => {
            ChainError::Decode(e.to_string())
        }
        _ => ChainError::Rpc(e.to_string()),
    }
}

/// The gas limit of a send whose estimate failed. It covers a band mint with its HTS NFT.
pub const FALLBACK_GAS: u64 = 3_000_000;

/// The gas limit to send with: the estimate plus 20%, or [`FALLBACK_GAS`] without one.
#[must_use]
pub fn gas_limit(estimate: Option<u64>) -> u64 {
    estimate.map_or(FALLBACK_GAS, |gas| {
        gas.saturating_add(gas.checked_div(5).unwrap_or(0))
    })
}

/// The vault client over an alloy provider (Hedera JSON-RPC relay).
///
/// Reads retry transient errors. Sends never retry. Every call has a timeout.
#[derive(Debug, Clone)]
pub struct AlloyVault<P> {
    vault: IMercVault::IMercVaultInstance<P>,
    timeouts: Timeouts,
    retry: RetryPolicy,
}

impl<P: Provider + Clone> AlloyVault<P> {
    /// A client for the vault at `vault`. The provider holds the agent's signing wallet.
    ///
    /// # Errors
    /// Returns [`ChainError::InvalidInput`] for a bad address.
    pub fn new(vault: &EvmAddress, provider: P) -> Result<Self, ChainError> {
        Ok(Self {
            vault: IMercVault::new(address(vault)?, provider),
            timeouts: Timeouts::default(),
            retry: RetryPolicy::default(),
        })
    }

    /// Sets the time limits.
    #[must_use]
    pub const fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Sets the retry policy for reads.
    #[must_use]
    pub const fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// Sends a prepared call and waits for a successful receipt.
    ///
    /// The gas limit is the relay estimate plus 20%. The Hedera relay cannot estimate calls that
    /// mint an HTS NFT (the pool position), so an estimate that fails without a decoded vault
    /// error falls back to [`FALLBACK_GAS`] and the chain decides. A decoded vault error is final.
    async fn send<C>(&self, call: alloy::contract::CallBuilder<&P, C>) -> Result<TxRef, ChainError>
    where
        C: alloy::contract::CallDecoder,
    {
        let estimate = within(self.timeouts.read, async {
            call.estimate_gas().await.map_err(|e| rpc(&e))
        })
        .await;
        if let Err(ChainError::Reverted { reason, .. }) = &estimate
            && !reason.is_empty()
            && !reason.starts_with("revert data")
        {
            return Err(ChainError::Reverted {
                tx: String::new(),
                reason: reason.clone(),
            });
        }
        if let Err(error) = &estimate {
            tracing::warn!(%error, gas = FALLBACK_GAS, "gas estimate failed: sending with the fallback limit");
        }
        let call = call.gas(gas_limit(estimate.ok()));
        let pending = within(self.timeouts.send, async {
            call.send().await.map_err(|e| rpc(&e))
        })
        .await?;
        let receipt = within(self.timeouts.confirm, async {
            pending
                .get_receipt()
                .await
                .map_err(|e| ChainError::Rpc(e.to_string()))
        })
        .await?;
        let tx = format!("{:#x}", receipt.transaction_hash);
        if !receipt.status() {
            return Err(ChainError::Reverted {
                tx,
                reason: "status 0".into(),
            });
        }
        Ok(TxRef { tx_id: tx })
    }
}

impl<P: Provider + Clone> VaultReader for AlloyVault<P> {
    async fn rate_of(&self, token: &EvmAddress) -> Result<Price, ChainError> {
        let token = address(token)?;
        let rate = retry_read(&self.retry, || {
            within(self.timeouts.read, async {
                self.vault.rateOf(token).call().await.map_err(|e| rpc(&e))
            })
        })
        .await?;
        Ok(Price::new(small(rate, "rate")?))
    }

    async fn limits(&self) -> Result<VaultLimits, ChainError> {
        retry_read(&self.retry, || {
            within(self.timeouts.read, async {
                self.vault.limits().call().await.map_err(|e| rpc(&e))
            })
        })
        .await?
        .try_into()
    }

    async fn nav(&self) -> Result<Amount, ChainError> {
        let nav = retry_read(&self.retry, || {
            within(self.timeouts.read, async {
                self.vault.nav().call().await.map_err(|e| rpc(&e))
            })
        })
        .await?;
        Ok(Amount::new(small(nav, "nav")?))
    }

    async fn share_price(&self) -> Result<Price, ChainError> {
        let price = retry_read(&self.retry, || {
            within(self.timeouts.read, async {
                self.vault.sharePrice().call().await.map_err(|e| rpc(&e))
            })
        })
        .await?;
        Ok(Price::new(small(price, "share price")?))
    }
}

impl<P: Provider + Clone> VaultWriter for AlloyVault<P> {
    async fn set_bands(
        &self,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
        proof_hash: Hash32,
    ) -> Result<TxRef, ChainError> {
        let call = self.vault.setBands(
            address(token)?,
            buy_band.into(),
            sell_band.into(),
            B256::from(proof_hash.0),
        );
        self.send(call).await
    }

    async fn pull_buy_side(&self, token: &EvmAddress) -> Result<TxRef, ChainError> {
        self.send(self.vault.pullBuySide(address(token)?)).await
    }

    async fn redeem(&self, token: &EvmAddress, amount: Amount) -> Result<TxRef, ChainError> {
        self.send(self.vault.redeem(address(token)?, U256::from(amount.get())))
            .await
    }

    async fn mint_at_value(
        &self,
        token: &EvmAddress,
        underlying: Amount,
    ) -> Result<TxRef, ChainError> {
        self.send(
            self.vault
                .mintAtValue(address(token)?, U256::from(underlying.get())),
        )
        .await
    }

    async fn heartbeat(&self) -> Result<TxRef, ChainError> {
        self.send(self.vault.heartbeat()).await
    }

    async fn watchdog(&self) -> Result<TxRef, ChainError> {
        self.send(self.vault.watchdog()).await
    }
}

/// Signs quotes with a local secp256k1 key (`AGENT_PRIVATE_KEY`).
#[derive(Debug, Clone)]
pub struct LocalQuoteSigner {
    signer: PrivateKeySigner,
}

impl LocalQuoteSigner {
    /// A signer from a hex private key.
    ///
    /// # Errors
    /// Returns [`ChainError::Signer`] for a bad key. The key itself is never in the error.
    pub fn from_hex(key: &str) -> Result<Self, ChainError> {
        let signer = PrivateKeySigner::from_str(key.trim())
            .map_err(|_| ChainError::Signer("invalid private key".into()))?;
        Ok(Self { signer })
    }

    /// The signer's EVM address.
    #[must_use]
    pub fn address(&self) -> String {
        format!("{:#x}", self.signer.address())
    }
}

impl QuoteSigner for LocalQuoteSigner {
    async fn sign_quote(
        &self,
        quote: &QuoteArgs,
        vault: &EvmAddress,
        chain_id: u64,
    ) -> Result<Vec<u8>, ChainError> {
        let digest = quote_digest(quote, vault, chain_id)?;
        let signature = self
            .signer
            .sign_hash(&B256::from(digest.0))
            .await
            .map_err(|e| ChainError::Signer(e.to_string()))?;
        Ok(signature.as_bytes().to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gas_limit_adds_a_fifth_or_falls_back() {
        assert_eq!(gas_limit(Some(100_000)), 120_000);
        assert_eq!(gas_limit(None), FALLBACK_GAS);
    }
    use alloy::primitives::Signature;

    /// Anvil's first well-known test key. Not a secret.
    const TEST_KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";

    fn quote() -> QuoteArgs {
        QuoteArgs {
            seller: EvmAddress::parse("0x00000000000000000000000000000000000000aa").unwrap(),
            token: EvmAddress::parse("0x00000000000000000000000000000000000cba44").unwrap(),
            amount: Amount::new(1_000_000_000_000),
            price: Price::new(129_000_000),
            bound: Price::new(129_000_000),
            nonce: 7,
            expiry: 1_800_000_000,
            proof_hash: Hash32([0xab; 32]),
        }
    }

    #[tokio::test]
    async fn quote_signature_recovers_to_the_agent() {
        let signer = LocalQuoteSigner::from_hex(TEST_KEY).unwrap();
        assert_eq!(
            signer.address(),
            "0xf39fd6e51aad88f6f4ce6ab8827279cfffb92266"
        );
        let vault = EvmAddress::parse("0x00000000000000000000000000000000004a3b2d").unwrap();
        let sig = signer.sign_quote(&quote(), &vault, 296).await.unwrap();
        assert_eq!(sig.len(), 65);

        let digest = quote_digest(&quote(), &vault, 296).unwrap();
        let parsed = Signature::try_from(sig.as_slice()).unwrap();
        let who = parsed
            .recover_address_from_prehash(&B256::from(digest.0))
            .unwrap();
        assert_eq!(format!("{who:#x}"), signer.address());

        // Domain separation: another chain or vault gives another digest.
        assert_ne!(digest, quote_digest(&quote(), &vault, 295).unwrap());
        let other = EvmAddress::parse("0x00000000000000000000000000000000004a3b2e").unwrap();
        assert_ne!(digest, quote_digest(&quote(), &other, 296).unwrap());
    }

    /// The EIP-712 test vector shared with the contracts (`MercVault.Rfq.t.sol`). It is the file
    /// `openspec/changes/m5-rfq-and-hedge/agents/eip712-quote-vector.json`. The key is a public
    /// test key.
    #[tokio::test]
    async fn quote_digest_and_signature_match_the_shared_vector() {
        let quote = QuoteArgs {
            seller: EvmAddress::parse("0x1111111111111111111111111111111111111111").unwrap(),
            token: EvmAddress::parse("0x00000000000000000000000000000000000cbA44").unwrap(),
            amount: Amount::new(2_500_000_000_000),
            price: Price::new(128_000_000),
            bound: Price::new(129_000_000),
            nonce: 7,
            expiry: 1_765_000_600,
            proof_hash: Hash32::parse(
                "0x00000000000000000000000000000000000000000000000000000000000000aa",
            )
            .unwrap(),
        };
        let vault = EvmAddress::parse("0x00000000000000000000000000000000000cAfe5").unwrap();
        let digest = quote_digest(&quote, &vault, 296).unwrap();
        assert_eq!(
            digest.to_string(),
            "0x577a4f4e242b88f2bec1d3cbb6a60a58d47e4dc6780482372c62db344db741ee"
        );

        let signer = LocalQuoteSigner::from_hex(
            "0x0000000000000000000000000000000000000000000000000000000000000001",
        )
        .unwrap();
        assert_eq!(
            signer.address(),
            "0x7e5f4552091a69125d5dfcb7b8c2659029395bdf"
        );
        let signature = signer.sign_quote(&quote, &vault, 296).await.unwrap();
        let hex = signature.iter().fold(String::new(), |mut s, b| {
            use std::fmt::Write as _;
            let _ = write!(s, "{b:02x}");
            s
        });
        assert_eq!(
            hex,
            "4fe7208a24e16e7ac1654bf989b8384e1cfafb911ddfe35912cdf22118f4d244445ce8ef88e236cffec9920c5a4da7b4489bad157c7a50b10115eb7406ecc2451c"
        );
    }

    #[test]
    fn limits_convert_and_reject_out_of_range() {
        let mut l = IMercVault::Limits {
            inventoryNavBps: 3_000,
            dailyLossBps: 200,
            maxPoolDiscountBps: 300,
            performanceFeeBps: 2_000,
            minMargin: 1_000_000,
            guardianAbove: U256::from(100_000_000_000_u64),
            depositCap: U256::from(1_000_000_000_000_u64),
            windDownFloor: U256::from(1_u64),
            heartbeatTimeout: 900,
            deadManDelay: 1_800,
            watchdogInterval: 300,
        };
        let v = VaultLimits::try_from(l.clone()).unwrap();
        assert_eq!(v.min_margin, Price::new(1_000_000));
        l.depositCap = U256::MAX;
        assert!(VaultLimits::try_from(l.clone()).is_err());
        l.depositCap = U256::from(1_u64);
        l.dailyLossBps = 10_001;
        assert!(VaultLimits::try_from(l).is_err());
    }

    /// An `eth_call` error that carries `data` as revert data.
    fn reverted_with(data: &str) -> alloy::contract::Error {
        use alloy::transports::RpcError;
        let payload = serde_json::json!({"code": 3, "message": "execution reverted", "data": data});
        alloy::contract::Error::TransportError(RpcError::ErrorResp(
            serde_json::from_value(payload).unwrap(),
        ))
    }

    // Review #52: a revert outside `IMercVault` is a revert, not a transient RPC error.
    #[test]
    fn reverts_outside_the_interface_are_reverts_and_not_transient() {
        // `FixedPointDivisionByZero()`, which `rateOf` hits when xSAUCE supply is zero.
        let err = rpc(&reverted_with("0x54489779"));
        assert!(matches!(err, ChainError::Reverted { .. }), "{err:?}");
        assert!(!err.is_transient());
    }

    #[test]
    fn error_strings_are_decoded_in_the_revert_reason() {
        use alloy::sol_types::{Revert, SolError};
        let data = alloy::hex::encode_prefixed(Revert::from("not enough").abi_encode());
        let err = rpc(&reverted_with(&data));
        assert!(
            matches!(&err, ChainError::Reverted { reason, .. } if reason.contains("not enough")),
            "{err:?}"
        );
    }

    #[test]
    fn decode_failures_are_not_transient() {
        let err = rpc(&alloy::contract::Error::from(
            alloy::sol_types::Error::Overrun,
        ));
        assert!(matches!(err, ChainError::Decode(_)), "{err:?}");
        assert!(!err.is_transient());
    }

    #[test]
    fn transport_errors_stay_transient_rpc_errors() {
        use alloy::transports::TransportErrorKind;
        let err = rpc(&alloy::contract::Error::TransportError(
            TransportErrorKind::custom_str("connection reset"),
        ));
        assert!(matches!(err, ChainError::Rpc(_)), "{err:?}");
        assert!(err.is_transient());
    }

    #[test]
    fn bad_keys_do_not_leak() {
        let err = LocalQuoteSigner::from_hex("0xnot-a-key").unwrap_err();
        assert_eq!(err.to_string(), "signer: invalid private key");
    }
}
