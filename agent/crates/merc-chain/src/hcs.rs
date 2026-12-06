//! HCS topic submits through hiero-sdk.
//!
//! Messages above 1,024 bytes go out in chunks. Every chunk must reach consensus. The receipt
//! holds the sequence number and consensus time of the last chunk, which is when the whole
//! message is on the topic.
//!
//! `HieroHcs::create_topic` makes a topic whose submit key is the operator key, so only the
//! agent can write to it.
//!
//! Imports: `hiero-sdk` (client, operator key, `TopicCreateTransaction`,
//! `TopicMessageSubmitTransaction`), `chrono`.
//! Exports: [`HieroHcs`].

use std::str::FromStr;

use chrono::DateTime;
use hiero_sdk::{
    AccountId, Client, PrivateKey, PublicKey, TopicCreateTransaction, TopicId,
    TopicMessageSubmitTransaction,
};

use crate::ChainError;
use crate::net::{Timeouts, within};
use crate::traits::HcsPublisher;
use crate::types::HcsReceipt;

/// Publishes to HCS with the agent's operator account.
pub struct HieroHcs {
    client: Client,
    submit_key: PublicKey,
    timeouts: Timeouts,
}

impl std::fmt::Debug for HieroHcs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HieroHcs").finish_non_exhaustive()
    }
}

/// Mainnet consensus nodes (`ip:50211`, node account number), from the mirror node
/// address book (`/api/v1/network/nodes`) on 2026-12-06.
const MAINNET_NODES: &[(&str, u64)] = &[
    ("34.64.136.190:50211", 3),
    ("3.130.52.236:50211", 4),
    ("3.114.54.4:50211", 7),
    ("16.170.54.28:50211", 8),
    ("35.181.158.250:50211", 9),
    ("3.248.27.48:50211", 10),
    ("35.177.162.180:50211", 12),
    ("34.215.192.104:50211", 13),
    ("35.236.2.27:50211", 14),
    ("3.121.238.26:50211", 15),
    ("141.94.175.187:50211", 18),
    ("34.82.78.255:50211", 20),
    ("13.36.123.209:50211", 21),
    ("34.64.141.166:50211", 22),
    ("69.167.169.208:50211", 23),
    ("18.135.7.211:50211", 24),
    ("89.38.98.73:50211", 25),
    ("213.163.75.152:50211", 28),
    ("80.85.70.197:50211", 29),
    ("13.200.238.211:50211", 33),
    ("13.62.169.41:50211", 34),
    ("155.204.19.218:50211", 35),
    ("13.134.89.184:50211", 36),
    ("46.62.148.213:50211", 37),
    ("82.223.239.32:50211", 38),
];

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
        if network == "mainnet" {
            // The SDK's built-in mainnet address book has stale IPs that time out.
            let nodes = MAINNET_NODES
                .iter()
                .map(|(addr, num)| ((*addr).to_owned(), AccountId::new(0, 0, *num)))
                .collect();
            client
                .set_network(nodes)
                .map_err(|_| ChainError::InvalidInput("hedera network"))?;
        }
        let account = AccountId::from_str(operator)
            .map_err(|_| ChainError::InvalidInput("operator account id"))?;
        let key = PrivateKey::from_str_ecdsa(ecdsa_key.trim())
            .map_err(|_| ChainError::Signer("invalid operator key".into()))?;
        let submit_key = key.public_key();
        client.set_operator(account, key);
        Ok(Self {
            client,
            submit_key,
            timeouts: Timeouts::default(),
        })
    }

    /// Sets the time limits. A submit never retries: a retry could post the message twice.
    #[must_use]
    pub const fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }

    /// Creates a topic with `memo`. The operator key is the submit key, so only the agent can
    /// post. Returns the topic id as `0.0.n`. A create never retries: a retry could make a
    /// second topic.
    ///
    /// # Errors
    /// Returns [`ChainError::Hedera`] when the network refuses the transaction or the receipt
    /// has no topic id, and a timeout error when the network does not answer in time.
    pub async fn create_topic(&self, memo: &str) -> Result<String, ChainError> {
        // Boxed: the hiero transaction future is large (clippy::large_futures).
        let response = within(
            self.timeouts.send,
            Box::pin(async {
                TopicCreateTransaction::new()
                    .topic_memo(memo)
                    .submit_key(self.submit_key)
                    .execute(&self.client)
                    .await
                    .map_err(|e| ChainError::Hedera(e.to_string()))
            }),
        )
        .await?;
        let receipt = within(self.timeouts.confirm, async {
            response
                .get_receipt(&self.client)
                .await
                .map_err(|e| ChainError::Hedera(e.to_string()))
        })
        .await?;
        receipt
            .topic_id
            .map(|id| id.to_string())
            .ok_or_else(|| ChainError::Hedera("the receipt has no topic id".into()))
    }
}

/// Waits for the receipt of every chunk, in order, and returns them.
///
/// Stops at the first chunk that fails, so an early chunk that missed consensus is never
/// hidden behind a good last chunk.
///
/// # Errors
/// Returns the error of the first chunk whose receipt fails.
async fn receipts_of_all<'a, R, T, Fut>(
    chunks: &'a [R],
    mut receipt: impl FnMut(&'a R) -> Fut,
) -> Result<Vec<T>, ChainError>
where
    Fut: Future<Output = Result<T, ChainError>>,
{
    let mut out = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        out.push(receipt(chunk).await?);
    }
    Ok(out)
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
        // `execute_all` does not wait for consensus on a topic submit. Every chunk needs its
        // receipt, because the whole message is on the topic only when all chunks are.
        let receipts = receipts_of_all(&responses, |chunk| {
            within(self.timeouts.confirm, async {
                chunk
                    .get_receipt(&self.client)
                    .await
                    .map_err(|e| ChainError::Hedera(e.to_string()))
            })
        })
        .await?;
        let receipt = receipts
            .last()
            .ok_or_else(|| ChainError::Hedera("no receipt".into()))?;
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
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    // Review #52: a failed early chunk must fail the submit, whatever the last chunk did.
    #[tokio::test]
    async fn an_early_chunk_failure_fails_the_submit() {
        let calls = AtomicU32::new(0);
        let r = receipts_of_all(&[1_u32, 2, 3], |n| {
            calls.fetch_add(1, Ordering::SeqCst);
            let n = *n;
            async move {
                if n == 1 {
                    Err(ChainError::Hedera("TRANSACTION_EXPIRED".into()))
                } else {
                    Ok(n)
                }
            }
        })
        .await;
        assert!(matches!(r, Err(ChainError::Hedera(_))));
        assert_eq!(
            calls.load(Ordering::SeqCst),
            1,
            "stops at the first failure"
        );
    }

    #[tokio::test]
    async fn every_chunk_receipt_is_awaited_in_order() {
        let r = receipts_of_all(&[1_u32, 2, 3], |n| {
            let n = *n;
            async move { Ok(n * 10) }
        })
        .await
        .unwrap();
        assert_eq!(r, vec![10, 20, 30]);
    }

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
