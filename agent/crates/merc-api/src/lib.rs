//! MCP, A2A, read API and UCP endpoints for Merc.
//!
//! This crate is the front door of Merc. The MCP server and the A2A endpoint both call the same
//! functions in the private `wire` module, and those call a [`merc_graph::Desk`]. Seller text
//! passes through as data and is never read as an instruction. [`app`] adds the x402-gated read
//! API, the UCP deposit checkout and the identity files.
//! See `docs/INTERFACES.md` and `agent/crates/merc-api/AGENTS.md`.
//!
//! Imports: `merc-graph` (the `Desk` trait), `merc-chain` (deposit schedules), `merc-store` (reads),
//! `merc-domain` (RFQ types), `axum`, `rmcp`, `x402-axum`, `utoipa`.
//! Exports: [`router`], [`app`], [`Services`], [`ApiConfig`], [`ApiError`], [`McpDesk`], the
//! read types ([`Reads`], [`ReadQuery`], [`PayConfig`], [`PayNetwork`], [`BuildError`],
//! [`StoreReads`]) and the UCP types ([`Deposits`], [`UcpDeposits`], [`NoDeposits`], [`Offer`],
//! [`Checkout`], [`CheckoutArgs`]).
//! Functions: [`router`], [`app`].

mod a2a;
mod card;
mod mcp;
mod read;
mod store_reads;
mod ucp;
mod wire;

use std::sync::Arc;

use axum::Router;
use axum::routing::{get, post};
use merc_graph::Desk;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::tower::{
    StreamableHttpServerConfig, StreamableHttpService,
};
use serde_json::Value;

pub use mcp::McpDesk;
pub use read::{BuildError, PayConfig, PayNetwork, ReadQuery, Reads};
pub use store_reads::StoreReads;
pub use ucp::{Checkout, CheckoutArgs, Deposits, NoDeposits, Offer, UcpDeposits};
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
/// The MCP endpoint is stateless, so a client needs no session id. Deposit tools answer
/// `unavailable`. Use [`app`] for the full server.
pub fn router<D: Desk + 'static>(desk: Arc<D>, config: &ApiConfig) -> Router {
    desk_router(desk, Arc::new(NoDeposits), config)
}

/// The RFQ desk router with the deposit tools wired to `deposits`.
fn desk_router<D: Desk + 'static, U: Deposits + 'static>(
    desk: Arc<D>,
    deposits: Arc<U>,
    config: &ApiConfig,
) -> Router {
    let mcp_desk = desk.clone();
    let mcp = StreamableHttpService::new(
        move || Ok(McpDesk::new(mcp_desk.clone(), deposits.clone())),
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

/// What the full server needs.
pub struct Services<D, R, U> {
    /// The RFQ desk.
    pub desk: Arc<D>,
    /// The data behind the paid read routes.
    pub reads: Arc<R>,
    /// The deposit offer and checkout.
    pub deposits: Arc<U>,
    /// The ERC-8004 registration file, served at `/.well-known/agent-registration.json`.
    pub registration: Value,
}

/// Builds the full server: the RFQ desk, the x402-gated read API with its `OpenAPI` document, the
/// UCP deposit checkout and the ERC-8004 registration file.
///
/// # Errors
/// Returns [`BuildError`] for a bad facilitator URL, pay-to address, price or public URL.
pub fn app<D, R, U>(
    services: Services<D, R, U>,
    config: &ApiConfig,
    pay: &PayConfig,
) -> Result<Router, BuildError>
where
    D: Desk + 'static,
    R: Reads + 'static,
    U: Deposits + 'static,
{
    let Services {
        desk,
        reads,
        deposits,
        registration,
    } = services;
    let registration = Arc::new(registration);
    Ok(desk_router(desk.clone(), deposits.clone(), config)
        .merge(read::routes(desk, reads, deposits.clone(), config, pay)?)
        .merge(ucp::routes(deposits, &config.public_url))
        .route(
            "/.well-known/agent-registration.json",
            get(move || {
                let registration = registration.clone();
                async move { axum::Json(registration.as_ref().clone()) }
            }),
        ))
}
