# Architecture decision records

Each record explains one decision: the context, what we chose and what follows from it. Format: Michael Nygard. Copy [template.md](template.md) for a new one and take the next number.

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Record architecture decisions | Accepted |
| [0002](0002-offchain-agent-onchain-vault.md) | Off-chain agent, on-chain vault | Accepted |
| [0003](0003-rust-agent-on-rig-core.md) | Rust agent on rig-core | Accepted |
| [0004](0004-graph-flow-step-graph.md) | graph-flow for the step graph | Accepted |
| [0005](0005-decision-model-for-triage-and-judge.md) | Decision model for triage and judgment | Accepted |
| [0006](0006-cloudflare-ai-gateway-provider.md) | Cloudflare AI Gateway as model provider | Accepted |
| [0007](0007-tools-and-scaled-integer-math.md) | Tools with receipts and scaled integer math | Accepted |
| [0008](0008-lean-proof-gate.md) | Lean proof gate | Accepted |
| [0009](0009-postgres-pgvector-sqlx.md) | Postgres, pgvector and sqlx | Accepted |
| [0010](0010-x402-on-base.md) | x402 payments in USDC on Base | Accepted |
| [0011](0011-editable-prompts-and-skills.md) | Editable prompts, skills and feeds | Accepted |
| [0012](0012-mercvault-uups-foundry.md) | MercVault as a UUPS proxy built with Foundry | Accepted |
| [0013](0013-roles-agent-guardian.md) | Agent and guardian roles | Accepted |
| [0014](0014-hedera-schedules.md) | Hedera schedules for safety and approvals | Accepted |
| [0015](0015-hcs-topics-commit-before-execute.md) | HCS topics and commit before execute | Accepted |
| [0016](0016-saucerswap-v2-bands.md) | SaucerSwap V2 bands | Accepted |
| [0017](0017-rfq-desk-mcp-a2a.md) | RFQ desk over MCP and A2A | Accepted |
| [0018](0018-mhbar-pooling.md) | mHBAR pooling | Accepted |
| [0019](0019-identity-ens-erc8004-hcs14.md) | Identity: ENS, ERC-8004, HCS-14 | Accepted |
| [0020](0020-observe-polling-and-mirror-grpc.md) | Observe by polling and mirror gRPC | Accepted |
| [0021](0021-docker-compose-and-test-networks.md) | Docker Compose and test networks | Accepted |
| [0022](0022-git-branch-model.md) | Git branch model | Accepted |
| [0023](0023-hackathon-security-posture.md) | Hackathon security posture | Accepted |
| [0024](0024-lean-checker-runs-lean-directly.md) | lean-checker runs Lean directly and screens proof bodies | Accepted |
| [0025](0025-numeric-money-columns-as-text.md) | Exact numeric money columns, carried as text | Accepted |
| [0026](0026-locked-tools-feature-and-commitment-type.md) | Locked tools behind a cargo feature and a commitment type | Accepted |
| [0027](0027-scripted-deploy-and-checked-upgrades.md) | Scripted deploy and checked upgrades for MercVault | Accepted |
| [0028](0028-tick-graph-step-contract-and-fake-models.md) | Tick graph step contract and fake models | Accepted |
| [0029](0029-model-clients-and-capped-x402-payer.md) | Model clients and a capped x402 payer | Accepted |
| [0030](0030-rfq-settlement-and-hedging.md) | RFQ settlement and hedging in native HBAR | Accepted |
| [0031](0031-pooling-nav-and-settle.md) | Pooling, NAV and settle in a linked library | Accepted |
| [0032](0032-read-api-gating-and-ucp-checkout.md) | Read API gating and UCP checkout | Accepted |
| [0033](0033-dead-shares-and-entry-shares.md) | Dead shares and entry shares in the mHBAR pool | Accepted |
| [0034](0034-money-in-json-as-integer-or-string.md) | Money in JSON: an integer, or a decimal string above 64 bits | Accepted |
| [0035](0035-hardened-images-on-ghcr.md) | Hardened images published to GHCR | Accepted |
| [0036](0036-internal-networks-and-tls-front.md) | Internal networks for Postgres and lean-checker; TLS front | Accepted |
| [0037](0037-testnet-stand-ins.md) | Testnet stand-ins for Stader and the HBARX pool | Accepted |
| [0038](0038-cloudflare-tunnel-entry.md) | Cloudflare Tunnel as the only entry | Accepted |
| [0039](0039-hts-calls-go-out-with-cast.md) | HTS and HSS calls go out with cast, not forge | Accepted |
| [0040](0040-bands-stay-on-one-side-of-the-pool-price.md) | Bands stay on one side of the pool price | Accepted |
| [0041](0041-mint-fee-in-hbar.md) | The mint fee is paid in HBAR through multicall | Accepted |
| [0042](0042-jev-on-the-cloudflare-rest-api.md) | Jev runs on the Cloudflare REST API with an API token | Accepted |
| [0043](0043-images-build-on-main-only.md) | Docker images build on main only | Accepted |
| [0044](0044-compose-runs-the-ghcr-images.md) | Compose runs the published GHCR images | Accepted |
