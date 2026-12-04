//! Timeouts and retries for network calls (docs/CONTRIBUTING.md §4).
//!
//! Every network call runs under a timeout. Reads may retry with capped exponential backoff;
//! sends never retry, because a repeated send can move money twice.
//!
//! Imports: `tokio::time`, [`ChainError`].
//! Exports: [`Timeouts`], [`RetryPolicy`].

use std::future::Future;
use std::time::Duration;

use crate::ChainError;

/// Time limits for one network call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    /// A read: `eth_call`, a mirror GET.
    pub read: Duration,
    /// Sending a transaction until the node accepts it.
    pub send: Duration,
    /// Waiting for a receipt, a record or consensus.
    pub confirm: Duration,
}

impl Default for Timeouts {
    fn default() -> Self {
        Self {
            read: Duration::from_secs(10),
            send: Duration::from_secs(30),
            confirm: Duration::from_secs(120),
        }
    }
}

/// Retries for idempotent reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Tries in total, at least 1.
    pub attempts: u32,
    /// Wait before the second try. Each later wait doubles.
    pub base: Duration,
    /// Longest wait between tries.
    pub cap: Duration,
}

impl RetryPolicy {
    /// One try, no retry.
    pub const NONE: Self = Self {
        attempts: 1,
        base: Duration::ZERO,
        cap: Duration::ZERO,
    };
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            attempts: 3,
            base: Duration::from_millis(250),
            cap: Duration::from_secs(4),
        }
    }
}

impl ChainError {
    /// True for errors a read may retry: timeouts, transport errors, HTTP 429 and 5xx.
    #[must_use]
    pub fn is_transient(&self) -> bool {
        match self {
            Self::Timeout(_) | Self::Rpc(_) | Self::Http(_) => true,
            Self::Mirror { status, .. } => *status == 429 || *status >= 500,
            _ => false,
        }
    }
}

/// Runs `call` with a time limit. Past it, returns [`ChainError::Timeout`].
pub(crate) async fn within<T>(
    limit: Duration,
    call: impl Future<Output = Result<T, ChainError>>,
) -> Result<T, ChainError> {
    let millis = u64::try_from(limit.as_millis()).unwrap_or(u64::MAX);
    tokio::time::timeout(limit, call)
        .await
        .unwrap_or(Err(ChainError::Timeout(millis)))
}

/// Runs the read `op` and retries transient errors as `policy` allows. Never use it for a send.
pub(crate) async fn retry_read<T, F, Fut>(policy: &RetryPolicy, mut op: F) -> Result<T, ChainError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, ChainError>>,
{
    let mut delay = policy.base;
    let mut attempt: u32 = 1;
    loop {
        match op().await {
            Err(e) if attempt < policy.attempts && e.is_transient() => {
                tracing::warn!(attempt, error = %e, "read failed, retrying");
                tokio::time::sleep(delay).await;
                delay = delay.saturating_mul(2).min(policy.cap);
                attempt = attempt.saturating_add(1);
            }
            other => return other,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const FAST: RetryPolicy = RetryPolicy {
        attempts: 3,
        base: Duration::from_millis(1),
        cap: Duration::from_millis(2),
    };

    #[tokio::test]
    async fn stalled_calls_time_out() {
        let r: Result<(), _> = within(Duration::from_millis(20), std::future::pending()).await;
        assert!(matches!(r, Err(ChainError::Timeout(20))));
    }

    #[tokio::test]
    async fn transient_errors_retry_until_the_cap() {
        let calls = AtomicU32::new(0);
        let r: Result<(), _> = retry_read(&FAST, || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(ChainError::Mirror {
                status: 502,
                path: "/x".into(),
            })
        })
        .await;
        assert!(r.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 3);
    }

    #[tokio::test]
    async fn permanent_errors_do_not_retry() {
        let calls = AtomicU32::new(0);
        let r: Result<(), _> = retry_read(&FAST, || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(ChainError::Mirror {
                status: 404,
                path: "/x".into(),
            })
        })
        .await;
        assert!(r.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
