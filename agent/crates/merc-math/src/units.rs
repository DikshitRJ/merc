//! Unit newtypes for prices, amounts, profit, probabilities and ratios.
//!
//! Money never crosses a crate boundary as a bare integer. Scales follow `docs/TOOLS.md` §1.
//!
//! Money serializes as a JSON integer when it fits in 64 bits and as a decimal string above that,
//! so `serde_json::Value` never fails on a `u128` or `i128` (ADR 0025). It reads both forms.
//!
//! Imports: `serde` (JSON for tool inputs and receipts), [`crate::MathError`].
//! Exports: [`Price`], [`Amount`], [`Pnl`], [`Prob`], [`Bps`], [`Side`], [`Token`],
//! [`PRICE_SCALE`], [`PPM`], [`BPS`].

use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::MathError;

/// Writes `value` as a JSON integer if it fits in `u64`, else as a decimal string.
fn serialize_u128<S: Serializer>(value: u128, ser: S) -> Result<S::Ok, S::Error> {
    match u64::try_from(value) {
        Ok(small) => ser.serialize_u64(small),
        Err(_) => ser.collect_str(&value),
    }
}

/// Writes `value` as a JSON integer if it fits in `i64` or `u64`, else as a decimal string.
fn serialize_i128<S: Serializer>(value: i128, ser: S) -> Result<S::Ok, S::Error> {
    if let Ok(small) = i64::try_from(value) {
        ser.serialize_i64(small)
    } else if let Ok(small) = u64::try_from(value) {
        ser.serialize_u64(small)
    } else {
        ser.collect_str(&value)
    }
}

/// Reads a non-negative integer from a JSON integer or a decimal string of digits.
struct U128Visitor;

impl Visitor<'_> for U128Visitor {
    type Value = u128;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a non-negative integer or a decimal integer string")
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<u128, E> {
        Ok(u128::from(v))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<u128, E> {
        Ok(v)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<u128, E> {
        u128::try_from(v).map_err(|_| E::custom("expected a non-negative integer"))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<u128, E> {
        if v.is_empty() || !v.bytes().all(|c| c.is_ascii_digit()) {
            return Err(E::custom(format!(
                "expected a decimal integer string, got {v:?}"
            )));
        }
        v.parse().map_err(E::custom)
    }
}

/// Reads a signed integer from a JSON integer or a decimal string with an optional `-`.
struct I128Visitor;

impl Visitor<'_> for I128Visitor {
    type Value = i128;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("an integer or a decimal integer string")
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<i128, E> {
        Ok(i128::from(v))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<i128, E> {
        Ok(i128::from(v))
    }

    fn visit_i128<E: de::Error>(self, v: i128) -> Result<i128, E> {
        Ok(v)
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<i128, E> {
        let digits = v.strip_prefix('-').unwrap_or(v);
        if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
            return Err(E::custom(format!(
                "expected a decimal integer string, got {v:?}"
            )));
        }
        v.parse().map_err(E::custom)
    }
}

/// Fixed-point scale of [`Price`]: 1.0 is `100_000_000`.
pub const PRICE_SCALE: u128 = 100_000_000;
/// Number of decimals in [`PRICE_SCALE`].
pub const PRICE_DECIMALS: usize = 8;
/// Parts per million: a [`Prob`] of 1.0.
pub const PPM: u32 = 1_000_000;
/// Basis points: a [`Bps`] of 100%.
pub const BPS: u16 = 10_000;

/// A price of a token in its underlying coin, scaled by 1e8 (1.2775 is `127_750_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Price(u128);

impl Serialize for Price {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        serialize_u128(self.0, ser)
    }
}

impl<'de> Deserialize<'de> for Price {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_any(U128Visitor).map(Self)
    }
}

impl Price {
    /// Wraps a raw 1e8-scaled value.
    #[must_use]
    pub const fn new(raw: u128) -> Self {
        Self(raw)
    }

    /// Returns the raw 1e8-scaled value.
    #[must_use]
    pub const fn get(self) -> u128 {
        self.0
    }

    /// Parses a decimal literal such as `"1.2775"` without floats.
    ///
    /// # Errors
    /// Returns [`MathError::InvalidDecimal`] for an empty part, a sign, a non-digit or more
    /// than 8 decimals, and [`MathError::Overflow`] if the value does not fit in `u128`.
    pub fn parse(text: &str) -> Result<Self, MathError> {
        let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
        if !digits(whole) || (text.contains('.') && !digits(frac)) || frac.len() > PRICE_DECIMALS {
            return Err(MathError::InvalidDecimal);
        }
        let whole: u128 = whole.parse().map_err(|_| MathError::Overflow)?;
        let padded = format!("{frac:0<PRICE_DECIMALS$}");
        let frac: u128 = padded.parse().map_err(|_| MathError::InvalidDecimal)?;
        whole
            .checked_mul(PRICE_SCALE)
            .and_then(|w| w.checked_add(frac))
            .map(Self)
            .ok_or(MathError::Overflow)
    }
}

impl FromStr for Price {
    type Err = MathError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// An amount of a token in its base units (8 decimals for HBAR, 6 for SAUCE).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Amount(u128);

impl Serialize for Amount {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        serialize_u128(self.0, ser)
    }
}

impl<'de> Deserialize<'de> for Amount {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_any(U128Visitor).map(Self)
    }
}

impl Amount {
    /// The zero amount.
    pub const ZERO: Self = Self(0);

    /// Wraps a raw base-unit value.
    #[must_use]
    pub const fn new(base_units: u128) -> Self {
        Self(base_units)
    }

    /// Returns the raw base-unit value.
    #[must_use]
    pub const fn get(self) -> u128 {
        self.0
    }

    /// Converts whole tokens to base units (10,000 HBARX is `1_000_000_000_000`).
    ///
    /// # Errors
    /// Returns [`MathError::Overflow`] if the result does not fit in `u128`.
    pub fn from_whole(whole: u128, token: Token) -> Result<Self, MathError> {
        10_u128
            .checked_pow(token.decimals())
            .and_then(|unit| whole.checked_mul(unit))
            .map(Self)
            .ok_or(MathError::Overflow)
    }
}

/// A signed profit or loss in base units of the underlying coin. Negative is a loss.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Pnl(i128);

impl Serialize for Pnl {
    fn serialize<S: Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        serialize_i128(self.0, ser)
    }
}

impl<'de> Deserialize<'de> for Pnl {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        de.deserialize_any(I128Visitor).map(Self)
    }
}

impl Pnl {
    /// Wraps a raw signed base-unit value.
    #[must_use]
    pub const fn new(base_units: i128) -> Self {
        Self(base_units)
    }

    /// Returns the raw signed base-unit value.
    #[must_use]
    pub const fn get(self) -> i128 {
        self.0
    }
}

/// A probability in parts per million, from 0 to 1,000,000 (0.956 is `956_000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct Prob(u32);

impl Prob {
    /// Probability 0.
    pub const ZERO: Self = Self(0);
    /// Probability 0.5.
    pub const HALF: Self = Self(500_000);
    /// Probability 1.
    pub const ONE: Self = Self(PPM);

    /// Wraps a ppm value.
    ///
    /// # Errors
    /// Returns [`MathError::ProbOutOfRange`] above 1,000,000.
    pub const fn new(ppm: u32) -> Result<Self, MathError> {
        if ppm > PPM {
            Err(MathError::ProbOutOfRange(ppm))
        } else {
            Ok(Self(ppm))
        }
    }

    /// Returns the ppm value.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl TryFrom<u32> for Prob {
    type Error = MathError;

    fn try_from(ppm: u32) -> Result<Self, Self::Error> {
        Self::new(ppm)
    }
}

impl From<Prob> for u32 {
    fn from(p: Prob) -> Self {
        p.0
    }
}

/// A ratio, fee or limit in basis points, from 0 to 10,000 (30% is `3000`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct Bps(u16);

impl Bps {
    /// Zero basis points.
    pub const ZERO: Self = Self(0);
    /// 100%.
    pub const FULL: Self = Self(BPS);

    /// Wraps a basis-point value.
    ///
    /// # Errors
    /// Returns [`MathError::BpsOutOfRange`] above 10,000.
    pub const fn new(bps: u16) -> Result<Self, MathError> {
        if bps > BPS {
            Err(MathError::BpsOutOfRange(bps))
        } else {
            Ok(Self(bps))
        }
    }

    /// Returns the basis-point value.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for Bps {
    type Error = MathError;

    fn try_from(bps: u16) -> Result<Self, Self::Error> {
        Self::new(bps)
    }
}

impl From<Bps> for u16 {
    fn from(b: Bps) -> Self {
        b.0
    }
}

/// Which side of the book Merc is on. Buy: Merc pays the underlying and gets tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    /// Merc buys tokens below true value.
    Buy,
    /// Merc sells tokens above true value.
    Sell,
}

/// A token Merc holds or quotes, with its decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Token {
    /// Native HBAR (tinybars).
    #[serde(rename = "HBAR")]
    Hbar,
    /// Wrapped HBAR.
    #[serde(rename = "WHBAR")]
    Whbar,
    /// Stader staked HBAR.
    #[serde(rename = "HBARX")]
    Hbarx,
    /// Merc vault share.
    #[serde(rename = "mHBAR")]
    Mhbar,
    /// `SaucerSwap` token.
    #[serde(rename = "SAUCE")]
    Sauce,
    /// Infinity Pool staked SAUCE.
    #[serde(rename = "xSAUCE")]
    Xsauce,
    /// USD Coin.
    #[serde(rename = "USDC")]
    Usdc,
}

impl Token {
    /// Number of decimals of the token's base unit.
    #[must_use]
    pub const fn decimals(self) -> u32 {
        match self {
            Self::Hbar | Self::Whbar | Self::Hbarx | Self::Mhbar => 8,
            Self::Sauce | Self::Xsauce | Self::Usdc => 6,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Spec fixed-point-math / Scaled integer units / Price literal.
    #[test]
    fn price_literal_is_scaled_by_1e8() {
        assert_eq!(Price::parse("1.2775").unwrap().get(), 127_750_000);
        assert_eq!("2".parse::<Price>().unwrap().get(), 200_000_000);
        assert_eq!(Price::parse("0.00000001").unwrap().get(), 1);
    }

    #[test]
    fn bad_price_literals_are_rejected() {
        for bad in ["", ".5", "1.", "-1", "+1", "1.000000001", "1,5", "1e8"] {
            assert_eq!(Price::parse(bad), Err(MathError::InvalidDecimal), "{bad}");
        }
        assert_eq!(
            Price::parse("9".repeat(40).as_str()),
            Err(MathError::Overflow)
        );
    }

    #[test]
    fn prob_and_bps_reject_values_above_one() {
        assert_eq!(
            Prob::new(1_000_001),
            Err(MathError::ProbOutOfRange(1_000_001))
        );
        assert_eq!(Bps::new(10_001), Err(MathError::BpsOutOfRange(10_001)));
        assert!(Prob::try_from(2_000_000_u32).is_err());
        assert!(Bps::try_from(20_000_u16).is_err());
    }

    // Review #50: money must survive `serde_json::Value`, which stops at 64 bits.
    #[test]
    fn money_round_trips_through_json_value_beyond_64_bits() {
        for raw in [
            0,
            1,
            u128::from(u64::MAX),
            u128::from(u64::MAX) + 1,
            u128::MAX,
        ] {
            let value = serde_json::to_value(Amount::new(raw)).unwrap();
            assert_eq!(serde_json::from_value::<Amount>(value).unwrap().get(), raw);
            let value = serde_json::to_value(Price::new(raw)).unwrap();
            assert_eq!(serde_json::from_value::<Price>(value).unwrap().get(), raw);
        }
        for raw in [
            0,
            -1,
            i128::from(i64::MIN),
            i128::from(i64::MIN) - 1,
            i128::from(u64::MAX),
            i128::MAX,
            i128::MIN,
        ] {
            let value = serde_json::to_value(Pnl::new(raw)).unwrap();
            assert_eq!(serde_json::from_value::<Pnl>(value).unwrap().get(), raw);
        }
    }

    #[test]
    fn small_money_stays_a_json_integer_and_large_money_is_a_string() {
        assert_eq!(
            serde_json::to_value(Amount::new(5)).unwrap(),
            serde_json::json!(5)
        );
        assert_eq!(
            serde_json::to_value(Amount::new(u128::from(u64::MAX) + 1)).unwrap(),
            serde_json::json!("18446744073709551616")
        );
        assert_eq!(
            serde_json::to_value(Pnl::new(-5)).unwrap(),
            serde_json::json!(-5)
        );
        assert_eq!(
            serde_json::to_value(Pnl::new(i128::MIN)).unwrap(),
            serde_json::json!("-170141183460469231731687303715884105728")
        );
    }

    #[test]
    fn money_accepts_decimal_strings_and_integers() {
        let amount: Amount = serde_json::from_str("\"1000000000000\"").unwrap();
        assert_eq!(amount.get(), 1_000_000_000_000);
        let amount: Amount = serde_json::from_str("1000000000000").unwrap();
        assert_eq!(amount.get(), 1_000_000_000_000);
        let price: Price =
            serde_json::from_str("\"340282366920938463463374607431768211455\"").unwrap();
        assert_eq!(price.get(), u128::MAX);
        let pnl: Pnl = serde_json::from_str("\"-20000000000000000000\"").unwrap();
        assert_eq!(pnl.get(), -20_000_000_000_000_000_000);
        let pnl: Pnl = serde_json::from_str("-7").unwrap();
        assert_eq!(pnl.get(), -7);
    }

    #[test]
    fn money_rejects_floats_signs_and_junk() {
        for bad in [
            "\"\"", "\"1.5\"", "\"-1\"", "\"+1\"", "\" 1\"", "\"1e3\"", "1.5", "-1", "null",
        ] {
            assert!(serde_json::from_str::<Amount>(bad).is_err(), "amount {bad}");
            assert!(serde_json::from_str::<Price>(bad).is_err(), "price {bad}");
        }
        for bad in [
            "\"\"", "\"-\"", "\"+1\"", "\"1.5\"", "\"--1\"", "1.5", "null",
        ] {
            assert!(serde_json::from_str::<Pnl>(bad).is_err(), "pnl {bad}");
        }
        let too_big = format!("\"{}0\"", u128::MAX);
        assert!(serde_json::from_str::<Amount>(&too_big).is_err());
    }

    #[test]
    fn whole_tokens_convert_to_base_units() {
        assert_eq!(
            Amount::from_whole(10_000, Token::Hbarx).unwrap().get(),
            1_000_000_000_000
        );
        assert_eq!(Amount::from_whole(1, Token::Usdc).unwrap().get(), 1_000_000);
        assert_eq!(
            Amount::from_whole(u128::MAX, Token::Hbar),
            Err(MathError::Overflow)
        );
    }
}
