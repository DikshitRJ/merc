//! Conversions between Rust types and column values.
//!
//! Numeric money columns travel as text so every digit is exact. Vectors travel as the
//! pgvector text form `[v1,v2,...]`.
//!
//! Imports: `merc-domain` units and text enums.
//! Exports (crate): `dec`, `dec_i`, `u128_of`, `i128_of`, `hash_of`, `vector_text`,
//! `i32_of`, `i64_of`, `u64_of`, `u32_of` and [`EMBEDDING_DIM`].

use std::fmt::Write as _;

use merc_domain::{Hash32, Prob};

use crate::StoreError;

/// Embedding dimension of every `vector` column (`EMBEDDING_DIM` in `.env.example`).
pub const EMBEDDING_DIM: usize = 1024;

/// An unsigned integer as numeric text.
pub(crate) fn dec(value: u128) -> String {
    value.to_string()
}

/// A signed integer as numeric text.
pub(crate) fn dec_i(value: i128) -> String {
    value.to_string()
}

/// Parses numeric text into `u128`.
pub(crate) fn u128_of(column: &'static str, text: &str) -> Result<u128, StoreError> {
    text.parse().map_err(|_| StoreError::Corrupt {
        column,
        value: text.to_owned(),
    })
}

/// Parses numeric text into `i128`.
pub(crate) fn i128_of(column: &'static str, text: &str) -> Result<i128, StoreError> {
    text.parse().map_err(|_| StoreError::Corrupt {
        column,
        value: text.to_owned(),
    })
}

/// A 32-byte hash from a bytea value.
pub(crate) fn hash_of(column: &'static str, bytes: &[u8]) -> Result<Hash32, StoreError> {
    <[u8; 32]>::try_from(bytes)
        .map(Hash32)
        .map_err(|_| StoreError::Corrupt {
            column,
            value: format!("{} bytes", bytes.len()),
        })
}

/// A probability as an integer ppm column.
pub(crate) fn ppm(p: Prob) -> Result<i32, StoreError> {
    i32::try_from(p.get()).map_err(|_| StoreError::OutOfRange("ppm"))
}

/// A probability from an integer ppm column.
pub(crate) fn prob_of(column: &'static str, raw: i32) -> Result<Prob, StoreError> {
    u32::try_from(raw)
        .ok()
        .and_then(|v| Prob::new(v).ok())
        .ok_or(StoreError::Corrupt {
            column,
            value: raw.to_string(),
        })
}

/// `u32` to an integer column.
pub(crate) fn i32_of(name: &'static str, value: u32) -> Result<i32, StoreError> {
    i32::try_from(value).map_err(|_| StoreError::OutOfRange(name))
}

/// `u64` to a bigint column.
pub(crate) fn i64_of(name: &'static str, value: u64) -> Result<i64, StoreError> {
    i64::try_from(value).map_err(|_| StoreError::OutOfRange(name))
}

/// A bigint column to `u64`.
pub(crate) fn u64_of(column: &'static str, value: i64) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::Corrupt {
        column,
        value: value.to_string(),
    })
}

/// An integer column to `u32`.
pub(crate) fn u32_of(column: &'static str, value: i32) -> Result<u32, StoreError> {
    u32::try_from(value).map_err(|_| StoreError::Corrupt {
        column,
        value: value.to_string(),
    })
}

/// Parses a stable text id with `parse`, or reports a corrupt column.
pub(crate) fn enum_of<T>(
    column: &'static str,
    text: &str,
    parse: impl Fn(&str) -> Option<T>,
) -> Result<T, StoreError> {
    parse(text).ok_or_else(|| StoreError::Corrupt {
        column,
        value: text.to_owned(),
    })
}

/// Parses a token or side through its serde name.
pub(crate) fn serde_enum_of<T: serde::de::DeserializeOwned>(
    column: &'static str,
    text: &str,
) -> Result<T, StoreError> {
    serde_json::from_value(serde_json::Value::String(text.to_owned())).map_err(|_| {
        StoreError::Corrupt {
            column,
            value: text.to_owned(),
        }
    })
}

/// The serde name of a token or side, for a text column.
pub(crate) fn serde_name<T: serde::Serialize>(value: &T) -> Result<String, StoreError> {
    match serde_json::to_value(value)? {
        serde_json::Value::String(s) => Ok(s),
        other => Err(StoreError::Corrupt {
            column: "enum",
            value: other.to_string(),
        }),
    }
}

/// The pgvector text form of an embedding. Embeddings are model outputs, not money.
pub(crate) fn vector_text(values: &[f32]) -> Result<String, StoreError> {
    if values.len() != EMBEDDING_DIM || values.iter().any(|v| !v.is_finite()) {
        return Err(StoreError::BadEmbedding {
            expected: EMBEDDING_DIM,
            got: values.len(),
        });
    }
    let mut out = String::with_capacity(values.len().saturating_mul(10));
    out.push('[');
    for (i, v) in values.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{v}");
    }
    out.push(']');
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_text_round_trips() {
        assert_eq!(u128_of("x", &dec(u128::MAX)).unwrap(), u128::MAX);
        assert_eq!(i128_of("x", &dec_i(-5)).unwrap(), -5);
        assert!(u128_of("x", "1.5").is_err());
        assert!(u128_of("x", "-1").is_err());
    }

    #[test]
    fn vector_text_checks_dimension() {
        assert!(vector_text(&[1.0, 2.0]).is_err());
        let v = vec![0.5_f32; EMBEDDING_DIM];
        let text = vector_text(&v).unwrap();
        assert!(text.starts_with("[0.5,0.5"));
        let mut bad = v;
        bad[3] = f32::NAN;
        assert!(vector_text(&bad).is_err());
    }

    #[test]
    fn hash_needs_32_bytes() {
        assert!(hash_of("h", &[0; 31]).is_err());
        assert_eq!(hash_of("h", &[7; 32]).unwrap(), Hash32([7; 32]));
    }
}
