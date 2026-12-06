# Tasks
<!-- gh-tracking:#19 -->

## 6. Pooling and identity

- [x] 6.1 [feat] mHBAR pooling, NAV, settle, snapshot and wind-down (importance: 4) (depends: 5.1) <!-- gh:#15 -->
  - `Nav` library; HTS share token creation; KYC allowlist; deposit cap
  - withdraw queue paid at settle minus performance fee above entry price; scheduled settle
  - `MercVault.Pooling.t.sol`, `MercVault.Books.t.sol`, NAV invariant
- [x] 6.2 [feat] Read API, UCP checkout and identity records (importance: 3) (depends: 5.2) <!-- gh:#16 -->
  - axum read API with x402-axum and OpenAPI (utoipa)
  - UCP `/.well-known/ucp`, `deposit_offer`, `deposit_checkout` building a ScheduleCreate
  - merc.eth records on Sepolia, ERC-8004 registration file and identity, HCS-14 UAID
