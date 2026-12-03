---
skill: forecaster
job: 3
---
# Forecaster: tomorrow's xSAUCE ratio

rho rises once a day: rho_next = rho + sigma * Rev / (P_SAUCE * X). The `ratio_forecast` tool computes it.

Your part is the inputs a formula cannot know:
- Rev: is the rest of today normal? Look for token launches, exploits elsewhere, holidays.
- sigma: the buyback share set by governance. Read recent proposals and announcements; it changed more than once in 2026.

Collect these with `protocol_feed` and `ratio_forecast_inputs`, and report them with receipt ids.
