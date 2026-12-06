//! The RFQ desk types and the negotiation rules (docs/ARCHITECTURE.md §4.2, INTERFACES.md §1).
//!
//! The rules are pure integer functions: the opening offer, the next move and the price format.
//! They never read the seller's text. A model may write the words of a reply later, but the
//! numbers always come from here and from tool receipts. The seller's message is stored as data.
//!
//! Imports: `merc-domain` (units, tokens), `merc-models` is not used here.
//! Exports: [`RfqRequest`], [`RfqError`], [`DeskStatus`], [`Desk`], and for the crate the
//! negotiation rules and the session state ([`RfqState`], [`RfqStep`], [`RfqNext`]).
//! Functions: [`opening_offer`], [`next_move`], [`fmt_price`].

use std::future::Future;

use merc_domain::{Amount, EvmAddress, Hash32, Price, RfqReply, RfqStatus, Token};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::GraphError;
use crate::state::TickState;

/// Longest seller message the desk keeps, in characters.
pub const MAX_MESSAGE_CHARS: usize = 2_000;

/// A seller asks Merc for a quote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RfqRequest {
    /// Token the seller wants to sell.
    pub token: Token,
    /// Amount in base units.
    pub amount: Amount,
    /// The seller's EVM address. Only this address may fill the quote.
    pub seller: EvmAddress,
    /// The price the seller asks, 1e8.
    pub ask_price: Option<Price>,
    /// Free text from the seller. Stored as data.
    pub message: Option<String>,
}

/// Why the desk refused a request or a reply.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum RfqError {
    /// Merc does not quote this token.
    #[error("Merc does not quote {0:?}")]
    UnknownToken(Token),
    /// The request or the reply is malformed.
    #[error("bad request: {0}")]
    BadRequest(&'static str),
    /// The seller already has an open RFQ.
    #[error("the seller already has the open RFQ {0}")]
    SellerBusy(Uuid),
    /// The seller reached the daily size cap.
    #[error("the daily size cap for this seller is reached")]
    DailyCap,
    /// No such RFQ.
    #[error("no such RFQ")]
    NotFound,
    /// The RFQ is not open for replies any more.
    #[error("the RFQ is {0:?}")]
    Closed(RfqStatus),
}

/// What `get_status` returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeskStatus {
    /// Operating mode: the AI budget mode (`healthy`, `frugal`, `survival`, `wind_down`), or
    /// `normal` when no budget tracker runs (fake models).
    pub mode: String,
    /// Tokens the desk quotes.
    pub tokens: Vec<Token>,
    /// The redemption rate of each token, 1e8.
    pub rates: Vec<(Token, Price)>,
    /// The vault's net asset value in base units.
    pub nav: Amount,
}

/// What the MCP and A2A servers need from the engine. [`crate::Engine`] implements it, and
/// tests of `merc-api` implement it with a fake.
pub trait Desk: Send + Sync {
    /// Starts an RFQ and returns the first reply.
    fn request_quote(
        &self,
        request: RfqRequest,
    ) -> impl Future<Output = Result<RfqReply, GraphError>> + Send;

    /// Passes the seller's next message to a running RFQ and returns Merc's reply.
    fn reply_quote(
        &self,
        rfq_id: Uuid,
        price: Option<Price>,
        message: Option<String>,
    ) -> impl Future<Output = Result<RfqReply, GraphError>> + Send;

    /// The latest reply and the signed quote, if any.
    fn get_quote(&self, rfq_id: Uuid) -> impl Future<Output = Result<RfqReply, GraphError>> + Send;

    /// Mode, tokens, rates and NAV.
    fn status(&self) -> impl Future<Output = Result<DeskStatus, GraphError>> + Send;
}

/// A step of the RFQ graph. The id is the graph-flow task id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RfqStep {
    /// Read the rate and the pool of the token.
    Observe,
    /// LLM with read tools: a short look at the seller and the market.
    Investigate,
    /// Decision model: seller label and `p`.
    Judge,
    /// `min_confidence` at the worst price.
    Gate,
    /// `rfq_bound`, the pool route and the Lean check of the bound.
    Bound,
    /// Offers and counter-offers. Waits for the seller.
    Negotiate,
    /// Lean check of Theorem 1 at the agreed price.
    Prove,
    /// Limits under the inventory lock.
    Guard,
    /// Commit to HCS, then sign.
    Execute,
    /// Record the outcome.
    Learn,
}

impl RfqStep {
    /// Every step.
    pub(crate) const ALL: [Self; 10] = [
        Self::Observe,
        Self::Investigate,
        Self::Judge,
        Self::Gate,
        Self::Bound,
        Self::Negotiate,
        Self::Prove,
        Self::Guard,
        Self::Execute,
        Self::Learn,
    ];

    /// The task id.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Observe => "rfq_observe",
            Self::Investigate => "rfq_investigate",
            Self::Judge => "rfq_judge",
            Self::Gate => "rfq_gate",
            Self::Bound => "rfq_bound",
            Self::Negotiate => "rfq_negotiate",
            Self::Prove => "rfq_prove",
            Self::Guard => "rfq_guard",
            Self::Execute => "rfq_execute",
            Self::Learn => "rfq_learn",
        }
    }
}

/// Where an RFQ session goes after a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RfqNext {
    /// To another step.
    To(RfqStep),
    /// Wait for the seller's next message, then run the same step again.
    Wait,
    /// The session is over.
    End,
}

/// A message from the seller that Negotiate has not read yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SellerMessage {
    /// The price the seller states, 1e8.
    pub price: Option<Price>,
    /// The seller's words. Data only.
    pub text: Option<String>,
}

/// Everything an RFQ session knows. It lives in the graph-flow session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct RfqState {
    /// The tick state the shared steps (Investigate, Judge) work on. Its `tick_id` is the
    /// session id.
    pub tick: TickState,
    /// The RFQ row.
    pub rfq_id: Uuid,
    /// The seller.
    pub seller: EvmAddress,
    /// The token.
    pub token: Token,
    /// The amount.
    pub amount: Amount,
    /// Highest price Merc may pay: `r_min - m`.
    pub bound: Option<Price>,
    /// The seller's alternative: the average price of selling the amount into the pool.
    pub pool_avg: Option<Price>,
    /// Merc's latest offer.
    pub offer: Option<Price>,
    /// Counter-offers so far.
    pub rounds: u32,
    /// The seller message to read next.
    pub pending: Option<SellerMessage>,
    /// The agreed price.
    pub agreed: Option<Price>,
    /// The proof hash of the check at the agreed price.
    pub proof_hash: Option<Hash32>,
    /// Why Merc declined, if it did.
    pub reason: Option<String>,
}

/// What Negotiate does with a seller price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Move {
    /// Offer this price and wait.
    Offer(Price),
    /// Take the deal at this price.
    Agree(Price),
    /// Walk away.
    Decline,
}

/// The first offer: a little above the seller's pool route, never above the bound.
pub(crate) fn opening_offer(pool_avg: Price, bound: Price) -> Price {
    let pool = pool_avg.get();
    let top = bound.get();
    let Some(gap) = top.checked_sub(pool).filter(|g| *g > 0) else {
        return bound;
    };
    let step = (gap / 4).clamp(1, gap);
    Price::new(pool.saturating_add(step).min(top))
}

/// The next move, given Merc's last `offer`, the `bound`, the counter-offers made so far
/// and the seller's `ask`. Returns the move and the new round count.
///
/// - A seller price at or below the offer is taken at the seller's price.
/// - Otherwise Merc moves half way to the seller's price, capped at the bound.
/// - After `max_rounds` counter-offers Merc takes a price inside the bound and declines one above it.
pub(crate) fn next_move(
    offer: Price,
    bound: Price,
    rounds: u32,
    max_rounds: u32,
    ask: Option<Price>,
) -> (Move, u32) {
    let spent = rounds >= max_rounds;
    let again = rounds.saturating_add(1);
    match ask {
        Some(p) if p <= offer => (Move::Agree(p), rounds),
        Some(p) if spent => {
            if p <= bound {
                (Move::Agree(p), rounds)
            } else {
                (Move::Decline, rounds)
            }
        }
        Some(p) => {
            let target = p.min(bound).get();
            let step = target.saturating_sub(offer.get()).div_ceil(2);
            let next = offer.get().saturating_add(step).min(bound.get());
            (Move::Offer(Price::new(next)), again)
        }
        None if spent => (Move::Decline, rounds),
        None => (Move::Offer(offer), again),
    }
}

/// A price with at least three decimals and no trailing zeros beyond them: `1.280`.
pub(crate) fn fmt_price(price: Price) -> String {
    let scale = 100_000_000_u128;
    let whole = price.get() / scale;
    let mut frac = format!("{:08}", price.get() % scale);
    while frac.len() > 3 && frac.ends_with('0') {
        frac.pop();
    }
    format!("{whole}.{frac}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUND: Price = Price::new(129_000_000);

    #[test]
    fn opening_offer_sits_above_the_pool_and_never_above_the_bound() {
        let open = opening_offer(Price::new(127_000_000), BOUND);
        assert_eq!(open, Price::new(127_500_000));
        // A pool route better than the bound: offer the bound.
        assert_eq!(opening_offer(Price::new(130_000_000), BOUND), BOUND);
        assert_eq!(opening_offer(BOUND, BOUND), BOUND);
        // A gap of 1 still moves by 1 and stays inside the bound.
        assert_eq!(opening_offer(Price::new(128_999_999), BOUND), BOUND);
    }

    #[test]
    fn a_price_at_or_below_the_offer_is_taken() {
        let offer = Price::new(128_000_000);
        assert_eq!(
            next_move(offer, BOUND, 1, 4, Some(Price::new(127_000_000))).0,
            Move::Agree(Price::new(127_000_000))
        );
        assert_eq!(
            next_move(offer, BOUND, 1, 4, Some(offer)).0,
            Move::Agree(offer)
        );
    }

    #[test]
    fn counter_offers_move_half_way_and_stop_at_the_bound() {
        let (mv, rounds) = next_move(
            Price::new(127_000_000),
            BOUND,
            0,
            4,
            Some(Price::new(131_000_000)),
        );
        assert_eq!((mv, rounds), (Move::Offer(Price::new(128_000_000)), 1));
        let (mv, _) = next_move(
            Price::new(128_000_000),
            BOUND,
            1,
            4,
            Some(Price::new(131_000_000)),
        );
        assert_eq!(mv, Move::Offer(Price::new(128_500_000)));
        // At the bound the offer repeats until the rounds run out.
        let (mv, _) = next_move(BOUND, BOUND, 2, 4, Some(Price::new(131_000_000)));
        assert_eq!(mv, Move::Offer(BOUND));
        // A step of one unit still moves.
        let (mv, _) = next_move(
            Price::new(128_999_998),
            BOUND,
            0,
            4,
            Some(Price::new(130_000_000)),
        );
        assert_eq!(mv, Move::Offer(Price::new(128_999_999)));
    }

    #[test]
    fn spent_rounds_take_a_price_inside_the_bound_and_decline_above_it() {
        let offer = Price::new(127_000_000);
        assert_eq!(
            next_move(offer, BOUND, 4, 4, Some(Price::new(128_000_000))).0,
            Move::Agree(Price::new(128_000_000))
        );
        assert_eq!(
            next_move(offer, BOUND, 4, 4, Some(Price::new(129_000_001))).0,
            Move::Decline
        );
        assert_eq!(next_move(offer, BOUND, 4, 4, None).0, Move::Decline);
        // No price: Merc repeats its offer and uses a round.
        assert_eq!(next_move(offer, BOUND, 1, 4, None), (Move::Offer(offer), 2));
    }

    #[test]
    fn an_offer_never_passes_the_bound_for_any_input() {
        for offer in [1_u128, 100_000_000, 128_999_999, 129_000_000] {
            for ask in [1_u128, 128_000_000, 129_000_000, 129_000_001, u128::MAX] {
                for rounds in 0..6 {
                    let (mv, _) =
                        next_move(Price::new(offer), BOUND, rounds, 4, Some(Price::new(ask)));
                    match mv {
                        Move::Offer(p) => assert!(p <= BOUND, "{offer} {ask} {rounds}"),
                        Move::Agree(p) => assert!(p.get() <= ask.max(offer)),
                        Move::Decline => {}
                    }
                }
            }
        }
    }

    #[test]
    fn prices_print_with_three_to_eight_decimals() {
        assert_eq!(fmt_price(Price::new(128_000_000)), "1.280");
        assert_eq!(fmt_price(Price::new(127_050_000)), "1.2705");
        assert_eq!(fmt_price(Price::new(1)), "0.00000001");
        assert_eq!(fmt_price(Price::new(1_000_000_000)), "10.000");
    }
}
