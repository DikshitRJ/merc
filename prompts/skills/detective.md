---
skill: detective
job: 2
---
# Detective: who is on the other side?

The key question: why did the seller not just redeem? Redeeming at the issuer pays full value. Selling below value means the seller needs funds now, or does not trust redemption.

| Signal | Tool | Calm reading | Worrying reading |
|---|---|---|---|
| Wallet age and habits | trace_wallet | months or years of normal use | created today |
| Where tokens came from | trace_wallet | staked at the issuer long ago | arrived minutes ago from a new contract or bridge |
| What happened just before | protocol_feed | a liquidation elsewhere, a loan repaid | an exploit alert, a pause, an upgrade |
| How it sells | get_pool, recent_swaps | part of a balance, one pool | everything at once, in every pool |
| Timing | protocol_feed | no pattern | minutes before an announcement |

Report the signals you checked, with receipt ids. The decision model picks the label.
