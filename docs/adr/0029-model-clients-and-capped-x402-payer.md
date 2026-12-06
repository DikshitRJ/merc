# 0029. Model clients and a capped x402 payer

- Date: 2026-12-04
- Status: Accepted

## Context

- M4 adds the real LLM, decision-model and embedding clients ([0006](0006-cloudflare-ai-gateway-provider.md)).
- Every call is paid with x402 from a hot Base key. A wrong price, asset or loop must not drain it.
- [0003](0003-rust-agent-on-rig-core.md) chose rig-core. rig-core's HTTP layer takes its own client trait, not `reqwest-middleware`, which x402-reqwest needs.

## Decision

- `merc-models` has one `Gateway` (JSON POST through the paying client) and three clients on it: `CloudflareLlm`, `JevClient` and `CloudflareEmbedder`. They implement the provider traits.
- The LLM client runs its own tool loop on the OpenAI chat format. rig-core stays a dependency for its types. We can move to rig agents when it accepts a middleware client.
- `X402Payer` replaces the default payment selector with one that checks asset, network, per-call cap and budget before it signs. A refusal fails the call.
- A task-local `CallContext` tells the selector which call a payment belongs to. Each payment is stored in a `PaymentLog` and counted in the `BudgetTracker` at once.
- Budget amounts are integer micro-USD. Jev probabilities are read from JSON digits into ppm, with no floats.
- Prompt text from outside is fenced in the system prompt and kept in tool messages. Locked tools are never offered to a model.

## Consequences

- A hostile gateway can ask for at most `X402_MAX_USD_PER_CALL` in USDC on one network per call.
- A payment is counted when it is signed. A failed retry still counts, so the budget errs on the safe side.
- We own the tool loop and must keep it small and tested.
- The Jev wire format was an assumption. [ADR 0042](0042-jev-on-the-cloudflare-rest-api.md) replaces it with the documented Cloudflare REST API.
