# merc-models

Model providers behind traits. M3 has the traits and scripted fakes. The real LLM, decision model, x402 payments and the prompt loader arrive in M4.

## Public interface
- `Embedder::embed(text)` returns `EMBEDDING_DIM` (1024) `f32` values.
- `DecisionModel`: `triage(snapshot)` and `judge(snapshot, evidence)`. Answers are `TriageAnswer` and `JudgeAnswer` with ppm probabilities.
- `Llm`: `investigate(step, context, tools)` returns an evidence summary. `plan(context, tools)` returns a `Plan`. `ToolCaller` is the handle a step gives the model. Every call returns a `ToolReply` with a receipt id.
- `fake` (feature `fake`): `FakeDecisionModel`, `FakeLlm` with `PlanScript`, `FakeEmbedder`. They count calls, so tests can prove that a quiet tick calls no model.
- `ModelError`.

## Rules
- No tool that moves money. No SQL.
- A model gets tools only through a `ToolCaller`. It never sees a locked tool.
- Embeddings are model output, not money, so `f32` is allowed here.

## Test
```bash
cd agent && cargo test -p merc-models --features fake
```

## Links
[docs/MODELS.md](../../../docs/MODELS.md).
