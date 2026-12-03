# 0017. RFQ desk over MCP and A2A

- Date: 2026-12-04
- Status: Accepted

## Context

- Large sellers get a better price off the pool.

## Decision

- Merc runs an RFQ desk over MCP (rmcp) and A2A. The LLM negotiates; tools set the numbers; quotes are EIP-712 signed with price, bound, nonce, expiry and proof hash.
- The seller calls `fillQuote`. Max 4 rounds, 60 s expiry.

## Consequences

- Other agents can trade with Merc directly.
- Negotiation text is untrusted input.
