//! Loads `prompts/tools/scopes.json`: which tools each LLM step may call.
//!
//! Loading fails when a scope lists a locked tool or a name the catalog does not know.
//!
//! Imports: `serde`, `serde_json`, [`crate::catalog`].
//! Exports: [`Scopes`], [`ToolScope`].

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::ToolError;
use crate::catalog::{LOCKED_TOOLS, find};

/// The file format.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScopesFile {
    version: u32,
    #[serde(default)]
    #[allow(dead_code)]
    notes: String,
    scopes: BTreeMap<String, Vec<String>>,
}

/// The tools one step may call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolScope {
    /// Step name (`investigate`, `plan`, ...).
    pub name: String,
    /// Tool names, in file order.
    pub tools: Vec<String>,
}

impl ToolScope {
    /// True when the scope lists `tool`.
    #[must_use]
    pub fn allows(&self, tool: &str) -> bool {
        self.tools.iter().any(|t| t == tool)
    }
}

/// Every step's scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scopes {
    scopes: BTreeMap<String, ToolScope>,
}

impl Scopes {
    /// Parses and checks a scopes file.
    ///
    /// # Errors
    /// Returns [`ToolError::LockedInScope`] when a scope lists a locked tool,
    /// [`ToolError::UnknownTool`] for a name not in the catalog, and [`ToolError::BadScopes`]
    /// for bad JSON, an unknown version or a repeated name.
    pub fn parse(json: &str) -> Result<Self, ToolError> {
        let file: ScopesFile =
            serde_json::from_str(json).map_err(|e| ToolError::BadScopes(e.to_string()))?;
        if file.version != 1 {
            return Err(ToolError::BadScopes(format!(
                "unknown version {}",
                file.version
            )));
        }
        let mut scopes = BTreeMap::new();
        for (name, tools) in file.scopes {
            for (i, tool) in tools.iter().enumerate() {
                if LOCKED_TOOLS.contains(&tool.as_str()) {
                    return Err(ToolError::LockedInScope {
                        scope: name,
                        tool: tool.clone(),
                    });
                }
                if find(tool).is_none() {
                    return Err(ToolError::UnknownTool(tool.clone()));
                }
                if tools.iter().take(i).any(|t| t == tool) {
                    return Err(ToolError::BadScopes(format!("{name} lists {tool} twice")));
                }
            }
            scopes.insert(name.clone(), ToolScope { name, tools });
        }
        Ok(Self { scopes })
    }

    /// Reads and checks a scopes file from disk.
    ///
    /// # Errors
    /// Returns [`ToolError::BadScopes`] when the file cannot be read, and the errors of
    /// [`Scopes::parse`].
    pub fn load(path: &Path) -> Result<Self, ToolError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| ToolError::BadScopes(format!("{}: {e}", path.display())))?;
        Self::parse(&text)
    }

    /// The scope of `step`, if the file defines it.
    #[must_use]
    pub fn scope(&self, step: &str) -> Option<&ToolScope> {
        self.scopes.get(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The repository's scopes file.
    const REPO_SCOPES: &str = include_str!("../../../../prompts/tools/scopes.json");

    #[test]
    fn repository_scopes_load() {
        let scopes = Scopes::parse(REPO_SCOPES).unwrap();
        assert!(scopes.scope("plan").unwrap().allows("fill_profit"));
        assert!(!scopes.scope("investigate").unwrap().allows("fill_profit"));
    }

    /// Scenario: Locked tool in scopes. WHEN `scopes.json` lists `set_bands` THEN loading fails.
    #[test]
    fn locked_tool_in_scopes_fails_to_load() {
        for locked in LOCKED_TOOLS {
            let json =
                format!(r#"{{"version": 1, "scopes": {{"plan": ["avg_fill", "{locked}"]}}}}"#);
            assert!(
                matches!(
                    Scopes::parse(&json),
                    Err(ToolError::LockedInScope { ref scope, ref tool }) if scope == "plan" && tool == locked
                ),
                "{locked}"
            );
        }
    }

    #[test]
    fn unknown_tools_versions_and_repeats_fail() {
        assert!(matches!(
            Scopes::parse(r#"{"version": 1, "scopes": {"plan": ["drop_table"]}}"#),
            Err(ToolError::UnknownTool(_))
        ));
        assert!(Scopes::parse(r#"{"version": 2, "scopes": {}}"#).is_err());
        assert!(
            Scopes::parse(r#"{"version": 1, "scopes": {"plan": ["avg_fill", "avg_fill"]}}"#)
                .is_err()
        );
        assert!(Scopes::parse(r#"{"version": 1, "scopes": {}, "extra": 1}"#).is_err());
    }
}
