//! Serde helpers for integers carried as decimal strings.
//!
//! The RFQ messages in docs/INTERFACES.md carry prices, amounts and nonces as strings, so
//! JSON clients that use 64-bit floats keep every digit.
//!
//! Imports: `serde`, `merc-math` units.
//! Exports: the modules [`price_str`], [`amount_str`], [`opt_price_str`] and [`u64_str`].

use serde::{Deserialize, Deserializer, Serializer, de::Error as _};

/// Parses a decimal string of ASCII digits into a `u128`.
fn parse_u128<'de, D: Deserializer<'de>>(de: D) -> Result<u128, D::Error> {
    let text = String::deserialize(de)?;
    if text.is_empty() || !text.bytes().all(|c| c.is_ascii_digit()) {
        return Err(D::Error::custom(format!(
            "expected a decimal integer string, got {text:?}"
        )));
    }
    text.parse::<u128>().map_err(D::Error::custom)
}

/// A [`merc_math::Price`] as a decimal string of its raw 1e8-scaled value.
pub mod price_str {
    use super::{Deserializer, Serializer, parse_u128};
    use merc_math::Price;

    /// Writes the raw value as a string.
    ///
    /// # Errors
    /// Returns the serializer's error.
    pub fn serialize<S: Serializer>(value: &Price, ser: S) -> Result<S::Ok, S::Error> {
        ser.collect_str(&value.get())
    }

    /// Reads a string of digits.
    ///
    /// # Errors
    /// Returns an error for an empty string, a non-digit or a value above `u128::MAX`.
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Price, D::Error> {
        parse_u128(de).map(Price::new)
    }
}

/// An optional [`merc_math::Price`] as a decimal string or `null`.
pub mod opt_price_str {
    use super::{Deserialize, Deserializer, Serializer};
    use merc_math::Price;

    /// Writes the raw value as a string, or `null`.
    ///
    /// # Errors
    /// Returns the serializer's error.
    pub fn serialize<S: Serializer>(value: &Option<Price>, ser: S) -> Result<S::Ok, S::Error> {
        match value {
            Some(price) => ser.collect_str(&price.get()),
            None => ser.serialize_none(),
        }
    }

    /// Reads a string of digits or `null`.
    ///
    /// # Errors
    /// Returns an error for a string that is not a decimal integer.
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Price>, D::Error> {
        let text: Option<String> = Option::deserialize(de)?;
        text.map(|t| {
            if t.is_empty() || !t.bytes().all(|c| c.is_ascii_digit()) {
                return Err(serde::de::Error::custom(format!(
                    "expected digits, got {t:?}"
                )));
            }
            t.parse::<u128>()
                .map(Price::new)
                .map_err(serde::de::Error::custom)
        })
        .transpose()
    }
}

/// An [`merc_math::Amount`] as a decimal string of base units.
pub mod amount_str {
    use super::{Deserializer, Serializer, parse_u128};
    use merc_math::Amount;

    /// Writes the base units as a string.
    ///
    /// # Errors
    /// Returns the serializer's error.
    pub fn serialize<S: Serializer>(value: &Amount, ser: S) -> Result<S::Ok, S::Error> {
        ser.collect_str(&value.get())
    }

    /// Reads a string of digits.
    ///
    /// # Errors
    /// Returns an error for an empty string, a non-digit or a value above `u128::MAX`.
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<Amount, D::Error> {
        parse_u128(de).map(Amount::new)
    }
}

/// A `u64` (nonce, Unix seconds) as a decimal string.
pub mod u64_str {
    use super::{Deserializer, Serializer, parse_u128};
    use serde::de::Error as _;

    /// Writes the value as a string.
    ///
    /// # Errors
    /// Returns the serializer's error.
    pub fn serialize<S: Serializer>(value: &u64, ser: S) -> Result<S::Ok, S::Error> {
        ser.collect_str(value)
    }

    /// Reads a string of digits that fits in `u64`.
    ///
    /// # Errors
    /// Returns an error for a non-digit or a value above `u64::MAX`.
    pub fn deserialize<'de, D: Deserializer<'de>>(de: D) -> Result<u64, D::Error> {
        let raw = parse_u128(de)?;
        u64::try_from(raw).map_err(D::Error::custom)
    }
}
