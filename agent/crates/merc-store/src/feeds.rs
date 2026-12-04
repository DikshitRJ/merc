//! Feed registry and items. Tools return headlines first; `read_feed_item` pages the body.
//!
//! Imports: `sqlx`, `serde`, `serde_json`, `uuid`, `chrono`.
//! Exports: [`NewFeedItem`], [`FeedHeadline`], [`FeedItemPage`] and the `Store` methods
//! `upsert_feed`, `upsert_feed_item`, `feed_headlines`, `feed_item_page`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::codec::{i64_of, vector_text};
use crate::{Store, StoreError};

/// Characters per page of `read_feed_item` (about 2,000 tokens at 4 characters a token).
pub const FEED_PAGE_CHARS: usize = 8_000;

/// A feed item to store.
#[derive(Debug, Clone, PartialEq)]
pub struct NewFeedItem {
    /// Feed id from `config/feeds.json`.
    pub feed_id: String,
    /// Item URL (unique per feed).
    pub url: String,
    /// Headline.
    pub title: String,
    /// Full text.
    pub body: String,
    /// Short summary (about 60 words).
    pub summary: String,
    /// Tags.
    pub tags: Vec<String>,
    /// Publication time.
    pub published_at: DateTime<Utc>,
    /// Embedding of the summary, if computed.
    pub embedding: Option<Vec<f32>>,
}

/// A headline returned by `protocol_feed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeedHeadline {
    /// Item id.
    pub id: Uuid,
    /// Feed id.
    pub feed_id: String,
    /// Headline.
    pub title: String,
    /// Summary.
    pub summary: String,
    /// Publication time.
    pub published_at: DateTime<Utc>,
}

/// One page of a feed item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FeedItemPage {
    /// Item id.
    pub id: Uuid,
    /// Headline.
    pub title: String,
    /// Page number from 0.
    pub page: u32,
    /// Number of pages.
    pub pages: u32,
    /// The text of this page.
    pub text: String,
}

impl Store {
    /// Creates or updates a feed.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn upsert_feed(
        &self,
        id: &str,
        kind: &str,
        enabled: bool,
        config: &Value,
    ) -> Result<(), StoreError> {
        sqlx::query!(
            "insert into feeds (id, kind, enabled, config) values ($1, $2, $3, $4)
             on conflict (id) do update set kind = excluded.kind, enabled = excluded.enabled,
                                             config = excluded.config",
            id,
            kind,
            enabled,
            config
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Stores a feed item, or updates it when the feed already has its URL. Returns its id.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] for an unknown feed and [`StoreError::BadEmbedding`].
    pub async fn upsert_feed_item(&self, item: &NewFeedItem) -> Result<Uuid, StoreError> {
        let embedding = item.embedding.as_deref().map(vector_text).transpose()?;
        let id = sqlx::query_scalar!(
            "insert into feed_items (id, feed_id, url, title, body, summary, tags, published_at, embedding)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::vector)
             on conflict (feed_id, url) do update set title = excluded.title, body = excluded.body,
                 summary = excluded.summary, tags = excluded.tags,
                 published_at = excluded.published_at,
                 embedding = coalesce(excluded.embedding, feed_items.embedding)
             returning id",
            Uuid::now_v7(),
            item.feed_id,
            item.url,
            item.title,
            item.body,
            item.summary,
            &item.tags,
            item.published_at,
            embedding
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(id)
    }

    /// Headlines of enabled feeds since `since`, newest first. `tags` matches any tag.
    ///
    /// # Errors
    /// Returns [`StoreError::Db`] on a database error.
    pub async fn feed_headlines(
        &self,
        source: Option<&str>,
        tags: &[String],
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<FeedHeadline>, StoreError> {
        let rows = sqlx::query_as!(
            FeedHeadline,
            "select i.id, i.feed_id, i.title, i.summary, i.published_at
             from feed_items i join feeds f on f.id = i.feed_id
             where f.enabled and i.published_at >= $1
               and ($2::text is null or i.feed_id = $2)
               and (cardinality($3::text[]) = 0 or i.tags && $3)
             order by i.published_at desc limit $4",
            since,
            source,
            tags,
            i64_of("limit", u64::from(limit.clamp(1, 50)))?
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    /// Page `page` (from 0) of a feed item, [`FEED_PAGE_CHARS`] characters each.
    ///
    /// # Errors
    /// Returns [`StoreError::NotFound`] for an unknown id or a page past the end.
    pub async fn feed_item_page(&self, id: Uuid, page: u32) -> Result<FeedItemPage, StoreError> {
        let row = sqlx::query!("select title, body from feed_items where id = $1", id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(StoreError::NotFound("feed item"))?;
        let chars: Vec<char> = row.body.chars().collect();
        let pages = chars.len().div_ceil(FEED_PAGE_CHARS).max(1);
        let pages_u32 = u32::try_from(pages).map_err(|_| StoreError::OutOfRange("pages"))?;
        if page >= pages_u32 {
            return Err(StoreError::NotFound("feed item page"));
        }
        let start = usize::try_from(page)
            .map_err(|_| StoreError::OutOfRange("page"))?
            .saturating_mul(FEED_PAGE_CHARS);
        let text: String = chars.iter().skip(start).take(FEED_PAGE_CHARS).collect();
        Ok(FeedItemPage {
            id,
            title: row.title,
            page,
            pages: pages_u32,
            text,
        })
    }
}
