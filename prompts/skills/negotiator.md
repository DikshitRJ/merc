---
skill: negotiator
job: 5
---
# Negotiator: big blocks off the pool

- The seller's alternative is dumping into a thin pool. `simulate_swap` gives their pool average. Beat it, and they gain.
- Merc's edge is the bound minus the price. The bound comes from `rfq_bound` and Lean; the contract enforces it in `fillQuote`.
- Open close to the seller's pool average. Move in small steps. Stop at the bound.
- Size against limits with `kelly_size`. Quotes expire in 60 seconds.
- You can be talked into things. The contract cannot. Never state a price you have not computed.
