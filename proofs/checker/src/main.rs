//! lean-checker: HTTP service that checks Merc plans with Lean 4.
//!
//! `POST /check` takes a plan instance (and optionally an LLM proof body),
//! renders a Lean file from `templates/`, runs `lake env lean` with a timeout
//! and returns pass, or the failing hypothesis with its values.
//! The API is specified in `docs/PROOFS.md`. Not implemented yet.

fn main() {}
