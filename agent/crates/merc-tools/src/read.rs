//! Read tools (docs/TOOLS.md §3): snapshot, mirror node and stored history.
//!
//! Snapshot tools answer from the Observe snapshot so a re-run sees the same data.
//!
//! Imports: `merc-chain` ([`MirrorReader`]), `merc-store`, `merc-models` ([`Embedder`]),
//! `merc-domain`, `serde`, `schemars`, `chrono`.
//! Exports: the input types of the read tools. The tools are `ToolBox` methods.

use std::collections::BTreeSet;

use chrono::{DateTime, Utc};
use merc_chain::MirrorReader;
use merc_domain::{HistoryQuery, Observation};
use merc_models::Embedder;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::compute::{SideArg, parse};
use crate::num::nat;
use crate::session::find_pool;
use crate::{Session, ToolBox, ToolError};

/// Input of tools that take no arguments.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoInput {}

/// `get_pool` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GetPoolIn {
    /// Pool EVM address from the snapshot.
    pub pool: String,
}

/// `recent_swaps` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RecentSwapsIn {
    /// Pool EVM address from the snapshot.
    pub pool: String,
    /// Only swaps at or after this time.
    #[serde(default)]
    pub since: Option<DateTime<Utc>>,
    /// At most this many swaps (1 to 50, default 20).
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `trace_wallet` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TraceWalletIn {
    /// Account id (`0.0.n`) or EVM address.
    pub account: String,
    /// Hops to follow through senders, 1 to 3 (default 1).
    #[serde(default = "one")]
    pub hops: u8,
}

/// Default hop count.
const fn one() -> u8 {
    1
}

/// `token_info` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TokenInfoIn {
    /// Token id (`0.0.n`).
    pub token_id: String,
}

/// `contract_changes` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ContractChangesIn {
    /// Contract id or EVM address.
    pub contract: String,
}

/// `protocol_feed` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtocolFeedIn {
    /// Feed id from `config/feeds.json`.
    #[serde(default)]
    pub source: Option<String>,
    /// Match any of these tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Only items published at or after this time.
    pub since: DateTime<Utc>,
    /// At most this many headlines (1 to 50, default 20).
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `read_feed_item` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReadFeedItemIn {
    /// Item id from `protocol_feed`.
    pub id: Uuid,
    /// Page from 0.
    #[serde(default)]
    pub page: u32,
}

/// `playbook_search` input.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PlaybookSearchIn {
    /// What to look for.
    pub query: String,
    /// Number of lessons, 1 to 10 (default 5).
    #[serde(default = "five")]
    pub k: u32,
}

/// Default lesson count.
const fn five() -> u32 {
    5
}

/// Largest number of accounts followed per hop in `trace_wallet`.
const TRACE_FANOUT: usize = 5;
/// Transactions read per account in `trace_wallet`.
const TRACE_TXS: u32 = 10;

/// Clamps an optional page size to 1..=50 with a default of 20.
fn page_size(limit: Option<u32>) -> u32 {
    limit.unwrap_or(20).clamp(1, 50)
}

/// Names of the read tools that answer from the snapshot alone. Guard re-runs them.
pub const SNAPSHOT_READS: [&str; 3] = ["get_rates", "get_pool", "recent_swaps"];

/// Pool state with money as decimal strings.
fn pool_json(obs: &Observation) -> Value {
    let p = &obs.pool;
    json!({
        "address": p.address,
        "price": nat(p.price.get()),
        "fee_bps": p.fee_bps.get(),
        "reserve_token": nat(p.reserve_token.get()),
        "reserve_underlying": nat(p.reserve_underlying.get()),
    })
}

/// Runs a snapshot read tool. Returns `None` when `tool` does not read the snapshot.
///
/// Pure: the same input and snapshot give the same output, so Guard can re-run it.
pub(crate) fn snapshot_read(
    tool: &str,
    input: &Value,
    snapshot: &[Observation],
) -> Result<Option<(Value, Option<Uuid>)>, ToolError> {
    let answer = match tool {
        "get_rates" => {
            let _: NoInput = parse(tool, input)?;
            let rates: Vec<Value> = snapshot
                .iter()
                .map(|o| json!({"token": o.token, "rate": nat(o.rate.get()), "at": o.at, "observation": o.id}))
                .collect();
            (json!({ "rates": rates }), snapshot.first().map(|o| o.id))
        }
        "get_pool" => {
            let i: GetPoolIn = parse(tool, input)?;
            let obs = find_pool(snapshot, &i.pool)?;
            let out = json!({"token": obs.token, "rate": nat(obs.rate.get()), "gap_bps": obs.gap_bps,
                             "pool": pool_json(obs)});
            (out, Some(obs.id))
        }
        "recent_swaps" => {
            let i: RecentSwapsIn = parse(tool, input)?;
            let obs = find_pool(snapshot, &i.pool)?;
            let take = usize::try_from(page_size(i.limit)).unwrap_or(20);
            let swaps: Vec<Value> = obs
                .swaps
                .iter()
                .filter(|s| i.since.is_none_or(|t| s.at >= t))
                .take(take)
                .map(|s| json!({"tx_id": s.tx_id, "account": s.account, "side": SideArg::from(s.side),
                                "amount": nat(s.amount.get()), "price": nat(s.price.get()), "at": s.at}))
                .collect();
            (json!({ "swaps": swaps }), Some(obs.id))
        }
        _ => return Ok(None),
    };
    Ok(Some(answer))
}

impl<M: MirrorReader, E: Embedder> ToolBox<M, E> {
    /// Runs a read tool. Returns (output, snapshot id).
    #[allow(clippy::too_many_lines, reason = "one flat dispatch arm per tool")]
    pub(crate) async fn read(
        &self,
        tool: &str,
        input: &Value,
        session: &Session,
    ) -> Result<(Value, Option<Uuid>), ToolError> {
        if let Some(answer) = snapshot_read(tool, input, session.snapshot())? {
            return Ok(answer);
        }
        let first = session.snapshot().first().map(|o| o.id);
        match tool {
            "trace_wallet" => {
                let i: TraceWalletIn = parse(tool, input)?;
                Ok((self.trace_wallet(tool, &i).await?, first))
            }
            "token_info" => {
                let i: TokenInfoIn = parse(tool, input)?;
                let t = self.mirror.token_info(&i.token_id).await?;
                let out = json!({"token_id": t.token_id, "symbol": t.symbol, "decimals": t.decimals,
                                 "total_supply": nat(t.total_supply.get()), "keys": t.keys});
                Ok((out, first))
            }
            "contract_changes" => {
                let i: ContractChangesIn = parse(tool, input)?;
                let info = self.mirror.contract_info(&i.contract).await?;
                let current = info.bytecode_hash.to_string();
                let before = session.snapshot().iter().find_map(|o| {
                    o.code_hashes
                        .iter()
                        .find(|(k, _)| {
                            k.eq_ignore_ascii_case(&info.evm_address)
                                || k.as_str() == info.contract_id
                        })
                        .map(|(_, v)| v.clone())
                });
                let changed = before
                    .as_ref()
                    .is_some_and(|b| !b.eq_ignore_ascii_case(&current));
                let out = json!({"contract": info, "snapshot_hash": before, "changed": changed});
                Ok((out, first))
            }
            "protocol_feed" => {
                let i: ProtocolFeedIn = parse(tool, input)?;
                let heads = self
                    .store()?
                    .feed_headlines(i.source.as_deref(), &i.tags, i.since, page_size(i.limit))
                    .await?;
                Ok((json!({ "items": heads }), first))
            }
            "read_feed_item" => {
                let i: ReadFeedItemIn = parse(tool, input)?;
                let page = self.store()?.feed_item_page(i.id, i.page).await?;
                Ok((serde_json::to_value(page)?, first))
            }
            "playbook_search" => {
                let i: PlaybookSearchIn = parse(tool, input)?;
                if i.query.trim().is_empty() {
                    return Err(ToolError::bad(tool, "query is empty"));
                }
                let store = self.store()?;
                let vector = self.embedder.embed(&i.query).await?;
                let hits = store.playbook_search(&vector, i.k.clamp(1, 10)).await?;
                Ok((json!({ "lessons": hits }), first))
            }
            "query_history" => {
                let q: HistoryQuery = parse(tool, input)?;
                let page = self.store()?.query_history(&q).await?;
                Ok((serde_json::to_value(page)?, first))
            }
            "ratio_forecast_inputs" => Err(ToolError::Unavailable("ratio_forecast_inputs")),
            other => Err(ToolError::UnknownTool(other.to_owned())),
        }
    }

    /// Follows senders breadth-first for up to `hops` levels, a few accounts per level.
    async fn trace_wallet(&self, tool: &str, i: &TraceWalletIn) -> Result<Value, ToolError> {
        if !(1..=3).contains(&i.hops) {
            return Err(ToolError::bad(tool, "hops must be 1 to 3"));
        }
        let mut seen: BTreeSet<String> = BTreeSet::from([i.account.clone()]);
        let mut level = vec![i.account.clone()];
        let mut accounts = Vec::new();
        for depth in 0..i.hops {
            let mut next = Vec::new();
            for account in &level {
                let info = self.mirror.account_info(account).await?;
                let txs = self.mirror.account_transactions(account, TRACE_TXS).await?;
                for sender in txs.iter().flat_map(|t| t.senders.iter()) {
                    if next.len() < TRACE_FANOUT && seen.insert(sender.clone()) {
                        next.push(sender.clone());
                    }
                }
                let info = json!({"account": info.account, "evm_address": info.evm_address,
                                  "created_at": info.created_at, "balance": nat(info.balance.get())});
                accounts.push(json!({"depth": depth, "info": info, "transactions": txs}));
            }
            level = next;
            if level.is_empty() {
                break;
            }
        }
        Ok(json!({ "root": i.account, "accounts": accounts }))
    }
}
