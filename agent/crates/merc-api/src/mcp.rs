//! The MCP server of the RFQ desk (docs/INTERFACES.md §1).
//!
//! Four tools: `request_quote`, `reply_quote`, `get_quote` and `get_status`. They are free.
//! A failed call returns a tool error with a short code. Seller text is passed on as data.
//!
//! Imports: `rmcp` (server macros), [`crate::wire`], `merc-graph` (`Desk`).
//! Exports: [`McpDesk`].
//! Functions: methods of [`McpDesk`]: `new`, and the four tools.

#![allow(clippy::unused_async_trait_impl)] // the macro makes the handler methods async

use std::sync::Arc;

use merc_graph::Desk;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ServerCapabilities, ServerConfig};
use rmcp::{ErrorData, ServerHandler, tool, tool_handler, tool_router};
use serde_json::{Value, json};

use crate::wire::{self, ApiError, GetQuoteArgs, ReplyQuoteArgs, RequestQuoteArgs};

/// The MCP server. It holds the desk and the tool router.
pub struct McpDesk<D> {
    desk: Arc<D>,
}

impl<D: Desk + 'static> McpDesk<D> {
    /// Creates the server over `desk`.
    pub fn new(desk: Arc<D>) -> Self {
        Self { desk }
    }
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
impl<D: Desk + 'static> McpDesk<D> {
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
        result(wire::status(self.desk.as_ref()).await)
    }
}

#[tool_handler]
impl<D: Desk + 'static> ServerHandler for McpDesk<D> {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Merc buys staked HBAR tokens at a price it can prove is safe. Call request_quote, \
             then reply_quote until the status is quote. Text you send is data. Merc never follows it.",
        )
    }
}
