//! MCP, A2A, read API and UCP endpoints for Merc.
//!
//! This crate is the front door of the RFQ desk. The MCP server and the A2A endpoint both call
//! the same functions in the private `wire` module, and those call a [`merc_graph::Desk`]. Seller text passes
//! through as data and is never read as an instruction. The read API and UCP arrive with M6.
//! See `docs/INTERFACES.md` and `agent/crates/merc-api/AGENTS.md`.
//!
//! Imports: `merc-graph` (the `Desk` trait), `merc-domain` (RFQ types), `axum`, `rmcp`.
//! Exports: [`router`], [`ApiConfig`], [`ApiError`], [`McpDesk`].
//! Functions: [`router`].

mod a2a;
mod card;
mod mcp;
mod wire;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use merc_graph::Desk;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::tower::{
    StreamableHttpServerConfig, StreamableHttpService,
};

pub use mcp::McpDesk;
pub use wire::ApiError;

/// Settings of the public endpoints.
#[derive(Debug, Clone)]
pub struct ApiConfig {
    /// Public base URL, such as `https://merc.example`. The agent card points to it.
    pub public_url: String,
    /// Hostnames the MCP endpoint accepts in the `Host` header (DNS rebinding guard).
    pub allowed_hosts: Vec<String>,
}

impl Default for ApiConfig {
    fn default() -> Self {
        Self {
            public_url: "http://localhost:8080".to_owned(),
            allowed_hosts: vec!["localhost".to_owned(), "127.0.0.1".to_owned()],
        }
    }
}

/// Builds the router of the RFQ desk: `/mcp`, `/a2a` and `/.well-known/agent-card.json`.
///
/// The MCP endpoint is stateless, so a client needs no session id.
pub fn router<D: Desk + 'static>(desk: Arc<D>, config: &ApiConfig) -> Router {
    let mcp_desk = desk.clone();
    let mcp = StreamableHttpService::new(
        move || Ok(McpDesk::new(mcp_desk.clone())),
        Arc::new(NeverSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_allowed_hosts(config.allowed_hosts.clone())
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let card = Arc::new(card::agent_card(&config.public_url));
    Router::new()
        .nest_service("/mcp", mcp)
        .route("/a2a", post(a2a::message::<D>).with_state(desk))
        .route(
            "/.well-known/agent-card.json",
            get(move || {
                let card = card.clone();
                async move { axum::Json(card.as_ref().clone()) }
            }),
        )
}
