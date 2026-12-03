# 0003. Rust agent on rig-core

- Date: 2026-12-04
- Status: Accepted

## Context

- The abstract proposed Python and LangGraph.
- Merc does exact integer money math, signs transactions and runs a tight loop. It should ship as one binary.
- rig-core gives OpenAI-compatible providers, typed tools (`#[rig_tool]`, `DynamicTool`), extractors and MCP via rig-rmcp.

## Decision

- We write the agent in Rust (edition 2024, toolchain 1.99.0) as a Cargo workspace with layered crates and one binary, `merc`.
- We use rig-core 0.47 for model calls and tools, alloy for EVM, hiero-sdk for Hedera native services.

## Consequences

- Type-checked units and checked arithmetic in the same language as the hot loop.
- Fewer ready-made agent examples than Python. hiero-sdk needs `protoc` at build time.
