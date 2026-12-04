//! Mirror node REST client (`/api/v1`) and the parsers for its JSON.
//!
//! The parsers are pure functions so tests feed them recorded fixtures.
//!
//! Imports: `reqwest`, `serde_json`, `sha2` (bytecode hash), `alloy::hex`, `chrono`,
//! `merc-domain` ([`TokenKeys`], [`Hash32`], [`Amount`]).
//! Exports: [`MirrorClient`], [`parse_token`], [`parse_account`], [`parse_transactions`],
//! [`parse_contract`], [`parse_logs`], [`parse_timestamp`].

use std::time::Duration;

use chrono::{DateTime, Utc};
use merc_domain::{Amount, Hash32, TokenKeys};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::ChainError;
use crate::net::{RetryPolicy, retry_read, within};
use crate::traits::MirrorReader;
use crate::types::{AccountInfo, AccountTx, ContractInfo, ContractLog, TokenInfo};

/// Largest page the client asks for.
const MAX_LIMIT: u32 = 100;

/// A missing or mistyped field.
fn missing(field: &str) -> ChainError {
    ChainError::Decode(format!("mirror field {field}"))
}

/// A string field.
fn text(v: &Value, field: &str) -> Result<String, ChainError> {
    v.get(field)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| missing(field))
}

/// An integer that the mirror node sends as a number or a string.
fn integer(v: &Value, field: &str) -> Result<u128, ChainError> {
    match v.get(field) {
        Some(Value::Number(n)) => n.as_u64().map(u128::from).ok_or_else(|| missing(field)),
        Some(Value::String(s)) => s.parse().map_err(|_| missing(field)),
        _ => Err(missing(field)),
    }
}

/// The `key` of a key object, or `None` for null.
fn key(v: &Value, field: &str) -> Option<String> {
    v.get(field)?.get("key")?.as_str().map(str::to_owned)
}

/// Parses a mirror timestamp `seconds.nanoseconds`.
///
/// # Errors
/// Returns [`ChainError::Decode`] for a malformed value.
pub fn parse_timestamp(s: &str) -> Result<DateTime<Utc>, ChainError> {
    let bad = || ChainError::Decode(format!("timestamp {s:?}"));
    let (secs, frac) = s.split_once('.').unwrap_or((s, "0"));
    if frac.is_empty() || frac.len() > 9 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let secs: i64 = secs.parse().map_err(|_| bad())?;
    let nanos: u32 = format!("{frac:0<9}").parse().map_err(|_| bad())?;
    DateTime::from_timestamp(secs, nanos).ok_or_else(bad)
}

/// Parses `GET /tokens/{id}`.
///
/// # Errors
/// Returns [`ChainError::Decode`] when a field is missing or malformed.
pub fn parse_token(v: &Value) -> Result<TokenInfo, ChainError> {
    Ok(TokenInfo {
        token_id: text(v, "token_id")?,
        symbol: text(v, "symbol")?,
        decimals: u32::try_from(integer(v, "decimals")?).map_err(|_| missing("decimals"))?,
        total_supply: Amount::new(integer(v, "total_supply")?),
        keys: TokenKeys {
            admin: key(v, "admin_key"),
            supply: key(v, "supply_key"),
            pause: key(v, "pause_key"),
            kyc: key(v, "kyc_key"),
            freeze: key(v, "freeze_key"),
            paused: v.get("pause_status").and_then(Value::as_str) == Some("PAUSED"),
        },
    })
}

/// Parses `GET /accounts/{id}`.
///
/// # Errors
/// Returns [`ChainError::Decode`] when a field is missing or malformed.
pub fn parse_account(v: &Value) -> Result<AccountInfo, ChainError> {
    let created_at = match v.get("created_timestamp").and_then(Value::as_str) {
        Some(ts) => Some(parse_timestamp(ts)?),
        None => None,
    };
    let balance = v.get("balance").ok_or_else(|| missing("balance"))?;
    Ok(AccountInfo {
        account: text(v, "account")?,
        evm_address: v
            .get("evm_address")
            .and_then(Value::as_str)
            .map(str::to_owned),
        created_at,
        balance: Amount::new(integer(balance, "balance")?),
    })
}

/// Parses `GET /transactions`. Senders are the accounts with a negative HBAR or token transfer.
///
/// # Errors
/// Returns [`ChainError::Decode`] when a field is missing or malformed.
pub fn parse_transactions(v: &Value) -> Result<Vec<AccountTx>, ChainError> {
    let list = v
        .get("transactions")
        .and_then(Value::as_array)
        .ok_or_else(|| missing("transactions"))?;
    list.iter()
        .map(|t| {
            let mut senders: Vec<String> = Vec::new();
            for field in ["transfers", "token_transfers"] {
                for tr in t.get(field).and_then(Value::as_array).into_iter().flatten() {
                    let negative = tr
                        .get("amount")
                        .and_then(Value::as_i64)
                        .is_some_and(|a| a < 0);
                    if let (true, Some(acc)) = (negative, tr.get("account").and_then(Value::as_str))
                        && !senders.iter().any(|s| s == acc)
                    {
                        senders.push(acc.to_owned());
                    }
                }
            }
            Ok(AccountTx {
                tx_id: text(t, "transaction_id")?,
                at: parse_timestamp(&text(t, "consensus_timestamp")?)?,
                name: text(t, "name")?,
                result: text(t, "result")?,
                senders,
            })
        })
        .collect()
}

/// Parses `GET /contracts/{id}`. The bytecode hash is SHA-256 of the runtime bytecode bytes.
///
/// # Errors
/// Returns [`ChainError::Decode`] when a field is missing or the bytecode is not hex.
pub fn parse_contract(v: &Value) -> Result<ContractInfo, ChainError> {
    let code = text(v, "runtime_bytecode")?;
    let bytes = alloy::hex::decode(code.trim_start_matches("0x"))
        .map_err(|_| ChainError::Decode("runtime_bytecode is not hex".into()))?;
    Ok(ContractInfo {
        contract_id: text(v, "contract_id")?,
        evm_address: text(v, "evm_address")?,
        bytecode_hash: Hash32(Sha256::digest(&bytes).into()),
        admin_key: key(v, "admin_key"),
    })
}

/// Parses `GET /contracts/{id}/results/logs`.
///
/// # Errors
/// Returns [`ChainError::Decode`] when a field is missing or malformed.
pub fn parse_logs(v: &Value) -> Result<Vec<ContractLog>, ChainError> {
    let list = v
        .get("logs")
        .and_then(Value::as_array)
        .ok_or_else(|| missing("logs"))?;
    list.iter()
        .map(|l| {
            let topics = l
                .get("topics")
                .and_then(Value::as_array)
                .ok_or_else(|| missing("topics"))?
                .iter()
                .map(|t| {
                    t.as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| missing("topics"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(ContractLog {
                tx_hash: text(l, "transaction_hash")?,
                at: parse_timestamp(&text(l, "timestamp")?)?,
                topics,
                data: text(l, "data")?,
            })
        })
        .collect()
}

/// Rejects ids that could change the request path: only `[A-Za-z0-9-]` segments joined by
/// dots, so `.`, `..` and empty segments fail.
fn id(s: &str) -> Result<&str, ChainError> {
    let ok = !s.is_empty()
        && s.len() <= 64
        && s.split('.').all(|seg| {
            !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    if ok {
        Ok(s)
    } else {
        Err(ChainError::InvalidInput("mirror id"))
    }
}

/// Mirror node REST client.
#[derive(Debug, Clone)]
pub struct MirrorClient {
    base: String,
    http: reqwest::Client,
    timeout: Duration,
    retry: RetryPolicy,
}

impl MirrorClient {
    /// A client for `base` (`HEDERA_MIRROR_URL`, for example
    /// `https://testnet.mirrornode.hedera.com`).
    ///
    /// # Errors
    /// Returns [`ChainError::Http`] when the HTTP client cannot be built.
    pub fn new(base: &str, timeout: Duration) -> Result<Self, ChainError> {
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            http: reqwest::Client::builder().timeout(timeout).build()?,
            timeout,
            retry: RetryPolicy::default(),
        })
    }

    /// Sets the retry policy. Every mirror call is a read, so all of them may retry.
    #[must_use]
    pub const fn with_retry(mut self, retry: RetryPolicy) -> Self {
        self.retry = retry;
        self
    }

    /// `GET /api/v1{path}` as JSON, with a timeout and retries.
    async fn get(&self, path: &str) -> Result<Value, ChainError> {
        retry_read(&self.retry, || within(self.timeout, self.get_once(path))).await
    }

    /// One `GET /api/v1{path}`.
    async fn get_once(&self, path: &str) -> Result<Value, ChainError> {
        let url = format!("{}/api/v1{path}", self.base);
        let response = self.http.get(&url).send().await?;
        let status = response.status();
        if !status.is_success() {
            return Err(ChainError::Mirror {
                status: status.as_u16(),
                path: path.to_owned(),
            });
        }
        Ok(response.json().await?)
    }
}

impl MirrorReader for MirrorClient {
    async fn token_info(&self, token_id: &str) -> Result<TokenInfo, ChainError> {
        parse_token(&self.get(&format!("/tokens/{}", id(token_id)?)).await?)
    }

    async fn account_info(&self, account: &str) -> Result<AccountInfo, ChainError> {
        parse_account(&self.get(&format!("/accounts/{}", id(account)?)).await?)
    }

    async fn account_transactions(
        &self,
        account: &str,
        limit: u32,
    ) -> Result<Vec<AccountTx>, ChainError> {
        let path = format!(
            "/transactions?account.id={}&limit={}&order=desc",
            id(account)?,
            limit.clamp(1, MAX_LIMIT)
        );
        parse_transactions(&self.get(&path).await?)
    }

    async fn contract_info(&self, contract: &str) -> Result<ContractInfo, ChainError> {
        parse_contract(&self.get(&format!("/contracts/{}", id(contract)?)).await?)
    }

    async fn contract_logs(
        &self,
        contract: &str,
        since: DateTime<Utc>,
        limit: u32,
    ) -> Result<Vec<ContractLog>, ChainError> {
        let path = format!(
            "/contracts/{}/results/logs?timestamp=gte:{}.{:09}&limit={}&order=asc",
            id(contract)?,
            since.timestamp(),
            since.timestamp_subsec_nanos(),
            limit.clamp(1, MAX_LIMIT)
        );
        parse_logs(&self.get(&path).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_parse_and_reject_garbage() {
        let t = parse_timestamp("1700000000.000000123").unwrap();
        assert_eq!(
            (t.timestamp(), t.timestamp_subsec_nanos()),
            (1_700_000_000, 123)
        );
        assert_eq!(
            parse_timestamp("1700000000.5")
                .unwrap()
                .timestamp_subsec_nanos(),
            500_000_000
        );
        assert_eq!(
            parse_timestamp("1700000000").unwrap().timestamp(),
            1_700_000_000
        );
        for bad in ["", "x.1", "1.", "1.1234567890", "1.-5"] {
            assert!(parse_timestamp(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn ids_cannot_change_the_path() {
        assert!(id("0.0.1234").is_ok());
        assert!(id("0x00000000000000000000000000000000004a3b2c").is_ok());
        for bad in [
            "",
            ".",
            "..",
            "../admin",
            "0..1",
            ".0.1",
            "0.0.1.",
            "0.0.1?x=1",
            "0.0.1/logs",
            "a b",
        ] {
            assert!(id(bad).is_err(), "{bad}");
        }
    }
}
