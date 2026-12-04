//! Large integers in tool JSON: written as decimal strings, read from numbers or strings.
//!
//! `serde_json` cannot hold an integer above `u64::MAX` in a `Value` number, so every
//! `u128` and `i128` money value in a tool input, output or lean-checker request is a decimal
//! string (ADR 0025). Inputs still accept plain JSON integers up to `u64::MAX`.
//!
//! Imports: `serde`, `schemars`, `serde_json`.
//! Exports: [`dec`], [`opt_dec`], [`DecSchema`], [`Nat`], [`nat`], [`int`].

use std::borrow::Cow;
use std::fmt;

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

/// A `u128` as a JSON decimal string.
#[must_use]
pub fn nat(v: u128) -> Value {
    Value::String(v.to_string())
}

/// An `i128` as a JSON decimal string.
#[must_use]
pub fn int(v: i128) -> Value {
    Value::String(v.to_string())
}

/// Reads a `u128` from a JSON integer or a decimal string.
struct DecVisitor;

impl Visitor<'_> for DecVisitor {
    type Value = u128;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a non-negative integer or a decimal string")
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<u128, E> {
        Ok(u128::from(v))
    }

    fn visit_u128<E: de::Error>(self, v: u128) -> Result<u128, E> {
        Ok(v)
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<u128, E> {
        u128::try_from(v).map_err(|_| E::custom("negative integer"))
    }

    fn visit_f64<E: de::Error>(self, _v: f64) -> Result<u128, E> {
        Err(E::custom("write integers above 2^64 as decimal strings"))
    }

    fn visit_str<E: de::Error>(self, s: &str) -> Result<u128, E> {
        if s.is_empty() || s.len() > 39 || !s.bytes().all(|b| b.is_ascii_digit()) {
            return Err(E::custom("expected a decimal string"));
        }
        s.parse()
            .map_err(|_| E::custom("decimal string above u128"))
    }
}

/// `#[serde(with = "crate::num::dec")]` for a `u128` field.
pub mod dec {
    use super::{DecVisitor, Deserializer, Serializer};

    /// Writes the value as a decimal string.
    ///
    /// # Errors
    /// Returns the serializer's error.
    #[allow(clippy::trivially_copy_pass_by_ref, reason = "serde with signature")]
    pub fn serialize<S: Serializer>(v: &u128, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(v)
    }

    /// Reads a JSON integer or a decimal string.
    ///
    /// # Errors
    /// Returns an error for a negative, fractional or malformed value.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u128, D::Error> {
        d.deserialize_any(DecVisitor)
    }
}

/// `#[serde(with = "crate::num::opt_dec")]` for an `Option<u128>` field.
pub mod opt_dec {
    use super::{Deserialize, Deserializer, Nat, Serialize, Serializer};

    /// Writes `Some` as a decimal string and `None` as null.
    ///
    /// # Errors
    /// Returns the serializer's error.
    #[allow(clippy::ref_option, reason = "serde with signature")]
    pub fn serialize<S: Serializer>(v: &Option<u128>, s: S) -> Result<S::Ok, S::Error> {
        v.map(Nat).serialize(s)
    }

    /// Reads null, a JSON integer or a decimal string.
    ///
    /// # Errors
    /// Returns an error for a malformed value.
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u128>, D::Error> {
        Ok(Option::<Nat>::deserialize(d)?.map(|n| n.0))
    }
}

/// Schema of a decimal value: an integer or a string of digits.
pub struct DecSchema;

impl JsonSchema for DecSchema {
    fn schema_name() -> Cow<'static, str> {
        "Decimal".into()
    }

    fn json_schema(_generator: &mut SchemaGenerator) -> Schema {
        json_schema!({
            "description": "Non-negative integer. Write values above 18446744073709551615 as a decimal string.",
            "anyOf": [
                {"type": "integer", "minimum": 0},
                {"type": "string", "pattern": "^[0-9]{1,39}$"}
            ]
        })
    }
}

/// A `u128` that serializes as a decimal string. Used where `with` does not fit (map values).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Nat(pub u128);

impl Serialize for Nat {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        dec::serialize(&self.0, s)
    }
}

impl<'de> Deserialize<'de> for Nat {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        dec::deserialize(d).map(Nat)
    }
}

impl JsonSchema for Nat {
    fn schema_name() -> Cow<'static, str> {
        DecSchema::schema_name()
    }

    fn json_schema(generator: &mut SchemaGenerator) -> Schema {
        DecSchema::json_schema(generator)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_and_strings_in_strings_out() {
        let big: Nat = serde_json::from_value(json!("128000000000000000000")).unwrap();
        assert_eq!(big.0, 128_000_000_000_000_000_000);
        assert_eq!(
            serde_json::to_value(big).unwrap(),
            json!("128000000000000000000")
        );
        let small: Nat = serde_json::from_value(json!(42)).unwrap();
        assert_eq!(small.0, 42);
        for bad in [
            json!(-1),
            json!(1.5),
            json!("1e3"),
            json!(""),
            json!("-5"),
            json!(1e20),
        ] {
            assert!(serde_json::from_value::<Nat>(bad.clone()).is_err(), "{bad}");
        }
        let none: Option<Nat> = serde_json::from_value(json!(null)).unwrap();
        assert!(none.is_none());
    }
}
