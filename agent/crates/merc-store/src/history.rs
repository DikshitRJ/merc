//! `query_history`: typed filters mapped onto fixed prepared statements (docs/TOOLS.md §3).
//!
//! Each [`HistoryKind`] has one statement. A filter that does not apply to a kind is an error,
//! so a model never thinks a filter worked when it did not. Money is returned as strings.
//!
//! Imports: `merc-domain` ([`HistoryQuery`] and its enums), `sqlx`, `serde_json`.
//! Exports: [`HistoryPage`] and the `Store` method `query_history`.

use merc_domain::{DomainError, HistoryKind, HistoryQuery, HistorySort};
use serde::Serialize;
use serde_json::Value;

use crate::codec::{dec, i64_of, serde_name};
use crate::{Store, StoreError};

/// One page of history rows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HistoryPage {
    /// What was listed.
    pub kind: HistoryKind,
    /// Page number from 0.
    pub page: u32,
    /// Page size.
    pub limit: u32,
    /// Rows as JSON objects.
    pub rows: Vec<Value>,
}

/// An optional filter of [`HistoryQuery`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    Token,
    Label,
    Side,
    Outcome,
    Amount,
}

/// True when `kind` supports `filter`.
const fn accepts(kind: HistoryKind, filter: Filter) -> bool {
    match kind {
        HistoryKind::Fill => true,
        HistoryKind::Rfq => matches!(filter, Filter::Token | Filter::Amount),
        HistoryKind::Quote => matches!(filter, Filter::Token),
        HistoryKind::Card => matches!(filter, Filter::Token | Filter::Label),
        HistoryKind::Label => matches!(filter, Filter::Label),
        HistoryKind::PostMortem | HistoryKind::Payment | HistoryKind::Action => false,
    }
}

/// Rejects filters that the kind does not support.
fn check_filters(q: &HistoryQuery) -> Result<(), DomainError> {
    let used = [
        (Filter::Token, q.token.is_some()),
        (Filter::Label, q.label.is_some()),
        (Filter::Side, q.side.is_some()),
        (Filter::Outcome, q.outcome.is_some()),
        (
            Filter::Amount,
            q.min_amount.is_some() || q.max_amount.is_some(),
        ),
    ];
    if used
        .iter()
        .any(|&(filter, set)| set && !accepts(q.kind, filter))
    {
        return Err(DomainError::InvalidQuery(
            "a filter does not apply to this kind",
        ));
    }
    if q.kind != HistoryKind::Fill && q.sort != HistorySort::TimeDesc {
        return Err(DomainError::InvalidQuery("pnl sorts apply to fills only"));
    }
    Ok(())
}

impl Store {
    /// Runs the prepared statement for `q.kind` with the query's filters.
    ///
    /// # Errors
    /// Returns [`StoreError::Domain`] for an invalid query and [`StoreError::Db`] otherwise.
    #[allow(clippy::too_many_lines)]
    pub async fn query_history(&self, q: &HistoryQuery) -> Result<HistoryPage, StoreError> {
        q.validate()?;
        check_filters(q)?;
        let token = q.token.map(|t| serde_name(&t)).transpose()?;
        let label = q.label.map(|l| l.as_str().to_owned());
        let side = q.side.map(|s| serde_name(&s)).transpose()?;
        let outcome = q.outcome.map(|o| serde_name(&o)).transpose()?;
        let min = q.min_amount.map(|a| dec(a.get()));
        let max = q.max_amount.map(|a| dec(a.get()));
        let sort = serde_name(&q.sort)?;
        let limit = i64::from(q.limit);
        let offset = i64_of("offset", q.offset())?;
        let pool = &self.pool;

        let rows: Vec<Value> = match q.kind {
            HistoryKind::Fill => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', id, 'source', source, 'token', token, 'side', side,
                         'amount', amount::text, 'avg_price_e8', avg_price_e8::text, 'tx_id', tx_id,
                         'label', label, 'pnl', pnl::text, 'at', at, 'closed_at', closed_at) as "row!"
                       from fills
                       where ($1::text is null or token = $1) and ($2::text is null or label = $2)
                         and ($3::text is null or side = $3)
                         and ($4::timestamptz is null or at >= $4) and ($5::timestamptz is null or at < $5)
                         and ($6::text is null
                              or ($6 = 'open' and closed_at is null)
                              or ($6 = 'profit' and closed_at is not null and pnl > 0)
                              or ($6 = 'loss' and closed_at is not null and pnl <= 0))
                         and ($7::text is null or amount >= $7::text::numeric)
                         and ($8::text is null or amount <= $8::text::numeric)
                       order by case when $9 = 'pnl_desc' then pnl end desc nulls last,
                                case when $9 = 'pnl_asc' then pnl end asc nulls last,
                                at desc, id
                       limit $10 offset $11"#,
                    token, label, side, q.from, q.to, outcome, min, max, sort, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::Rfq => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', id, 'counterparty', counterparty, 'token', token,
                         'amount', amount::text, 'status', status, 'created_at', created_at) as "row!"
                       from rfqs
                       where ($1::text is null or token = $1)
                         and ($2::timestamptz is null or created_at >= $2)
                         and ($3::timestamptz is null or created_at < $3)
                         and ($4::text is null or amount >= $4::text::numeric)
                         and ($5::text is null or amount <= $5::text::numeric)
                       order by created_at desc, id limit $6 offset $7"#,
                    token, q.from, q.to, min, max, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::Quote => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', q.id, 'rfq_id', q.rfq_id, 'token', r.token,
                         'counterparty', r.counterparty, 'price_e8', q.price_e8::text,
                         'bound_e8', q.bound_e8::text, 'nonce', q.nonce::text, 'expiry', q.expiry,
                         'created_at', q.created_at) as "row!"
                       from quotes q join rfqs r on r.id = q.rfq_id
                       where ($1::text is null or r.token = $1)
                         and ($2::timestamptz is null or q.created_at >= $2)
                         and ($3::timestamptz is null or q.created_at < $3)
                       order by q.created_at desc, q.id limit $4 offset $5"#,
                    token, q.from, q.to, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::Card => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', id, 'tick_id', tick_id, 'token', token, 'r_min_e8', r_min_e8::text,
                         'horizon_h', horizon_h, 'label', label, 'p_used_ppm', p_used_ppm,
                         'watch', watch, 'hcs_seq', hcs_seq, 'created_at', created_at) as "row!"
                       from cards
                       where ($1::text is null or token = $1) and ($2::text is null or label = $2)
                         and ($3::timestamptz is null or created_at >= $3)
                         and ($4::timestamptz is null or created_at < $4)
                       order by created_at desc, id limit $5 offset $6"#,
                    token, label, q.from, q.to, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::Label => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', id, 'tick_id', tick_id, 'label', label, 'label_probs', label_probs,
                         'p_raw_ppm', p_raw_ppm, 'p_used_ppm', p_used_ppm,
                         'second_look', second_look, 'held', held, 'at', at) as "row!"
                       from judgments
                       where ($1::text is null or label = $1)
                         and ($2::timestamptz is null or at >= $2) and ($3::timestamptz is null or at < $3)
                       order by at desc, id limit $4 offset $5"#,
                    label, q.from, q.to, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::PostMortem => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', p.id, 'body', p.body, 'created_at', p.created_at,
                         'fills', coalesce((select jsonb_agg(f.fill_id) from post_mortem_fills f
                                            where f.post_mortem_id = p.id), '[]'::jsonb)) as "row!"
                       from post_mortems p
                       where ($1::timestamptz is null or p.created_at >= $1)
                         and ($2::timestamptz is null or p.created_at < $2)
                       order by p.created_at desc, p.id limit $3 offset $4"#,
                    q.from, q.to, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::Payment => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', id, 'tick_id', tick_id, 'kind', kind, 'model', model,
                         'usd_micros', usd_micros::text, 'base_tx', base_tx, 'at', at) as "row!"
                       from payments
                       where ($1::timestamptz is null or at >= $1) and ($2::timestamptz is null or at < $2)
                       order by at desc, id limit $3 offset $4"#,
                    q.from, q.to, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
            HistoryKind::Action => {
                sqlx::query_scalar!(
                    r#"select jsonb_build_object(
                         'id', id, 'tick_id', tick_id, 'plan_id', plan_id, 'step', step,
                         'call', call, 'tx_id', tx_id, 'status', status,
                         'created_at', created_at) as "row!"
                       from actions
                       where ($1::timestamptz is null or created_at >= $1)
                         and ($2::timestamptz is null or created_at < $2)
                       order by created_at desc, id limit $3 offset $4"#,
                    q.from, q.to, limit, offset
                )
                .fetch_all(pool)
                .await?
            }
        };
        Ok(HistoryPage {
            kind: q.kind,
            page: q.page,
            limit: q.limit,
            rows,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_that_do_not_apply_are_rejected() {
        let mut q = HistoryQuery::new(HistoryKind::Payment);
        q.token = Some(merc_domain::Token::Hbarx);
        assert!(check_filters(&q).is_err());

        let mut q = HistoryQuery::new(HistoryKind::Card);
        q.sort = HistorySort::PnlDesc;
        assert!(check_filters(&q).is_err());

        let mut q = HistoryQuery::new(HistoryKind::Fill);
        q.side = Some(merc_domain::Side::Buy);
        q.sort = HistorySort::PnlAsc;
        assert!(check_filters(&q).is_ok());
    }
}
