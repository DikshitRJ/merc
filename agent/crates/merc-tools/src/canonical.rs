//! Canonical JSON and the receipt hash (docs/TOOLS.md §2).
//!
//! Canonical JSON sorts object keys by byte order and has no whitespace, so the same value
//! always hashes the same, whatever map order `serde_json` uses.
//!
//! Imports: `serde_json`, `sha2`, `merc-domain` ([`Hash32`]).
//! Exports: [`canonical_json`], [`receipt_hash`].

use merc_domain::Hash32;
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Writes `value` as canonical JSON: sorted keys, no whitespace.
#[must_use]
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_value(value, &mut out);
    out
}

/// Appends the canonical form of `value` to `out`.
fn write_value(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                if let Some(v) = map.get(key) {
                    write_value(v, out);
                }
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// SHA-256 of the canonical JSON of `{tool, input, output, snapshot}`.
#[must_use]
pub fn receipt_hash(tool: &str, input: &Value, output: &Value, snapshot: Option<Uuid>) -> Hash32 {
    let body = serde_json::json!({
        "tool": tool,
        "input": input,
        "output": output,
        "snapshot": snapshot.map(|s| s.to_string()),
    });
    Hash32(Sha256::digest(canonical_json(&body).as_bytes()).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn key_order_does_not_change_the_text() {
        let a: Value = serde_json::from_str(r#"{"b":1,"a":{"y":[1,2],"x":"s"}}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{ "a": {"x": "s", "y": [1, 2]}, "b": 1 }"#).unwrap();
        assert_eq!(canonical_json(&a), r#"{"a":{"x":"s","y":[1,2]},"b":1}"#);
        assert_eq!(canonical_json(&a), canonical_json(&b));
    }

    #[test]
    fn receipt_hash_is_stable() {
        let input = json!({"side": "buy", "lower": 127_000_000, "upper": 128_500_000});
        let output = json!({"avg": 127_747_799});
        let h1 = receipt_hash("avg_fill", &input, &output, None);
        let h2 = receipt_hash("avg_fill", &input, &output, None);
        assert_eq!(h1, h2);
        assert_ne!(
            h1,
            receipt_hash("avg_fill", &input, &json!({"avg": 127_747_800}), None)
        );
        assert_ne!(
            h1,
            receipt_hash("avg_fill", &input, &output, Some(Uuid::nil()))
        );
        // Pinned value: changing the canonical form breaks every stored receipt.
        assert_eq!(
            h1.to_string(),
            "0xc68780f9e2394d27bd13027c1b5a1fd37ef6349e47ddb6612ebf0f9d72f88e63"
        );
    }
}
