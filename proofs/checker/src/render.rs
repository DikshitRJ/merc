//! Fills Lean templates and statements, and reads facts back from the rendered file.
//!
//! A template is Lean source with `{{name}}` holes. Every hole except `{{card_id}}` is a
//! plan parameter and takes a natural number. A statement has one `{{PROOF}}` hole.
//! Exports: [`Rendered`], [`render_template`], [`insert_proof`], [`combine`],
//! [`theorems`], [`side_condition`], [`describe`].

use std::collections::BTreeMap;

use serde_json::{Map, Value};

/// Most decimal digits accepted for one parameter.
pub const MAX_DIGITS: usize = 78;

/// A filled template and the numerals that went into it.
#[derive(Debug, Clone)]
pub struct Rendered {
    /// Lean source.
    pub source: String,
    /// Parameter name to its decimal numeral.
    pub values: BTreeMap<String, String>,
}

/// Fills the holes of `template` with `params` and `card_id`.
///
/// # Errors
/// Returns a message for a missing or unknown parameter, a value that is not a natural
/// number (JSON integer or decimal string), or a `card_id` with characters other than
/// ASCII letters, digits, `-`, `_`, `.` and `:`.
pub fn render_template(
    template: &str,
    params: &Map<String, Value>,
    card_id: &str,
) -> Result<Rendered, String> {
    if card_id.len() > 128
        || !card_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:".contains(c))
    {
        return Err("card_id must be at most 128 characters of [A-Za-z0-9-_.:]".into());
    }
    let holes = holes(template);
    let mut values = BTreeMap::new();
    for name in holes.iter().filter(|h| h.as_str() != "card_id") {
        let value = params
            .get(name)
            .ok_or_else(|| format!("missing parameter {name}"))?;
        values.insert(name.clone(), numeral(name, value)?);
    }
    if let Some(extra) = params.keys().find(|k| !values.contains_key(*k)) {
        return Err(format!("unknown parameter {extra}"));
    }
    let mut source = template.replace("{{card_id}}", card_id);
    for (name, numeral) in &values {
        source = source.replace(&format!("{{{{{name}}}}}"), numeral);
    }
    Ok(Rendered { source, values })
}

/// Names inside `{{ }}` holes, in order of first use.
fn holes(text: &str) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        let after = &rest[start + 2..];
        let Some(end) = after.find("}}") else { break };
        let name = after[..end].trim().to_string();
        if !names.contains(&name) {
            names.push(name);
        }
        rest = &after[end + 2..];
    }
    names
}

/// Converts a JSON value to a canonical decimal numeral.
fn numeral(name: &str, value: &Value) -> Result<String, String> {
    let digits = match value {
        Value::Number(n) => n.as_u64().map(|v| v.to_string()),
        Value::String(s)
            if !s.is_empty() && s.len() <= MAX_DIGITS && s.bytes().all(|b| b.is_ascii_digit()) =>
        {
            let trimmed = s.trim_start_matches('0');
            Some(if trimmed.is_empty() {
                "0".to_string()
            } else {
                trimmed.to_string()
            })
        }
        _ => None,
    };
    digits.ok_or_else(|| {
        format!("parameter {name} must be a natural number (integer or decimal string)")
    })
}

/// Puts `body` into the `{{PROOF}}` hole of `statement`, indenting every body line.
///
/// # Errors
/// Returns a message when the statement does not have exactly one `{{PROOF}}` hole.
pub fn insert_proof(statement: &str, body: &str) -> Result<String, String> {
    if statement.matches("{{PROOF}}").count() != 1 {
        return Err("statement must have exactly one {{PROOF}} hole".into());
    }
    let mut out = Vec::new();
    for line in statement.lines() {
        if let Some(at) = line.find("{{PROOF}}") {
            let indent = " ".repeat(line[..at].chars().count());
            let body_lines: Vec<&str> = body.trim_end().lines().collect();
            out.push(format!(
                "{indent}{}",
                body_lines.join(&format!("\n{indent}"))
            ));
        } else {
            out.push(line.to_string());
        }
    }
    Ok(out.join("\n") + "\n")
}

/// Joins a rendered template and a statement into one file with all imports at the top.
pub fn combine(template: &str, statement: &str) -> String {
    let mut imports: Vec<&str> = Vec::new();
    let mut bodies = Vec::new();
    for text in [template, statement] {
        let mut body = Vec::new();
        for line in text.lines() {
            if line.starts_with("import ") {
                if !imports.contains(&line) {
                    imports.push(line);
                }
            } else {
                body.push(line);
            }
        }
        bodies.push(body.join("\n"));
    }
    format!(
        "{}\n{}\n\n{}\n",
        imports.join("\n"),
        bodies[0].trim_end(),
        bodies[1].trim()
    )
}

/// Top-level theorems of `source` as (1-based line, name), in file order.
pub fn theorems(source: &str) -> Vec<(usize, String)> {
    source
        .lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let rest = line.strip_prefix("theorem ")?;
            let name: String = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && *c != ':')
                .collect();
            (!name.is_empty()).then_some((i + 1, name))
        })
        .collect()
}

/// The proposition of a template side condition (`theorem n : P := by decide` gives `P`).
pub fn side_condition(line: &str) -> Option<String> {
    let rest = line.strip_prefix("theorem ")?;
    let (_, after_name) = rest.split_once(" : ")?;
    let prop = after_name.trim_end().strip_suffix(":= by decide")?;
    Some(prop.trim().to_string())
}

/// Describes a failed side condition with the values of the parameters it uses:
/// `b + m ≤ rmin with b = 129500000, m = 1000000, rmin = 130000000`.
pub fn describe(prop: &str, values: &BTreeMap<String, String>) -> String {
    let mut used: Vec<String> = Vec::new();
    for word in prop.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        if let Some(v) = values.get(word) {
            let pair = format!("{word} = {v}");
            if !used.contains(&pair) {
                used.push(pair);
            }
        }
    }
    if used.is_empty() {
        prop.to_string()
    } else {
        format!("{prop} with {}", used.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn params(v: Value) -> Map<String, Value> {
        v.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn renders_numbers_and_big_decimal_strings() {
        let r = render_template(
            "def a : Nat := {{a}}\ndef b : Nat := {{b}} -- {{card_id}}",
            &params(json!({"a": 7, "b": "000340282366920938463463374607431768211456"})),
            "c-1",
        )
        .expect("renders");
        assert_eq!(
            r.source,
            "def a : Nat := 7\ndef b : Nat := 340282366920938463463374607431768211456 -- c-1"
        );
    }

    #[test]
    fn rejects_bad_parameters() {
        let t = "{{a}}";
        for bad in [
            json!({}),
            json!({"a": 1, "z": 2}),
            json!({"a": -1}),
            json!({"a": 1.5}),
            json!({"a": "1e3"}),
            json!({"a": ""}),
            json!({"a": "1\n#exit"}),
            json!({"a": null}),
        ] {
            assert!(
                render_template(t, &params(bad.clone()), "").is_err(),
                "{bad} passed"
            );
        }
        assert!(render_template(t, &params(json!({"a": 1})), "x\ny").is_err());
    }

    #[test]
    fn inserts_multiline_body_with_indent() {
        let s = insert_proof("theorem t : True := by\n  {{PROOF}}\n", "skip\ntrivial")
            .expect("one hole");
        assert_eq!(s, "theorem t : True := by\n  skip\n  trivial\n");
        assert!(insert_proof("no hole", "rfl").is_err());
    }

    #[test]
    fn combine_hoists_imports() {
        let out = combine(
            "import A\nopen A\ndef x := 1\n",
            "import A\nimport B\ntheorem t : True := by\n  trivial\n",
        );
        assert_eq!(
            out,
            "import A\nimport B\nopen A\ndef x := 1\n\ntheorem t : True := by\n  trivial\n"
        );
    }

    #[test]
    fn finds_theorems_and_describes_side_conditions() {
        let src = "def b : Nat := 1\ntheorem hgap : b + m ≤ rmin := by decide\ntheorem t1 : True := trivial";
        assert_eq!(
            theorems(src),
            vec![(2, "hgap".to_string()), (3, "t1".to_string())]
        );
        let prop =
            side_condition("theorem hgap : b + m ≤ rmin := by decide").expect("side condition");
        let values = BTreeMap::from([
            ("b".into(), "1".into()),
            ("m".into(), "2".into()),
            ("rmin".into(), "3".into()),
        ]);
        assert_eq!(
            describe(&prop, &values),
            "b + m ≤ rmin with b = 1, m = 2, rmin = 3"
        );
        assert_eq!(side_condition("theorem t1 : True := trivial"), None);
    }
}
