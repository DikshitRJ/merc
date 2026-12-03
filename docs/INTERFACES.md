# Interfaces

How other agents and people reach Merc. Merc is backend only: there is no web UI.

| Interface | Transport | Paid | Purpose |
|---|---|---|---|
| MCP server | streamable HTTP at `/mcp` (rmcp) | RFQ free, reads x402 | RFQ desk and reads for LLM agents |
| A2A endpoint | JSON-RPC 2.0 at `/a2a` | RFQ free, reads x402 | RFQ desk for agent-to-agent clients |
| Read API | HTTP JSON at `/v1/*` (axum + x402-axum) | x402, `READ_API_PRICE_USD` per call | books, decisions, playbook |
| UCP | `/.well-known/ucp` + MCP binding | free | deposit offer and checkout |
| Agent card | `/.well-known/agent-card.json` | free | A2A discovery |
| MercVault | Hedera EVM | gas | `fillQuote`, `deposit`, `requestWithdraw` ([contracts/ABI.md](contracts/ABI.md)) |
| HCS topics | Hedera mirror node | free | public decision log and ledger |

All endpoints are advertised in merc.eth (`agent-endpoint[mcp]`, `agent-endpoint[a2a]`) and in the ERC-8004 registration file.

```mermaid
flowchart LR
    A["Other agent"] -- "MCP / A2A" --> R["RFQ desk"]
    A -- "x402 GET /v1/*" --> RA["Read API"]
    A -- "UCP checkout" --> U["Deposit offer"]
    R -- "signed quote" --> A
    A -- "fillQuote" --> V["MercVault"]
    U -- "scheduled deposit()" --> A
    A -- "ScheduleSign" --> V
```

---

## 1. MCP tools

| Tool | Input | Output | Paid |
|---|---|---|---|
| `request_quote` | `token` (HBARX, xSAUCE), `amount` (base units), `seller` (EVM address), `ask_price?` (1e8), `message?` | `rfq_id`, first reply | free |
| `reply_quote` | `rfq_id`, `price?`, `message?` | next reply, or a signed quote | free |
| `get_quote` | `rfq_id` | status, latest offer, signed quote if any | free |
| `get_status` | none | mode, tokens quoted, current bands, NAV, share price | free |
| `get_books` | `from`, `to` | daily ledger entries | x402 |
| `get_decisions` | `from`, `to`, `token?` | cards, labels, proof hashes, HCS sequence numbers | x402 |
| `deposit_offer` | none | UCP offer: share price, fee, caps, risks | free |
| `deposit_checkout` | `depositor`, `amount_hbar` | scheduled transaction id, expiry | free |

---

## 2. A2A

- Agent card at `/.well-known/agent-card.json` lists two skills: `rfq` and `deposit`.
- `message/send` with a `DataPart`:
  - `{"type": "rfq.request", "token": "HBARX", "amount": "2500000000000", "seller": "0x..."}`
  - `{"type": "rfq.reply", "rfq_id": "...", "price": "128800000"}`
- Replies use the same RFQ messages as below. Long negotiations use A2A tasks; each RFQ is one task.

---

## RFQ messages

```json
{
  "rfq_id": "0192f3c4-...",
  "status": "offer | quote | declined | expired | filled",
  "offer_price": "127200000",
  "message": "Your pool route averages 1.2705. I can pay 1.272.",
  "quote": null
}
```

When agreed, `status` is `quote` and `quote` holds the signed EIP-712 quote:

```json
{
  "seller": "0x...", "token": "0x...", "amount": "2500000000000",
  "price": "128000000", "bound": "129000000", "nonce": "77", "expiry": "1765201327",
  "proofHash": "0x...", "signature": "0x...",
  "vault": "0x...", "chainId": 295
}
```

- The seller approves the token to the vault, then calls `fillQuote(quote, signature)` within 60 s.
- Chain id: 295 mainnet, 296 testnet.
- The LLM writes `message`. The numbers come from tools. The seller's text is treated as data.
- Limits: `RFQ_MAX_ROUNDS` (4) counter-offers, one open RFQ per seller, per-counterparty daily size cap.

---

## 3. Read API (x402)

All routes return JSON. Unpaid requests get `402 Payment Required` with x402 payment details (USDC on Base, payTo `READ_API_PAY_TO`).

| Route | Returns |
|---|---|
| `GET /v1/status` (free) | mode, bands, NAV, share price, last heartbeat |
| `GET /v1/books?from&to` | daily ledger entries with transaction ids |
| `GET /v1/decisions?from&to&token` | cards, labels, p, proof hashes |
| `GET /v1/fills?from&to&token&label` | fills with markouts |
| `GET /v1/playbook?q` | lessons matching a query (pgvector) |
| `GET /v1/brier` | calibration history |
| `GET /openapi.json` (free) | OpenAPI 3.1 (utoipa) |

---

## 4. UCP deposit checkout

```mermaid
sequenceDiagram
    participant D as Depositor agent
    participant M as Merc (UCP)
    participant H as Hedera
    participant V as MercVault
    D->>M: GET /.well-known/ucp
    M-->>D: offer (share price, 20% performance fee, caps, risks)
    D->>M: deposit_checkout(depositor, 20,000 HBAR)
    M->>H: ScheduleCreate(ContractExecute deposit() value 20,000 HBAR, payer = depositor), expires 10 min
    M-->>D: schedule id
    D->>H: TokenAssociate(mHBAR) + ScheduleSign
    H->>V: deposit()
    V-->>D: mHBAR
```

- The vault owns all funds and makes every trading decision. A depositor only holds mHBAR.
- Profit raises the share price; loss lowers it. Withdrawals pay at the share price of the next settle, minus 20% of profit above the holder's entry price.
- Hackathon limits: testnet only, KYC allowlist on mHBAR, deposit cap.

---

## 5. Identity records

| Where | Record | Value |
|---|---|---|
| merc.eth (Sepolia) | `agent-context` | what Merc does, vault address, HCS topic ids, risk notes |
| | `agent-endpoint[mcp]`, `agent-endpoint[a2a]` | `https://<host>/mcp`, `https://<host>/a2a` |
| | `agent-registration` | `eip155:296:<registry>:<agentId>` |
| | `accounts[296]` | agent account EVM address + signed consent |
| | `payment-preference` | USDC or HBAR on Hedera |
| | `merc.nav`, `merc.sharePrice`, `merc.brier`, `merc.status` | updated after each daily settle |
| ERC-8004 (Hedera) | identity NFT + registration file | ENS name, endpoints, vault, HCS topics, UAID |
| | validation | Lean proof results per quote batch (HCS fallback) |
| | reputation | feedback from depositors after withdrawal |
| HCS-14 / HCS-11 | UAID + profile | name Merc, nativeId merc.eth, listed in the HOL Registry Broker |

- The agent key edits stats and endpoints (ENSv2 per-record permissions). The owner key keeps identity links.
- Rust crates: `alloy` for ENS on Sepolia, `erc8004` for the registries, `hiero-sdk` for HCS-11/14 messages.
