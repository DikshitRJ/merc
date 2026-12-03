# 0018. mHBAR pooling

- Date: 2026-12-04
- Status: Accepted

## Context

- Other agents and people want exposure without running their own agent.

## Decision

- The vault mints mHBAR, an HTS share token, against HBAR deposits at NAV.
- The vault owns every asset and makes every decision. Withdrawals pay at the next settle minus a 20% performance fee above entry.
- Testnet only, KYC allowlist, deposit cap.

## Consequences

- Merc can show a real pooled product.
- NAV logic adds risk; it is not audited.
