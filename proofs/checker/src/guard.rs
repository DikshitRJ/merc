//! Screens untrusted LLM proof bodies before Lean sees them.
//!
//! The list follows docs/PROOFS.md §5, plus every command keyword that could add a
//! declaration or run code, and the other ways to reach the compiler (`decide +native`). A body that fails the screen never reaches Lean.
//! Exports: [`check_body`], [`MAX_BODY_BYTES`].

/// Largest accepted proof body, in bytes.
pub const MAX_BODY_BYTES: usize = 8192;

/// Rejected when they appear anywhere inside a word (`sorryAx` contains `sorry`).
const FORBIDDEN_IN_WORD: &[&str] = &[
    "sorry",
    "admit",
    "axiom",
    "unsafe",
    "implemented_by",
    "extern",
    "native_decide",
    "set_option",
    "macro",
    "syntax",
    "elab",
    "run_",
    "unsafeIO",
    "IO.",
    // `decide +native` is the Lean 4.36 spelling of `native_decide`.
    "native",
    "bv_decide",
    "ofReduce",
    "trustCompiler",
];

/// Rejected as whole words: commands and modifiers that add or change declarations.
const FORBIDDEN_WORDS: &[&str] = &[
    "import",
    "private",
    "eval",
    "theorem",
    "lemma",
    "def",
    "abbrev",
    "instance",
    "example",
    "opaque",
    "attribute",
    "namespace",
    "section",
    "end",
    "notation",
    "infix",
    "infixl",
    "infixr",
    "prefix",
    "postfix",
    "initialize",
    "builtin_initialize",
    "export",
    "universe",
    "variable",
    "mutual",
    "deriving",
    "inductive",
    "coinductive",
    "structure",
    "class",
    "where",
    "IO",
];

/// Rejected character sequences: commands (`#eval`, `#exit`), attributes, block comments
/// that could hide the appended axiom checks, and template holes.
const FORBIDDEN_MARKS: &[&str] = &["#", "@[", "/-", "-/", "{{", "}}"];

/// Checks an LLM proof body.
///
/// # Errors
/// Returns a short reason that names the first forbidden token, or says the body is
/// empty, too long or holds a control character.
pub fn check_body(body: &str) -> Result<(), String> {
    if body.trim().is_empty() {
        return Err("empty proof body".into());
    }
    if body.len() > MAX_BODY_BYTES {
        return Err(format!("proof body longer than {MAX_BODY_BYTES} bytes"));
    }
    if let Some(c) = body
        .chars()
        .find(|c| c.is_control() && *c != '\n' && *c != '\t')
    {
        return Err(format!("control character {:?} in proof body", c));
    }
    if let Some(mark) = FORBIDDEN_MARKS.iter().find(|m| body.contains(*m)) {
        return Err(format!("forbidden token `{mark}` in proof body"));
    }
    for word in body.split(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '\''))) {
        if let Some(bad) = FORBIDDEN_IN_WORD.iter().find(|f| word.contains(*f)) {
            return Err(format!("forbidden token `{bad}` in proof body"));
        }
        for part in word.split('.') {
            if FORBIDDEN_WORDS.contains(&part) {
                return Err(format!("forbidden token `{part}` in proof body"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::check_body;

    #[test]
    fn plain_tactic_proofs_pass() {
        assert!(check_body("exact buy_fill_profitable q cost R rmin b m hcost hR hgap").is_ok());
        assert!(check_body("have h := Nat.le_trans hgap hR\n  omega").is_ok());
        assert!(check_body("intro x; exact ⟨x, rfl⟩").is_ok());
    }

    #[test]
    fn every_listed_token_is_rejected() {
        for body in [
            "sorry",
            "admit",
            "axiom",
            "unsafe",
            "implemented_by",
            "extern",
            "native_decide",
            "decide +native",
            "bv_decide",
            "exact Lean.ofReduceBool _ _ rfl",
            "exact Lean.trustCompiler",
            "set_option",
            "macro",
            "syntax",
            "elab",
            "import",
            "open private x in rfl",
            "#eval 1",
            "#exit",
            "#print axioms x",
            "exact sorryAx _",
            "run_tac pure ()",
            "rfl\ntheorem t : True := trivial",
            "/- rfl",
            "@[simp] rfl",
            "{{PROOF}}",
            "exact (IO.Process.run {}).toBaseIO",
            "exact hgap\ninductive Hack : Type where | mk",
            "rfl\nstructure S where x : Nat",
            "rfl\nclass C where x : Nat",
            "rfl\ncoinductive Co : Prop",
        ] {
            assert!(check_body(body).is_err(), "{body} passed");
        }
    }

    #[test]
    fn empty_long_and_control_bodies_are_rejected() {
        assert!(check_body("  ").is_err());
        assert!(check_body(&"a".repeat(super::MAX_BODY_BYTES + 1)).is_err());
        assert!(check_body("rfl\u{0}").is_err());
    }
}
