//! The tool description a real model receives.
//!
//! A scope in `prompts/tools/scopes.json` names tools. The graph turns each into a [`ToolDef`]
//! (name, description, JSON schema) so the model can call it. Locked tools never get one.
//!
//! Imports: `serde_json`.
//! Exports: [`ToolDef`].

use serde_json::Value;

/// One tool as the provider sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef {
    /// Tool name.
    pub name: String,
    /// One-sentence description.
    pub description: String,
    /// JSON schema of the input.
    pub parameters: Value,
}
