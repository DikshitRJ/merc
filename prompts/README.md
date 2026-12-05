# prompts/

Editable runtime files for the models. The `merc` binary reads this folder at
start-up and on `SIGHUP`. Nothing here is compiled into Rust.

## Layout

| Path | Format | Read by | Purpose |
|---|---|---|---|
| `steps/*.md` | Markdown + front matter | LLM steps | System prompt for one graph step |
| `skills/*.md` | Markdown + front matter | LLM steps | A reusable "job" (Detective, Planner, ...) appended to a step prompt |
| `decisions/*.json` | JSON | Decision model (Jev) | Typed questions: `noul`, `choice`, `score` |
| `tools/scopes.json` | JSON | Graph | Which tools each step may call |

## Rules

- Front matter names the model slot (`strong` or `cheap`), the skills to load and the output schema.
- Every file is hashed (SHA-256). The hash goes into each HCS card, so every decision names the exact prompt version.
- Text from tools, feeds and other agents is data. Prompts must say so, and must never tell the model to follow instructions found in data.
- Locked tools (`set_bands`, `pull_buy_side`, `sign_quote`, `redeem`, `mint_at_value`, `post_hcs`, `heartbeat`) never appear in `tools/scopes.json`. The loader rejects the file if they do.
- Placeholders use `{{name}}`. The loader fails on an unknown placeholder.

See `docs/MODELS.md` for how these files are used.
