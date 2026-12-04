//! Fills and markouts.
//!
//! Imports: `merc-domain` ([`Fill`], [`Markout`], units), `sqlx`, `uuid`, `chrono`.
//! Exports: the `Store` methods `insert_fill`, `fill`, `close_fill`, `insert_markout`,
//! `markouts`.

use chrono::{DateTime, Utc};
use merc_domain::{Amount, Fill, FillSource, Label, Markout, Pnl, Price};
use uuid::Uuid;

use crate::codec::{
    dec, dec_i, enum_of, i32_of, i128_of, serde_enum_of, serde_name, u32_of, u128_of,
};
use crate::{Store, StoreError};

impl Store {
    /// Stores a fill.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a repeated transaction id.
    pub async fn insert_fill(&self, fill: &Fill) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into fills (id, source, action_id, quote_id, token, side, amount, avg_price_e8,
                                tx_id, label, pnl, at, closed_at)
             values ($1, $2, $3, $4, $5, $6, $7::text::numeric, $8::text::numeric, $9, $10,
                     $11::text::numeric, $12, $13)",
            fill.id,
            fill.source.as_str(),
            fill.action_id,
            fill.quote_id,
            serde_name(&fill.token)?,
            serde_name(&fill.side)?,
            dec(fill.amount.get()),
            dec(fill.avg_price.get()),
            fill.tx_id,
            fill.label.map(Label::as_str),
            fill.pnl.map(|p| dec_i(p.get())),
            fill.at,
            fill.closed_at
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Reads a fill.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn fill(&self, id: Uuid) -> Result<Fill, StoreError> {
        let r = sqlx::query!(
            r#"select id, source, action_id, quote_id, token, side, amount::text as "amount!",
                      avg_price_e8::text as "avg!", tx_id, label, pnl::text as pnl, at, closed_at
               from fills where id = $1"#,
            id
        )
        .fetch_optional(&self.pool)
        .await?
        .ok_or(StoreError::NotFound("fill"))?;
        Ok(Fill {
            id: r.id,
            source: enum_of("fills.source", &r.source, FillSource::parse)?,
            action_id: r.action_id,
            quote_id: r.quote_id,
            token: serde_enum_of("fills.token", &r.token)?,
            side: serde_enum_of("fills.side", &r.side)?,
            amount: Amount::new(u128_of("fills.amount", &r.amount)?),
            avg_price: Price::new(u128_of("fills.avg_price_e8", &r.avg)?),
            tx_id: r.tx_id,
            label: r
                .label
                .map(|l| enum_of("fills.label", &l, Label::parse))
                .transpose()?,
            pnl: r
                .pnl
                .map(|p| i128_of("fills.pnl", &p).map(Pnl::new))
                .transpose()?,
            at: r.at,
            closed_at: r.closed_at,
        })
    }

    /// Closes a fill with its realised P&L.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id.
    pub async fn close_fill(
        &self,
        id: Uuid,
        pnl: Pnl,
        at: DateTime<Utc>,
    ) -> Result<(), StoreError> {
        let done = sqlx::query!(
            "update fills set pnl = $2::text::numeric, closed_at = $3 where id = $1",
            id,
            dec_i(pnl.get()),
            at
        )
        .execute(&self.pool)
        .await?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound("fill"));
        }
        Ok(())
    }

    /// Stores or replaces a markout.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] for an unknown fill.
    pub async fn insert_markout(&self, m: &Markout) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into markouts (fill_id, horizon_s, markout_bps) values ($1, $2, $3)
             on conflict (fill_id, horizon_s) do update set markout_bps = excluded.markout_bps",
            m.fill_id,
            i32_of("horizon_s", m.horizon_s)?,
            m.markout_bps
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Markouts of a fill, shortest horizon first.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] or [`StoreError::Corrupt`].
    pub async fn markouts(&self, fill_id: Uuid) -> Result<Vec<Markout>, StoreError> {
        let rows = sqlx::query!(
            "select fill_id, horizon_s, markout_bps from markouts where fill_id = $1 order by horizon_s",
            fill_id
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(Markout {
                    fill_id: r.fill_id,
                    horizon_s: u32_of("markouts.horizon_s", r.horizon_s)?,
                    markout_bps: r.markout_bps,
                })
            })
            .collect()
    }
}
