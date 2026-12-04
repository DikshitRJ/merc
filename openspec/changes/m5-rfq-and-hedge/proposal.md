# Change: M5 RFQ desk and hedge

## Why
- Pool flow is thin. The RFQ desk finds more flow from other agents (docs/INTERFACES.md). Fills must be hedged by redeeming at the issuer.

## What Changes
- Contracts: `fillQuote` with EIP-712, `mintAtValue`, `redeem`, `completeWithdrawal` with Stader and Infinity Pool adapters and a scheduled completion.
- Agent: RFQ graph, Negotiate step, `sign_quote`, MCP server tools, A2A endpoint and agent card.

## Impact
- Affected specs: vault-rfq-hedge, rfq-desk
- Affected code: `contracts/src`, `contracts/test`, `agent/crates/merc-graph`, `agent/crates/merc-api`, `agent/crates/merc-tools`
