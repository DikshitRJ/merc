//! Local mirror of HCS messages Merc posted.
//!
//! Imports: `merc-domain` ([`HcsMessage`], [`HcsTopic`]), `sqlx`.
//! Exports: the `Store` methods `insert_hcs_message` and `hcs_messages`.

use merc_domain::{HcsMessage, HcsTopic};

use crate::codec::{enum_of, i64_of, u64_of};
use crate::{Store, StoreError};

impl Store {
    /// Stores a message that reached consensus. A repeated (topic, seq) is ignored.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn insert_hcs_message(&self, msg: &HcsMessage) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into hcs_messages (topic, seq, stream, consensus_at, body)
             values ($1, $2, $3, $4, $5) on conflict (topic, seq) do nothing",
            msg.topic,
            i64_of("seq", msg.seq)?,
            msg.stream.as_str(),
            msg.consensus_at,
            serde_json::to_value(&msg.body)?
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The newest `limit` messages of a stream, newest first.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn hcs_messages(
        &self,
        stream: HcsTopic,
        limit: u32,
    ) -> Result<Vec<HcsMessage>, StoreError> {
        let rows = sqlx::query!(
            "select topic, seq, stream, consensus_at, body from hcs_messages
             where stream = $1 order by consensus_at desc, seq desc limit $2",
            stream.as_str(),
            i64_of("limit", u64::from(limit))?
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(HcsMessage {
                    stream: enum_of("hcs_messages.stream", &r.stream, HcsTopic::parse)?,
                    topic: r.topic,
                    seq: u64_of("hcs_messages.seq", r.seq)?,
                    consensus_at: r.consensus_at,
                    body: serde_json::from_value(r.body)?,
                })
            })
            .collect()
    }
}
