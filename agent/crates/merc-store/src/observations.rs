//! Observe snapshots.
//!
//! The full [`Observation`] is kept as JSON; rate, pool price and gap are also columns so
//! history and markout queries can use them.
//!
//! Imports: `merc-domain`, `sqlx`, `serde_json`, `uuid`, `chrono`.
//! Exports: the `Store` methods `insert_observation`, `observation`, `latest_observation`,
//! `pool_price_at_or_after`.

use chrono::{DateTime, Utc};
use merc_domain::{Observation, Price, Token};
use uuid::Uuid;

use crate::codec::{dec, serde_name, u128_of};
use crate::{Store, StoreError};

impl Store {
    /// Stores an observation.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error (for example an unknown tick).
    pub async fn insert_observation(&self, obs: &Observation) -> Result<(), StoreError> {
        let snapshot = serde_json::to_value(obs)?;
        sqlx::query!(
            "insert into observations (id, tick_id, at, token, rate_e8, pool_price_e8, gap_bps, snapshot)
             values ($1, $2, $3, $4, $5::text::numeric, $6::text::numeric, $7, $8)",
            obs.id,
            obs.tick_id,
            obs.at,
            serde_name(&obs.token)?,
            dec(obs.rate.get()),
            dec(obs.pool.price.get()),
            obs.gap_bps,
            snapshot
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Reads an observation by id.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn observation(&self, id: Uuid) -> Result<Observation, StoreError> {
        let snapshot = sqlx::query_scalar!("select snapshot from observations where id = $1", id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(StoreError::NotFound("observation"))?;
        Ok(serde_json::from_value(snapshot)?)
    }

    /// The newest observation of `token`, if any.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Json`].
    pub async fn latest_observation(
        &self,
        token: Token,
    ) -> Result<Option<Observation>, StoreError> {
        let snapshot = sqlx::query_scalar!(
            "select snapshot from observations where token = $1 order by at desc limit 1",
            serde_name(&token)?
        )
        .fetch_optional(&self.pool)
        .await?;
        snapshot
            .map(serde_json::from_value)
            .transpose()
            .map_err(StoreError::from)
    }

    /// The first pool price of `token` observed at or after `at` (markout input).
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn pool_price_at_or_after(
        &self,
        token: Token,
        at: DateTime<Utc>,
    ) -> Result<Option<(DateTime<Utc>, Price)>, StoreError> {
        let row = sqlx::query!(
            r#"select at, pool_price_e8::text as "price!" from observations
               where token = $1 and at >= $2 order by at asc limit 1"#,
            serde_name(&token)?,
            at
        )
        .fetch_optional(&self.pool)
        .await?;
        row.map(|r| Ok((r.at, Price::new(u128_of("pool_price_e8", &r.price)?))))
            .transpose()
    }
}
