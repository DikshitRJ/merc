//! Locked tools: the calls that move money or write HCS (docs/ARCHITECTURE.md §5).
//!
//! No model sees these. Only `merc-graph` builds [`LockedTools`], through the cargo feature
//! `locked`. Commit before execute is a type rule: `set_bands`, `sign_quote`, `redeem` and
//! `mint_at_value` need a [`Commitment`], and only [`LockedTools::post_hcs`] makes one.
//! `pull_buy_side` and `heartbeat` are safety calls and never wait for HCS.
//!
//! Imports: `merc-chain` (the writer, signer, scheduler and HCS traits), `merc-domain`,
//! [`crate::canonical`].
//! Exports: [`Commitment`], [`LockedTools`].

use chrono::{DateTime, Utc};
use merc_chain::{
    BandArgs, GuardianScheduler, HcsPublisher, QuoteArgs, QuoteSigner, TxRef, VaultWriter,
};
use merc_domain::{Amount, EvmAddress, Hash32, HcsEnvelope, HcsMessage};

use crate::ToolError;
use crate::canonical::canonical_json;

/// Proof that a message reached consensus on HCS. Only [`LockedTools::post_hcs`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commitment {
    topic: String,
    seq: u64,
    consensus_at: DateTime<Utc>,
    proof_hash: Option<Hash32>,
}

impl Commitment {
    /// Topic id.
    #[must_use]
    pub fn topic(&self) -> &str {
        &self.topic
    }

    /// Sequence number on the topic.
    #[must_use]
    pub const fn seq(&self) -> u64 {
        self.seq
    }

    /// Consensus time.
    #[must_use]
    pub const fn consensus_at(&self) -> DateTime<Utc> {
        self.consensus_at
    }

    /// The proof hash the committed card carries, if any.
    #[must_use]
    pub const fn proof_hash(&self) -> Option<Hash32> {
        self.proof_hash
    }
}

/// The locked tools: vault writes, quote signing and HCS posts.
#[derive(Debug)]
pub struct LockedTools<V, S, H> {
    vault: V,
    signer: S,
    hcs: H,
    vault_address: EvmAddress,
    chain_id: u64,
}

impl<V: VaultWriter, S: QuoteSigner, H: HcsPublisher> LockedTools<V, S, H> {
    /// Locked tools over a vault writer, a quote signer and an HCS publisher.
    pub const fn new(
        vault: V,
        signer: S,
        hcs: H,
        vault_address: EvmAddress,
        chain_id: u64,
    ) -> Self {
        Self {
            vault,
            signer,
            hcs,
            vault_address,
            chain_id,
        }
    }

    /// Posts `envelope` (canonical JSON) to `topic` and waits for consensus.
    ///
    /// Pass the card's `proof_hash` when the commitment will back `set_bands` or `sign_quote`.
    ///
    /// # Errors
    /// Returns [`ToolError::Json`] if the envelope does not serialize and
    /// [`ToolError::Chain`] if the submit fails.
    pub async fn post_hcs(
        &self,
        topic: &str,
        envelope: &HcsEnvelope,
        proof_hash: Option<Hash32>,
    ) -> Result<Commitment, ToolError> {
        let body = canonical_json(&serde_json::to_value(envelope)?);
        let receipt = self.hcs.submit(topic, body.into_bytes()).await?;
        tracing::info!(topic, seq = receipt.seq, "hcs committed");
        Ok(Commitment {
            topic: receipt.topic,
            seq: receipt.seq,
            consensus_at: receipt.consensus_at,
            proof_hash,
        })
    }

    /// Rebuilds the commitment of a message that is already stored with its consensus data.
    ///
    /// A resumed session uses it so it does not post the same card twice. The store keeps a
    /// message only after consensus, so the record is the proof.
    #[must_use]
    pub fn commitment_from_record(
        &self,
        message: &HcsMessage,
        proof_hash: Option<Hash32>,
    ) -> Commitment {
        Commitment {
            topic: message.topic.clone(),
            seq: message.seq,
            consensus_at: message.consensus_at,
            proof_hash,
        }
    }

    /// `setBands` with the proof hash of the committed card.
    ///
    /// # Errors
    /// Returns [`ToolError::NotCommitted`] when the commitment has no proof hash, and
    /// [`ToolError::Chain`] when the transaction fails.
    pub async fn set_bands(
        &self,
        commitment: &Commitment,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
    ) -> Result<TxRef, ToolError> {
        let proof_hash = commitment.proof_hash.ok_or(ToolError::NotCommitted(
            "set_bands needs a committed proof hash",
        ))?;
        Ok(self
            .vault
            .set_bands(token, buy_band, sell_band, proof_hash)
            .await?)
    }

    /// Signs an RFQ quote whose proof hash matches the committed one.
    ///
    /// # Errors
    /// Returns [`ToolError::NotCommitted`] when the hashes differ, and [`ToolError::Chain`]
    /// when signing fails.
    pub async fn sign_quote(
        &self,
        commitment: &Commitment,
        quote: &QuoteArgs,
    ) -> Result<Vec<u8>, ToolError> {
        if commitment.proof_hash != Some(quote.proof_hash) {
            return Err(ToolError::NotCommitted(
                "quote proof hash is not the committed one",
            ));
        }
        Ok(self
            .signer
            .sign_quote(quote, &self.vault_address, self.chain_id)
            .await?)
    }

    /// `redeem` after the decision is on HCS.
    ///
    /// # Errors
    /// Returns [`ToolError::Chain`] when the transaction fails.
    pub async fn redeem(
        &self,
        _commitment: &Commitment,
        token: &EvmAddress,
        amount: Amount,
    ) -> Result<TxRef, ToolError> {
        Ok(self.vault.redeem(token, amount).await?)
    }

    /// `mintAtValue` after the decision is on HCS.
    ///
    /// # Errors
    /// Returns [`ToolError::Chain`] when the transaction fails.
    pub async fn mint_at_value(
        &self,
        _commitment: &Commitment,
        token: &EvmAddress,
        underlying: Amount,
    ) -> Result<TxRef, ToolError> {
        Ok(self.vault.mint_at_value(token, underlying).await?)
    }

    /// `pullBuySide`. A safety call: it never waits for HCS.
    ///
    /// # Errors
    /// Returns [`ToolError::Chain`] when the transaction fails.
    pub async fn pull_buy_side(&self, token: &EvmAddress) -> Result<TxRef, ToolError> {
        Ok(self.vault.pull_buy_side(token).await?)
    }

    /// Schedules `setBands` for the guardian to sign, after the decision is on HCS.
    ///
    /// # Errors
    /// Returns [`ToolError::NotCommitted`] when the commitment has no proof hash, and
    /// [`ToolError::Chain`] when scheduling fails.
    pub async fn schedule_set_bands(
        &self,
        commitment: &Commitment,
        token: &EvmAddress,
        buy_band: BandArgs,
        sell_band: BandArgs,
    ) -> Result<TxRef, ToolError>
    where
        V: GuardianScheduler,
    {
        let proof_hash = commitment.proof_hash.ok_or(ToolError::NotCommitted(
            "a scheduled set_bands needs a committed proof hash",
        ))?;
        Ok(self
            .vault
            .schedule_set_bands(token, buy_band, sell_band, proof_hash)
            .await?)
    }

    /// `watchdog`. A safety call: it never waits for HCS.
    ///
    /// # Errors
    /// Returns [`ToolError::Chain`] when the transaction fails.
    pub async fn watchdog(&self) -> Result<TxRef, ToolError> {
        Ok(self.vault.watchdog().await?)
    }

    /// `heartbeat`. A safety call: it never waits for HCS.
    ///
    /// # Errors
    /// Returns [`ToolError::Chain`] when the transaction fails.
    pub async fn heartbeat(&self) -> Result<TxRef, ToolError> {
        Ok(self.vault.heartbeat().await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use merc_chain::fake::{ChainCall, FakeChain};
    use merc_domain::Price;
    use serde_json::json;

    fn addr(n: u8) -> EvmAddress {
        EvmAddress::parse(&format!("0x{}", format!("{n:02x}").repeat(20))).unwrap()
    }

    fn envelope() -> HcsEnvelope {
        HcsEnvelope {
            schema: "merc.card.v1".into(),
            ts: Utc::now(),
            body: json!({"card": "c1"}),
        }
    }

    /// Scenario: Big seller tick. The HCS post happens before setBands and both are recorded.
    #[tokio::test]
    async fn commit_happens_before_set_bands() {
        let chain = FakeChain::new();
        let locked = LockedTools::new(&chain, &chain, &chain, addr(9), 296);
        let proof = Hash32([7; 32]);
        let c = locked
            .post_hcs("0.0.1001", &envelope(), Some(proof))
            .await
            .unwrap();
        let band = BandArgs {
            lower: Price::new(127_000_000),
            upper: Price::new(128_500_000),
            amount: Amount::new(1_000),
        };
        locked
            .set_bands(&c, &addr(1), band, BandArgs::EMPTY)
            .await
            .unwrap();

        let calls = chain.calls();
        assert_eq!(calls.len(), 2);
        assert!(
            matches!(&calls[0], ChainCall::HcsSubmit { topic, seq: 1, .. } if topic == "0.0.1001")
        );
        assert!(
            matches!(&calls[1], ChainCall::SetBands { proof_hash, .. } if *proof_hash == proof)
        );
    }

    #[tokio::test]
    async fn schedule_follows_the_commit_and_a_stored_record_rebuilds_it() {
        let chain = FakeChain::new();
        let locked = LockedTools::new(&chain, &chain, &chain, addr(9), 296);
        let proof = Hash32([4; 32]);
        let c = locked
            .post_hcs("0.0.1001", &envelope(), Some(proof))
            .await
            .unwrap();
        let record = HcsMessage {
            stream: merc_domain::HcsTopic::Decisions,
            topic: c.topic().to_owned(),
            seq: c.seq(),
            consensus_at: c.consensus_at(),
            body: envelope(),
        };
        let again = locked.commitment_from_record(&record, Some(proof));
        assert_eq!(again, c);
        locked
            .schedule_set_bands(&again, &addr(1), BandArgs::EMPTY, BandArgs::EMPTY)
            .await
            .unwrap();
        locked.watchdog().await.unwrap();
        let calls = chain.calls();
        assert!(
            matches!(&calls[1], ChainCall::ScheduleSetBands { proof_hash, .. } if *proof_hash == proof)
        );
        assert!(matches!(&calls[2], ChainCall::Watchdog));
        let bare = locked.commitment_from_record(&record, None);
        assert!(matches!(
            locked
                .schedule_set_bands(&bare, &addr(1), BandArgs::EMPTY, BandArgs::EMPTY)
                .await,
            Err(ToolError::NotCommitted(_))
        ));
    }

    #[tokio::test]
    async fn set_bands_needs_a_proof_hash_and_quotes_need_the_same_one() {
        let chain = FakeChain::new();
        let locked = LockedTools::new(&chain, &chain, &chain, addr(9), 296);
        let bare = locked
            .post_hcs("0.0.1001", &envelope(), None)
            .await
            .unwrap();
        let err = locked
            .set_bands(&bare, &addr(1), BandArgs::EMPTY, BandArgs::EMPTY)
            .await;
        assert!(matches!(err, Err(ToolError::NotCommitted(_))));

        let committed = locked
            .post_hcs("0.0.1001", &envelope(), Some(Hash32([1; 32])))
            .await
            .unwrap();
        let quote = QuoteArgs {
            seller: addr(2),
            token: addr(1),
            amount: Amount::new(10),
            price: Price::new(129_000_000),
            bound: Price::new(129_000_000),
            nonce: 5,
            expiry: 1_800_000_000,
            proof_hash: Hash32([2; 32]),
        };
        assert!(matches!(
            locked.sign_quote(&committed, &quote).await,
            Err(ToolError::NotCommitted(_))
        ));
        let good = QuoteArgs {
            proof_hash: Hash32([1; 32]),
            ..quote
        };
        assert_eq!(
            locked.sign_quote(&committed, &good).await.unwrap().len(),
            65
        );
        assert!(
            !chain
                .calls()
                .iter()
                .any(|c| matches!(c, ChainCall::SetBands { .. }))
        );
    }

    /// True when a dependency table makes `merc-tools` (under any key) use `locked`.
    fn deps_enable(table: Option<&toml::Value>) -> bool {
        let Some(deps) = table.and_then(toml::Value::as_table) else {
            return false;
        };
        deps.iter().any(|(key, spec)| {
            let package = spec
                .get("package")
                .and_then(toml::Value::as_str)
                .unwrap_or(key);
            package == "merc-tools"
                && spec
                    .get("features")
                    .and_then(toml::Value::as_array)
                    .is_some_and(|f| f.iter().any(|x| x.as_str() == Some("locked")))
        })
    }

    /// True when a parsed manifest turns on `merc-tools/locked` anywhere.
    fn enables_locked(manifest: &toml::Table) -> bool {
        let kinds = ["dependencies", "dev-dependencies", "build-dependencies"];
        let direct = kinds.iter().any(|k| deps_enable(manifest.get(*k)));
        let workspace = deps_enable(
            manifest
                .get("workspace")
                .and_then(|w| w.get("dependencies")),
        );
        let targets = manifest
            .get("target")
            .and_then(toml::Value::as_table)
            .is_some_and(|t| {
                t.values()
                    .any(|cfg| kinds.iter().any(|k| deps_enable(cfg.get(*k))))
            });
        let features = manifest
            .get("features")
            .and_then(toml::Value::as_table)
            .is_some_and(|f| {
                f.values()
                    .filter_map(toml::Value::as_array)
                    .flatten()
                    .any(|x| matches!(x.as_str(), Some("merc-tools/locked" | "merc-tools?/locked")))
            });
        direct || workspace || targets || features
    }

    #[test]
    fn locked_detection_reads_every_manifest_form() {
        let yes = [
            "[dependencies]\nmerc-tools = { workspace = true, features = [\"locked\"] }",
            "[dependencies.merc-tools]\nworkspace = true\nfeatures = [\n  \"locked\",\n]",
            "[dev-dependencies]\ntools = { package = \"merc-tools\", path = \"x\", features = [\"locked\"] }",
            "[target.'cfg(unix)'.dependencies]\nmerc-tools = { path = \"x\", features = [\"locked\"] }",
            "[features]\nexec = [\"merc-tools/locked\"]",
            "[workspace.dependencies]\nmerc-tools = { path = \"x\", features = [\"locked\"] }",
        ];
        for text in yes {
            assert!(enables_locked(&text.parse().unwrap()), "{text}");
        }
        let no = [
            "[dependencies]\nmerc-tools = { workspace = true }",
            "[dependencies]\nother = { path = \"x\", features = [\"locked\"] }",
            "[features]\nlocked = []",
        ];
        for text in no {
            assert!(!enables_locked(&text.parse().unwrap()), "{text}");
        }
    }

    /// Only merc-graph may turn on the `locked` feature.
    #[test]
    fn only_merc_graph_enables_locked() {
        let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let mut manifests = vec![format!("{agent}/Cargo.toml")];
        for dir in ["crates", "bin"] {
            if let Ok(entries) = std::fs::read_dir(format!("{agent}/{dir}")) {
                for e in entries.flatten() {
                    manifests.push(format!("{}/Cargo.toml", e.path().display()));
                }
            }
        }
        let mut read = 0;
        for path in manifests {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            read += 1;
            let manifest: toml::Table = text.parse().unwrap();
            if enables_locked(&manifest) {
                assert!(
                    path.contains("/merc-graph/"),
                    "{path} enables merc-tools/locked"
                );
            }
        }
        assert!(read >= 9, "read only {read} manifests");
    }
}
