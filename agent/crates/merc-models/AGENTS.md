# merc-models

Model providers. M3 has only the `Embedder` trait. The LLM, decision model, x402 payments and the prompt loader arrive in M4.

## Public interface
- `Embedder::embed(text)` returns `EMBEDDING_DIM` (1024) `f32` values.
- `ModelError`.

## Rules
- No tool that moves money. No SQL.
- Embeddings are model output, not money, so `f32` is allowed here.

## Test
```bash
cd agent && cargo test -p merc-models
```

## Links
[docs/MODELS.md](../../../docs/MODELS.md).
