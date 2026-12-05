//! Fixed-size hashes and EVM addresses as validated hex strings.
//!
//! Imports: `serde`, `schemars`.
//! Exports: [`Hash32`] (a 32-byte hash shown as `0x` + 64 hex characters) and
//! [`EvmAddress`] (`0x` + 40 hex characters).

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::DomainError;

/// A 32-byte hash (SHA-256 receipt hash, proof hash). JSON form: `0x` + 64 lowercase hex.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Hash32(pub [u8; 32]);

impl Hash32 {
    /// Returns the raw bytes.
    #[must_use]
    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Parses `0x` + 64 hex characters (the `0x` is optional).
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidHex`] for a wrong length or a non-hex character.
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let hex = text.strip_prefix("0x").unwrap_or(text);
        let bad = || DomainError::InvalidHex(text.to_owned());
        // `from_str_radix` accepts a leading sign, so check every character first.
        if hex.len() != 64 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let mut out = [0_u8; 32];
        for (slot, pair) in out.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
            let pair = std::str::from_utf8(pair.as_slice()).map_err(|_| bad())?;
            *slot = u8::from_str_radix(pair, 16).map_err(|_| bad())?;
        }
        Ok(Self(out))
    }

    /// Lowercase hex of the bytes, without `0x`.
    #[must_use]
    pub fn to_hex(&self) -> String {
        use fmt::Write as _;
        self.0.iter().fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
    }
}

impl fmt::Display for Hash32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "0x{}", self.to_hex())
    }
}

impl fmt::Debug for Hash32 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl TryFrom<String> for Hash32 {
    type Error = DomainError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<Hash32> for String {
    fn from(value: Hash32) -> Self {
        value.to_string()
    }
}

impl JsonSchema for Hash32 {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Hash32".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "string",
            "pattern": "^0x[0-9a-f]{64}$",
            "description": "32-byte hash as 0x + 64 lowercase hex characters"
        })
    }
}

/// An EVM address: `0x` followed by 40 hex characters. The case is kept as given.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct EvmAddress(String);

impl EvmAddress {
    /// Validates `0x` + 40 hex characters.
    ///
    /// # Errors
    /// Returns [`DomainError::InvalidAddress`] otherwise.
    pub fn parse(text: &str) -> Result<Self, DomainError> {
        let ok = text
            .strip_prefix("0x")
            .is_some_and(|h| h.len() == 40 && h.bytes().all(|c| c.is_ascii_hexdigit()));
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(DomainError::InvalidAddress(text.to_owned()))
        }
    }

    /// The address text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EvmAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for EvmAddress {
    type Error = DomainError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(&value)
    }
}

impl From<EvmAddress> for String {
    fn from(value: EvmAddress) -> Self {
        value.0
    }
}

impl JsonSchema for EvmAddress {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "EvmAddress".into()
    }

    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({ "type": "string", "pattern": "^0x[0-9a-fA-F]{40}$" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_round_trips_through_hex() {
        let h = Hash32([0xab; 32]);
        let text = h.to_string();
        assert_eq!(text.len(), 66);
        assert_eq!(Hash32::parse(&text).unwrap(), h);
        assert_eq!(Hash32::parse(&text[2..]).unwrap(), h);
    }

    #[test]
    fn hash_rejects_bad_input() {
        assert!(Hash32::parse("0x12").is_err());
        assert!(Hash32::parse(&format!("0x{}", "zz".repeat(32))).is_err());
    }

    // Review #50: `u8::from_str_radix` accepts a leading plus sign.
    #[test]
    fn hash_rejects_signed_byte_pairs() {
        assert!(Hash32::parse(&format!("0x+a{}", "00".repeat(31))).is_err());
        assert!(Hash32::parse(&format!("0x-a{}", "00".repeat(31))).is_err());
        assert!(Hash32::parse(&format!("0x{}", "+a".repeat(32))).is_err());
    }

    #[test]
    fn address_is_validated() {
        assert!(EvmAddress::parse("0x00000000000000000000000000000000004a3b2c").is_ok());
        assert!(EvmAddress::parse("0x123").is_err());
        assert!(EvmAddress::parse("00000000000000000000000000000000004a3b2c00").is_err());
    }
}
