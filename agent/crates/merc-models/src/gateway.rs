//! The HTTP side of the model clients: one JSON POST through the paying client.
//!
//! The clients for the LLM, the decision model and embeddings all reach the Cloudflare AI
//! Gateway (or any OpenAI-compatible provider) through a [`Gateway`]. Each call runs inside
//! [`crate::paid`], so an x402 payment it triggers is booked with the right kind and model.
//!
//! Imports: `reqwest-middleware` (the paying client), [`crate::CallContext`].
//! Exports: [`Gateway`].
//! Functions: [`Gateway::new`], [`Gateway::with_header`], [`Gateway::post`].

use reqwest_middleware::ClientWithMiddleware;
use serde_json::Value;

use crate::x402::scope_tick;
use crate::{CallContext, ModelError, paid};

/// Longest provider error text kept in a [`ModelError`].
const ERROR_TEXT_MAX: usize = 300;
/// Extra tries for a 429 or 5xx answer.
const RETRIES: u32 = 2;
/// The pause before the first retry; the second waits twice as long.
const RETRY_PAUSE: std::time::Duration = std::time::Duration::from_millis(500);

/// A provider base URL, an optional API key, extra headers and the HTTP client that pays.
#[derive(Clone)]
pub struct Gateway {
    http: ClientWithMiddleware,
    base_url: String,
    api_key: Option<String>,
    headers: Vec<(String, String)>,
}

impl std::fmt::Debug for Gateway {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gateway")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl Gateway {
    /// A gateway at `base_url`. `api_key` is empty when x402 pays (`LLM_API_KEY`).
    #[must_use]
    pub fn new(http: ClientWithMiddleware, base_url: &str, api_key: Option<String>) -> Self {
        Self {
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
            api_key: api_key.filter(|k| !k.is_empty()),
            headers: Vec::new(),
        }
    }

    /// The same gateway with one more header on every request, such as
    /// `cf-aig-gateway-id` for the Cloudflare REST API.
    #[must_use]
    pub fn with_header(mut self, name: &str, value: &str) -> Self {
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// POSTs `body` as JSON to `path` and returns the JSON answer. A payment the call causes is
    /// booked for `ctx`. A `ctx` without a tick id takes the tick of the enclosing [`paid`] scope.
    ///
    /// # Errors
    /// [`ModelError::Provider`] for a transport error, a refused payment or a non-success status
    /// (the text is cut short). [`ModelError::Decode`] when the answer is not JSON.
    pub async fn post(
        &self,
        path: &str,
        body: &Value,
        ctx: CallContext,
    ) -> Result<Value, ModelError> {
        let ctx = CallContext {
            tick_id: ctx.tick_id.or_else(scope_tick),
            ..ctx
        };
        let url = format!("{}/{}", self.base_url, path.trim_start_matches('/'));
        let bytes = serde_json::to_vec(body).map_err(|e| ModelError::Decode(e.to_string()))?;
        let mut attempt: u32 = 0;
        loop {
            let mut request = self
                .http
                .post(url.as_str())
                .header("content-type", "application/json")
                .body(bytes.clone());
            if let Some(key) = &self.api_key {
                request = request.header("authorization", format!("Bearer {key}"));
            }
            for (name, value) in &self.headers {
                request = request.header(name.as_str(), value.as_str());
            }
            let response = paid(ctx.clone(), request.send()).await?;
            let status = response.status();
            let text = response.text().await?;
            if status.is_success() {
                return serde_json::from_str(&text).map_err(|e| ModelError::Decode(e.to_string()));
            }
            // A busy or failing provider often answers the same request on the next try. A failed
            // answer is not billed. Any other status is final.
            let retryable = status.as_u16() == 429 || status.is_server_error();
            if retryable && attempt < RETRIES {
                attempt = attempt.saturating_add(1);
                tokio::time::sleep(RETRY_PAUSE.saturating_mul(attempt)).await;
                continue;
            }
            let short: String = text.chars().take(ERROR_TEXT_MAX).collect();
            return Err(ModelError::Provider(format!("{status}: {short}")));
        }
    }
}
