//! Writes `OUT_DIR/imercvault.rs`: a `sol!` call over `contracts/src/interfaces/IMercVault.sol`
//! without block comments.
//!
//! `sol!` tokenizes Solidity with the Rust lexer, which nests block comments. The interface's
//! section banners (`/*////...////*/`) open a nested comment and never close it. The `///` doc
//! line comments stay, so the generated bindings keep their docs.

use std::error::Error;
use std::path::Path;

/// Removes `/* ... */` comments. Text inside `//` line comments and string literals is kept.
fn strip_block_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek().copied()) {
            ('/', Some('/')) => {
                out.push(c);
                for n in chars.by_ref() {
                    out.push(n);
                    if n == '\n' {
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                    }
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            ('"', _) => {
                out.push(c);
                let mut escaped = false;
                for n in chars.by_ref() {
                    out.push(n);
                    if n == '"' && !escaped {
                        break;
                    }
                    escaped = n == '\\' && !escaped;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn main() -> Result<(), Box<dyn Error>> {
    let manifest = std::env::var("CARGO_MANIFEST_DIR")?;
    let source = Path::new(&manifest).join("../../../contracts/src/interfaces/IMercVault.sol");
    println!("cargo:rerun-if-changed={}", source.display());
    let text = std::fs::read_to_string(&source)?;
    let out = Path::new(&std::env::var("OUT_DIR")?).join("imercvault.rs");
    let code = format!(
        "alloy::sol! {{\n#![sol(rpc, all_derives)]\n{}\n}}\n",
        strip_block_comments(&text)
    );
    std::fs::write(out, code)?;
    Ok(())
}
