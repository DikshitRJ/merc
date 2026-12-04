# Tasks
<!-- gh-tracking:#14 -->

## 5. RFQ and hedge

- [ ] 5.1 [feat] fillQuote, mint and redeem with scheduled withdrawal completion (importance: 5) (depends: 3.3) <!-- gh:#12 -->
  - EIP-712 domain and `quoteDigest`; nonce, expiry, bound and margin checks; inventory and daily loss limits
  - `StaderAdapter` stake, unStake, withdraw; `InfinityPoolAdapter` enter, leave; scheduled `completeWithdrawal`
  - `MercVault.Rfq.t.sol`, `MercVault.Hedging.t.sol`, fork tests for real Stader and Infinity Pool
- [ ] 5.2 [feat] RFQ graph, negotiation and the MCP and A2A desk (importance: 5) (depends: 4.1) <!-- gh:#13 -->
  - RFQ graph steps, advisory lock with ticks, `rfq_bound` and Lean at the quoted price
  - `sign_quote` EIP-712 matching the contract digest (shared test vector)
  - rmcp server tools from INTERFACES.md §1; A2A `message/send`; agent card
  - tests `rfq_session_respects_lock`, `rfq_quote_matches_card`
