//! The A2A agent card (docs/INTERFACES.md §2).
//!
//! Imports: `serde_json`.
//! Exports: the crate function `agent_card`.
//! Functions: `agent_card`.

use serde_json::{Value, json};

/// The card served at `/.well-known/agent-card.json`.
///
/// It lists the `rfq` skill and the `deposit` skill. Deposits run through the UCP endpoint and
/// the MCP tools, not through A2A messages.
pub(crate) fn agent_card(public_url: &str) -> Value {
    let base = public_url.trim_end_matches('/');
    json!({
        "name": "Merc",
        "description": "Merc buys staked HBAR tokens from sellers at a proven safe price.",
        "url": format!("{base}/a2a"),
        "version": env!("CARGO_PKG_VERSION"),
        "protocolVersion": "0.3.0",
        "capabilities": {"streaming": false, "pushNotifications": false},
        "defaultInputModes": ["application/json"],
        "defaultOutputModes": ["application/json"],
        "additionalInterfaces": [
            {"url": format!("{base}/mcp"), "transport": "MCP"}
        ],
        "skills": [{
            "id": "rfq",
            "name": "Request for quote",
            "description": "Ask for a quote on HBARX or xSAUCE. Send a data part {\"type\": \"rfq.request\", \"token\", \"amount\", \"seller\"}, then {\"type\": \"rfq.reply\", \"rfq_id\", \"price\"}.",
            "tags": ["rfq", "hedera", "staking"]
        }, {
            "id": "deposit",
            "name": "Pool HBAR into the vault",
            "description": "Read the offer at /.well-known/ucp, then call the MCP tool deposit_checkout or POST /ucp/checkout. Merc returns a scheduled deposit that you sign.",
            "tags": ["deposit", "ucp", "hedera", "vault"]
        }]
    })
}
