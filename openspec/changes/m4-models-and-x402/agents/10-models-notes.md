# Notes from agent "models" (issue #10)

Changes I need in files that agent "rust" (issue #7, PR #26) owns. I make them after #7 merges.

1. `merc-models/src/llm.rs`, trait `ToolCaller`: it has `call(name, input)` only. A real LLM must send tool names, descriptions and JSON schemas to the provider. I add `fn specs(&self) -> Vec<ToolSpec>` with a default of an empty list.
2. `merc-graph/src/env.rs`, `ScopedTools`: implement `specs` from the scope and `merc-tools::catalog`.
3. `merc-graph`: a `BudgetTracker` handle in `Env`. Every model step reads `budget.state().mode` first. In Survival and Wind-down no model runs and the heartbeat still runs. In Frugal, Investigate and Plan use the cheap slot.
4. `merc` binary: read `X402_*`, `BUDGET_*`, `MODE_*`, `LLM_*`, `DECISION_*` and build the real clients. Drain `PaymentLog` into `payments` and post `ledger_batches` to the ledger topic.

Open facts
- The Jev wire format is not documented in docs/. I assume `POST {DECISION_BASE_URL}/decide` (see docs/MODELS.md section 2). PLAN.md lists "Cloudflare AI Gateway x402 support for Jev" as an open item.
