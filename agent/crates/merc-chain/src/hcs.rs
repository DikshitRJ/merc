//! HCS topic submits through hiero-sdk.
//!
//! Messages above 1,024 bytes go out in chunks. The receipt holds the sequence number and
//! consensus time of the last chunk, which is when the whole message is on the topic.
//!
//! Imports: `hiero-sdk` (client, operator key, `TopicMessageSubmitTransaction`), `chrono`.
//! Exports: [`HieroHcs`].

use std::str::FromStr;

use chrono::DateTime;
use hiero_sdk::{AccountId, Client, PrivateKey, TopicId, TopicMessageSubmitTransaction};

use crate::ChainError;
use crate::net::{Timeouts, within};
use crate::traits::HcsPublisher;
use crate::types::HcsReceipt;

/// Publishes to HCS with the agent's operator account.
pub struct HieroHcs {
    client: Client,
    timeouts: Timeouts,
}

impl std::fmt::Debug for HieroHcs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HieroHcs").finish_non_exhaustive()
    }
}

impl HieroHcs {
    /// A publisher on `network` (`testnet`, `mainnet`, `previewnet`, `localhost`) paying with
    /// `operator` (`0.0.n`) and its ECDSA key in hex.
    ///
    /// Call it inside a tokio runtime: the hiero client starts its network tasks here.
    ///
    /// # Errors
    /// Returns [`ChainError::InvalidInput`] for a bad network or account id, and
    /// [`ChainError::Signer`] for a bad key. Errors never contain the key.
    pub fn new(network: &str, operator: &str, ecdsa_key: &str) -> Result<Self, ChainError> {
        let client =
            Client::for_name(network).map_err(|_| ChainError::InvalidInput("hedera network"))?;
        let account = AccountId::from_str(operator)
            .map_err(|_| ChainError::InvalidInput("operator account id"))?;
        let key = PrivateKey::from_str_ecdsa(ecdsa_key.trim())
            .map_err(|_| ChainError::Signer("invalid operator key".into()))?;
        client.set_operator(account, key);
        Ok(Self {
            client,
            timeouts: Timeouts::default(),
        })
    }

    /// Sets the time limits. A submit never retries: a retry could post the message twice.
    #[must_use]
    pub const fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }
}

impl HcsPublisher for HieroHcs {
    async fn submit(&self, topic: &str, message: Vec<u8>) -> Result<HcsReceipt, ChainError> {
        let topic_id =
            TopicId::from_str(topic).map_err(|_| ChainError::InvalidInput("topic id"))?;
        // Boxed: the hiero transaction future is large (clippy::large_futures).
        let responses = within(
            self.timeouts.send,
            Box::pin(async {
                TopicMessageSubmitTransaction::new()
                    .topic_id(topic_id)
                    .message(message)
                    .execute_all(&self.client)
                    .await
                    .map_err(|e| ChainError::Hedera(e.to_string()))
            }),
        )
        .await?;
        let last = responses
            .last()
            .ok_or_else(|| ChainError::Hedera("no transaction sent".into()))?;
        let receipt = within(self.timeouts.confirm, async {
            last.get_receipt(&self.client)
                .await
                .map_err(|e| ChainError::Hedera(e.to_string()))
        })
        .await?;
        let record = within(self.timeouts.confirm, async {
            last.get_record(&self.client)
                .await
                .map_err(|e| ChainError::Hedera(e.to_string()))
        })
        .await?;
        let nanos = record.consensus_timestamp.unix_timestamp_nanos();
        let nanos =
            i64::try_from(nanos).map_err(|_| ChainError::Decode("consensus time".into()))?;
        tracing::info!(
            topic,
            seq = receipt.topic_sequence_number,
            "hcs message on topic"
        );
        Ok(HcsReceipt {
            topic: topic.to_owned(),
            seq: receipt.topic_sequence_number,
            consensus_at: DateTime::from_timestamp_nanos(nanos),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bad_config_is_rejected_without_leaking_the_key() {
        let key = "0xdeadbeef-not-a-key";
        let err = HieroHcs::new("testnet", "0.0.1234", key).unwrap_err();
        assert!(!err.to_string().contains("deadbeef"));
        assert!(matches!(
            HieroHcs::new("nonet", "0.0.1234", key),
            Err(ChainError::InvalidInput(_))
        ));
        assert!(matches!(
            HieroHcs::new("testnet", "not-an-account", key),
            Err(ChainError::InvalidInput(_))
        ));
    }

    /// Needs a funded testnet operator and topic. No live network in CI.
    #[tokio::test]
    #[ignore = "needs HEDERA_OPERATOR_ID, HEDERA_OPERATOR_KEY and MERC_TEST_TOPIC on testnet"]
    async fn submits_to_testnet() {
        let env = |k: &str| std::env::var(k).unwrap();
        let hcs = HieroHcs::new(
            "testnet",
            &env("HEDERA_OPERATOR_ID"),
            &env("HEDERA_OPERATOR_KEY"),
        )
        .unwrap();
        let r = hcs
            .submit(
                &env("MERC_TEST_TOPIC"),
                b"{\"schema\":\"merc.test.v1\"}".to_vec(),
            )
            .await
            .unwrap();
        assert!(r.seq > 0);
    }
}
