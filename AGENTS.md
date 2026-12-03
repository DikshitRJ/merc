# AGENTS.md

Rules for coding agents in this repo. Full guide: [docs/AGENTS.md](docs/AGENTS.md).

- Read [docs/CODEBASE.md](docs/CODEBASE.md) and [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) before you change code.
- Write the failing test first. One concern per change. Update docs and ADRs in the same PR.
- Never commit `deploy/.env` or keys. Never send a mainnet transaction or upgrade the vault without the human's go-ahead.
- Never expose a locked tool to a model. Never use floats for money. Never add `sorry` to Lean.
- Branches: `<type>/<issue>-<slug>` from `development`. Conventional Commits. PRs into `development`.

| Module | Guide |
|---|---|
| `agent/` | [agent/AGENTS.md](agent/AGENTS.md) |
| `contracts/` | [contracts/AGENTS.md](contracts/AGENTS.md) |
| `proofs/` | [proofs/AGENTS.md](proofs/AGENTS.md) |
| `prompts/` | [prompts/README.md](prompts/README.md) |
| `scripts/` | [scripts/README.md](scripts/README.md) |
