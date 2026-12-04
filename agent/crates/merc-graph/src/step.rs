//! The step ids and the edges between them (ARCHITECTURE.md §4.1).
//!
//! Imports: none.
//! Exports: [`Step`], [`Next`].

/// A step of the tick graph. The id is the graph-flow task id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// 1. Read chain data. Plain code.
    Observe,
    /// 2. Decision model: does this tick need a decision?
    Triage,
    /// 3. LLM with read tools.
    Investigate,
    /// 4. Decision model: seller label and `p`, then calibrate.
    Judge,
    /// One more LLM look when `p` is near 0.5.
    SecondLook,
    /// 4b. `min_confidence`: is `p` at least `p*`?
    Gate,
    /// Pull the buy side; the sell side keeps running.
    Pull,
    /// 5. LLM with compute and simulate tools.
    Plan,
    /// 6. lean-checker.
    Prove,
    /// 7. Re-run receipts, check limits and budget.
    Guard,
    /// 8. Commit the card to HCS, then send the transaction.
    Execute,
    /// 9. Record the outcome.
    Learn,
}

impl Step {
    /// Every step.
    pub const ALL: [Self; 12] = [
        Self::Observe,
        Self::Triage,
        Self::Investigate,
        Self::Judge,
        Self::SecondLook,
        Self::Gate,
        Self::Pull,
        Self::Plan,
        Self::Prove,
        Self::Guard,
        Self::Execute,
        Self::Learn,
    ];

    /// The task id.
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::Observe => "observe",
            Self::Triage => "triage",
            Self::Investigate => "investigate",
            Self::Judge => "judge",
            Self::SecondLook => "second_look",
            Self::Gate => "gate",
            Self::Pull => "pull",
            Self::Plan => "plan",
            Self::Prove => "prove",
            Self::Guard => "guard",
            Self::Execute => "execute",
            Self::Learn => "learn",
        }
    }
}

/// Where the session goes after a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// To another step.
    To(Step),
    /// The tick is over.
    End,
}
