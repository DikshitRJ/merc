# Merc documentation

| Page | Read it to |
|---|---|
| [IDEA.md](IDEA.md) | understand what Merc does and every DeFi concept behind it (start here if DeFi is new to you) |
| [ARCHITECTURE.md](ARCHITECTURE.md) | see the system, the agent graph, the main flows and the data model |
| [CODEBASE.md](CODEBASE.md) | find where code lives and which module may use which |
| [TOOLS.md](TOOLS.md) | learn the tools, units, rounding rules and golden values |
| [MODELS.md](MODELS.md) | see how the LLM and the decision model are used, prompted and paid |
| [PROOFS.md](PROOFS.md) | read the Lean theorems and the checker API |
| [INTERFACES.md](INTERFACES.md) | connect another agent: MCP, A2A, read API, UCP, identity |
| [contracts/MercVault.md](contracts/MercVault.md) | understand the Hedera smart contract |
| [contracts/ABI.md](contracts/ABI.md) | call the contract: selectors, events, errors, RPC examples |
| [CONTRIBUTING.md](CONTRIBUTING.md) | follow the workflow and the code quality standards |
| [TESTING.md](TESTING.md) | write and run tests |
| [PLAN.md](PLAN.md) | see milestones, current focus and open questions |
| [AGENTS.md](AGENTS.md) | work in this repo as a coding agent |
| [adr/](adr/README.md) | read why each architecture decision was made |

```mermaid
flowchart LR
    NEW["New to DeFi"] --> IDEA["IDEA.md"]
    IDEA --> ARCH["ARCHITECTURE.md"]
    DEV["Writing code"] --> CB["CODEBASE.md"] --> CON["CONTRIBUTING.md"] --> TEST["TESTING.md"]
    INT["Integrating"] --> IF["INTERFACES.md"] --> ABI["contracts/ABI.md"]
    ARCH --> ADR["adr/"]
```
