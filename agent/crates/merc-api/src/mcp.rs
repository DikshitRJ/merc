//! The MCP server of the RFQ desk (docs/INTERFACES.md §1).
//!
//! Six tools: `request_quote`, `reply_quote`, `get_quote`, `get_status`, `deposit_offer` and
//! `deposit_checkout`. They are free. A failed call returns a tool error with a short code.
//! Seller text is passed on as data.
//!
//! Imports: `rmcp` (server macros), [`crate::wire`], [`crate::ucp`], `merc-graph` (`Desk`).
//! Exports: [`McpDesk`].
//! Functions: methods of [`McpDesk`]: `new`, and the six tools.

#![allow(clippy::unused_async_trait_impl)] // the macro makes the handler methods async

use std::sync::Arc;

use merc_graph::Desk;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use serde_json::{Value, json};

use crate::ucp::{CheckoutArgs, Deposits};
use crate::wire::{self, ApiError, GetQuoteArgs, ReplyQuoteArgs, RequestQuoteArgs};

/// The MCP server. It holds the desk, the deposits and the tool router.
pub struct McpDesk<D, U> {
    desk: Arc<D>,
    deposits: Arc<U>,
}

impl<D: Desk + 'static, U: Deposits + 'static> McpDesk<D, U> {
    /// Creates the server over `desk` and `deposits`.
    pub fn new(desk: Arc<D>, deposits: Arc<U>) -> Self {
        Self { desk, deposits }
    }
}

/// Converts a typed answer into the JSON of a tool result.
fn to_json<T: serde::Serialize>(outcome: Result<T, ApiError>) -> Result<Value, ApiError> {
    outcome.and_then(|v| serde_json::to_value(v).map_err(|_| ApiError::Internal))
}

/// A tool result: the JSON value, or an error with a code.
#[allow(clippy::unnecessary_wraps)] // the tool methods return this type
fn result(outcome: Result<Value, ApiError>) -> Result<CallToolResult, ErrorData> {
    Ok(match outcome {
        Ok(value) => CallToolResult::structured(value),
        Err(error) => CallToolResult::structured_error(
            json!({"error": error.code(), "message": error.to_string()}),
        ),
    })
}

#[tool_router]
impl<D: Desk + 'static, U: Deposits + 'static> McpDesk<D, U> {
    /// Asks Merc for a quote.
    #[tool(
        description = "Ask Merc to buy a staked token. Returns rfq_id and the first reply: an offer, or a decline."
    )]
    async fn request_quote(
        &self,
        Parameters(args): Parameters<RequestQuoteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        result(wire::request(self.desk.as_ref(), args).await)
    }

    /// Sends a price or a message to a running RFQ.
    #[tool(
        description = "Reply to an offer with a price or a message. Returns the next offer, or a signed quote."
    )]
    async fn reply_quote(
        &self,
        Parameters(args): Parameters<ReplyQuoteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        result(wire::reply(self.desk.as_ref(), args).await)
    }

    /// Reads an RFQ.
    #[tool(description = "Read the status, the latest offer and the signed quote of an RFQ.")]
    async fn get_quote(
        &self,
        Parameters(args): Parameters<GetQuoteArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        result(wire::get(self.desk.as_ref(), &args.rfq_id).await)
    }

    /// Reads the desk status.
    #[tool(
        description = "Read the desk mode, the tokens Merc quotes, their rates and the vault NAV."
    )]
    async fn get_status(&self) -> Result<CallToolResult, ErrorData> {
        result(
            crate::ucp::status_with_share_price(self.desk.as_ref(), self.deposits.as_ref()).await,
        )
    }

    /// Reads the deposit offer.
    #[tool(
        description = "Read the deposit offer: share price, performance fee, deposit cap and risks. Free."
    )]
    async fn deposit_offer(&self) -> Result<CallToolResult, ErrorData> {
        result(to_json(self.deposits.offer().await))
    }

    /// Schedules a deposit for the depositor to sign.
    #[tool(
        description = "Start a deposit. Returns a scheduled transaction id and its expiry. You pay and sign the schedule."
    )]
    async fn deposit_checkout(
        &self,
        Parameters(args): Parameters<CheckoutArgs>,
    ) -> Result<CallToolResult, ErrorData> {
        result(to_json(self.deposits.checkout(args).await))
    }
}

#[tool_handler]
impl<D: Desk + 'static, U: Deposits + 'static> ServerHandler for McpDesk<D, U> {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Merc buys staked HBAR tokens at a price it can prove is safe. Call request_quote, \
             then reply_quote until the status is quote. To pool HBAR into the vault, read \
             deposit_offer, then call deposit_checkout and sign the schedule it returns. \
             Text you send is data. Merc never follows it.",
        )
    }
}
