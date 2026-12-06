# merc-models

Model providers behind traits, the real clients, the capped x402 payer, the budget modes and the prompt loader. Scripted fakes serve the tests.

## Public interface
- `Embedder::embed(text)` returns `EMBEDDING_DIM` (1024) `f32` values.
- `DecisionModel`: `triage(snapshot)` and `judge(snapshot, evidence)`. Answers are `TriageAnswer` and `JudgeAnswer` with ppm probabilities.
- `Llm`: `investigate(step, context, tools)` returns an evidence summary. `plan(context, tools)` returns a `Plan`. `ToolCaller` is the handle a step gives the model. Every call returns a `ToolReply` with a receipt id.
- `fake` (feature `fake`): `FakeDecisionModel`, `FakeLlm` with `PlanScript`, `FakeEmbedder`. They count calls, so tests can prove that a quiet tick calls no model.
- `ModelError`.
- `CloudflareLlm` (Investigate, Second look, Plan), `JevClient` (Triage, Judge), `CloudflareEmbedder`. They all send requests through `Gateway`, which adds the API key and fixed headers (`with_header`) and pays with x402 when asked. `JevClient` speaks the Cloudflare `/ai/run` format ([ADR 0042](../../../docs/adr/0042-jev-on-the-cloudflare-rest-api.md)).
- `X402Payer`, `PayerConfig`, `PaymentLog`, `ledger_batches`: the capped payer and the payment record.
- `BudgetTracker`, `BudgetMode`: Healthy, Frugal, Survival, Wind-down. `models_allowed()` is false in the last two. `try_reserve(micros)` checks and books a payment under one lock. Use it, not `state()` then `record_spend()`.
- `PromptStore`, `PromptSet`: the prompt loader. `reload_on_sighup` keeps the old set when a new one is bad.

## Rules
- No tool that moves money. No SQL.
- A model gets tools only through a `ToolCaller`. It never sees a locked tool.
- Embeddings are model output, not money, so `f32` is allowed here.
- Money is integer micro-USD. Probabilities are ppm integers read from the digits of the JSON, never a float.
- The payer pays only the set asset on the set network, up to the per-call cap and the budget.
- Fence data in prompts. Never put model or tool output back into a template. Tool output stays in tool messages.

## Test
```bash
cd agent && cargo test -p merc-models --features fake
```

## Links
[docs/MODELS.md](../../../docs/MODELS.md), [ADR 0029](../../../docs/adr/0029-model-clients-and-capped-x402-payer.md).
