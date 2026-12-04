//! RFQ replies and signed quotes (docs/INTERFACES.md, RFQ messages).
//!
//! Prices, amounts, nonces and expiry are decimal strings on the wire.
//!
//! Imports: `merc-math` units, [`crate::serde_util`], `serde`, `schemars`, `uuid`.
//! Exports: [`RfqStatus`], [`SignedQuote`], [`RfqReply`].

use merc_math::{Amount, Price};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::serde_util::{amount_str, opt_price_str, price_str, u64_str};
use crate::{EvmAddress, Hash32};

/// State of an RFQ reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RfqStatus {
    /// A counter-offer inside the bound.
    Offer,
    /// Agreed: `quote` holds the signed quote.
    Quote,
    /// Merc declines.
    Declined,
    /// The quote expired.
    Expired,
    /// The seller filled the quote.
    Filled,
}

/// An EIP-712 quote signed by the agent key. The seller passes it to `fillQuote`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SignedQuote {
    /// Seller EVM address.
    pub seller: EvmAddress,
    /// Token EVM address.
    pub token: EvmAddress,
    /// Token amount in base units.
    #[serde(with = "amount_str")]
    #[schemars(with = "String")]
    pub amount: Amount,
    /// Price, 1e8.
    #[serde(with = "price_str")]
    #[schemars(with = "String")]
    pub price: Price,
    /// Bound `r_min − m`, 1e8. The vault checks `price ≤ bound`.
    #[serde(with = "price_str")]
    #[schemars(with = "String")]
    pub bound: Price,
    /// Quote nonce. The vault fills each nonce once.
    #[serde(with = "u64_str")]
    #[schemars(with = "String")]
    pub nonce: u64,
    /// Expiry in Unix seconds.
    #[serde(with = "u64_str")]
    #[schemars(with = "String")]
    pub expiry: u64,
    /// Proof hash already posted to HCS.
    pub proof_hash: Hash32,
    /// 65-byte signature as `0x` hex.
    pub signature: String,
    /// Vault proxy address (EIP-712 verifying contract).
    pub vault: EvmAddress,
    /// Chain id: 295 mainnet, 296 testnet.
    pub chain_id: u64,
}

/// The reply Merc sends to a seller in an RFQ session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RfqReply {
    /// RFQ id.
    pub rfq_id: Uuid,
    /// Reply state.
    pub status: RfqStatus,
    /// Offered price, 1e8, as a string. Comes from a tool, never from the LLM text.
    #[serde(with = "opt_price_str", default)]
    #[schemars(with = "Option<String>")]
    pub offer_price: Option<Price>,
    /// Message text written by the LLM.
    pub message: String,
    /// Signed quote when `status` is `quote`.
    pub quote: Option<SignedQuote>,
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The RFQ quote example from docs/INTERFACES.md with valid addresses and hashes.
    pub(crate) const QUOTE_REPLY: &str = r#"{
      "rfq_id": "0192f3c4-0000-7000-8000-000000000001",
      "status": "quote",
      "offer_price": "128000000",
      "message": "Agreed at 1.28.",
      "quote": {
        "seller": "0x00000000000000000000000000000000000a11ce",
        "token": "0x00000000000000000000000000000000000cba44",
        "amount": "2500000000000",
        "price": "128000000", "bound": "129000000", "nonce": "77", "expiry": "1765201327",
        "proofHash": "0x1111111111111111111111111111111111111111111111111111111111111111",
        "signature": "0xabcd",
        "vault": "0x0000000000000000000000000000000000000fa7",
        "chainId": 296
      }
    }"#;

    #[test]
    fn quote_reply_round_trips_with_string_numbers() {
        let reply: RfqReply = serde_json::from_str(QUOTE_REPLY).unwrap();
        let quote = reply.quote.as_ref().unwrap();
        assert_eq!(quote.amount, Amount::new(2_500_000_000_000));
        assert_eq!(quote.nonce, 77);
        let json = serde_json::to_value(&reply).unwrap();
        assert_eq!(json["quote"]["price"], "128000000");
        assert_eq!(json["offer_price"], "128000000");
        let again: RfqReply = serde_json::from_value(json).unwrap();
        assert_eq!(again, reply);
    }

    #[test]
    fn numeric_price_is_rejected() {
        let bad = QUOTE_REPLY.replace(
            "\"offer_price\": \"128000000\"",
            "\"offer_price\": 128000000",
        );
        assert!(serde_json::from_str::<RfqReply>(&bad).is_err());
        let neg = QUOTE_REPLY.replace("\"nonce\": \"77\"", "\"nonce\": \"-77\"");
        assert!(serde_json::from_str::<RfqReply>(&neg).is_err());
    }
}
