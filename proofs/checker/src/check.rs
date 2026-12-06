//! One check: render, screen, run Lean, then map the result to the API response.
//!
//! Imports: [`crate::render`] for templates, [`crate::guard`] for LLM bodies,
//! [`crate::lean`] to run Lean. Exports: [`Checker`], [`CheckRequest`], [`CheckResponse`],
//! [`ProofBody`], [`Kind`], [`Status`], [`Failed`], [`CheckError`], [`Health`].

use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;

use crate::config::Settings;
use crate::guard::check_body;
use crate::lean::{LeanError, LeanRunner, Message, RunOutcome};
use crate::render::{
    Rendered, combine, describe, insert_proof, render_template, side_condition, theorems,
};

/// Axioms that a passing result may depend on (docs/PROOFS.md §5).
pub const STANDARD_AXIOMS: &[&str] = &["propext", "Quot.sound", "Classical.choice"];

/// Longest Lean error text copied into a response.
const MAX_DETAIL: usize = 2000;

/// What to check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Theorem 1 for a buy band (`buy_band.lean.tmpl`).
    BuyBand,
    /// Theorem 1s for a sell band (`sell_band.lean.tmpl`).
    SellBand,
    /// RFQ theorem for a quote (`rfq.lean.tmpl`).
    Rfq,
    /// Theorem 2 for an exit (`exit.lean.tmpl`).
    Exit,
    /// An LLM proof body. The template comes from the statement id.
    Proof,
}

impl Kind {
    /// Template name of a plan kind; `None` for [`Kind::Proof`].
    fn template(self) -> Option<&'static str> {
        match self {
            Self::BuyBand => Some("buy_band"),
            Self::SellBand => Some("sell_band"),
            Self::Rfq => Some("rfq"),
            Self::Exit => Some("exit"),
            Self::Proof => None,
        }
    }
}

/// `POST /check` request body.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckRequest {
    /// Plan kind, or `proof`.
    pub kind: Kind,
    /// Card id, written into the rendered file as a comment.
    #[serde(default)]
    pub card_id: String,
    /// Template parameters: natural numbers as JSON integers or decimal strings.
    #[serde(default)]
    pub params: Map<String, Value>,
    /// Optional LLM proof of a registered statement.
    #[serde(default)]
    pub proof: Option<ProofBody>,
}

/// An LLM proof body for a registered statement.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProofBody {
    /// Statement id, `stmt_<kind>_v<n>`, a file in the statements folder.
    pub statement_id: String,
    /// Tactics that go into the statement's `{{PROOF}}` hole.
    pub body: String,
}

/// Outcome of a check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Every theorem compiled with standard axioms only.
    Pass,
    /// Lean rejected a theorem.
    Fail,
    /// The proof body or the axioms broke a rule.
    Rejected,
    /// Lean did not finish in time.
    Timeout,
}

/// The theorem that did not pass, and why.
#[derive(Debug, Clone, Serialize)]
pub struct Failed {
    /// Theorem name (`hgap`, a statement id), when one is known.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theorem: Option<String>,
    /// The failed condition with its values, or the reason.
    pub detail: String,
}

/// `POST /check` response body (docs/PROOFS.md §6).
#[derive(Debug, Clone, Serialize)]
pub struct CheckResponse {
    /// Outcome.
    pub status: Status,
    /// Theorems in the checked file, in order.
    pub theorems: Vec<String>,
    /// Set unless the status is `pass`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failed: Option<Failed>,
    /// `0x` + sha256(file || Lean version || library hash). Only on `pass`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof_hash: Option<String>,
    /// Lean version, for example `v4.36.0`.
    pub lean_version: String,
    /// Time spent on the check, in milliseconds.
    pub elapsed_ms: u64,
}

/// `GET /health` response body.
#[derive(Debug, Clone, Serialize)]
pub struct Health {
    /// Always `ok`.
    pub status: &'static str,
    /// Lean version.
    pub lean_version: String,
    /// `0x` + sha256 of the compiled `Merc` library.
    pub merc_hash: String,
}

/// A request the checker cannot handle.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    /// The request is malformed (HTTP 400).
    #[error("{0}")]
    BadRequest(String),
    /// A template or statement file is missing or broken (HTTP 500).
    #[error("{0}")]
    Setup(String),
    /// Lean could not run (HTTP 500).
    #[error(transparent)]
    Lean(#[from] LeanError),
}

/// The checking service: Lean toolchain, settings and a limit on parallel runs.
#[derive(Debug)]
pub struct Checker {
    runner: LeanRunner,
    settings: Settings,
    permits: Semaphore,
}

impl Checker {
    /// Builds a checker.
    pub fn new(runner: LeanRunner, settings: Settings) -> Self {
        let permits = Semaphore::new(settings.max_jobs.max(1));
        Self {
            runner,
            settings,
            permits,
        }
    }

    /// Health facts: Lean version and library hash.
    pub fn health(&self) -> Health {
        Health {
            status: "ok",
            lean_version: self.runner.version.clone(),
            merc_hash: hex(&self.runner.merc_hash),
        }
    }

    /// Checks one plan, with an optional LLM proof body.
    ///
    /// A proof body is screened before Lean runs; a forbidden token gives `rejected`.
    /// The template's side conditions always run, also in proof mode.
    ///
    /// # Errors
    /// [`CheckError::BadRequest`] for a malformed request, [`CheckError::Setup`] for a
    /// broken template or statement file, [`CheckError::Lean`] when Lean cannot start.
    pub async fn check(&self, req: CheckRequest) -> Result<CheckResponse, CheckError> {
        let start = Instant::now();
        let template_kind = template_kind(&req)?;
        let template = self.read(
            &self.settings.templates_dir,
            &format!("{template_kind}.lean.tmpl"),
        )?;
        let Rendered {
            source: rendered,
            values,
        } = render_template(&template, &req.params, &req.card_id)
            .map_err(CheckError::BadRequest)?;

        let mut source = rendered;
        if let Some(proof) = &req.proof {
            let statement = self.read(
                &self.settings.statements_dir,
                &format!("{}.lean", proof.statement_id),
            )?;
            if let Err(reason) = check_body(&proof.body) {
                let theorems = theorems(&source).into_iter().map(|(_, n)| n).collect();
                let failed = Failed {
                    theorem: Some(proof.statement_id.clone()),
                    detail: reason,
                };
                return Ok(self.response(Status::Rejected, theorems, Some(failed), None, start));
            }
            let filled = insert_proof(&statement, &proof.body).map_err(CheckError::Setup)?;
            source = combine(&source, &filled);
        }

        let decls = theorems(&source);
        let names: Vec<String> = decls.iter().map(|(_, n)| n.clone()).collect();
        // Line of the first appended `#print axioms`. Only reports from here on count.
        let first_print_line = source.lines().count() + 1;
        for name in &names {
            source.push_str(&format!("#print axioms {name}\n"));
        }

        let outcome = {
            let _permit = self
                .permits
                .acquire()
                .await
                .map_err(|e| CheckError::Setup(e.to_string()))?;
            self.runner.run(&source, self.settings.timeout).await?
        };
        let statement = req.proof.as_ref().map(|p| p.statement_id.clone());
        let messages = match outcome {
            RunOutcome::TimedOut => {
                let detail = format!(
                    "Lean did not finish in {} s",
                    self.settings.timeout.as_secs()
                );
                let failed = Failed {
                    theorem: statement,
                    detail,
                };
                return Ok(self.response(Status::Timeout, names, Some(failed), None, start));
            }
            RunOutcome::Finished(messages) => messages,
        };

        if let Some(error) = messages.iter().find(|m| m.severity == "error") {
            let (status, failed) = classify_error(error, &source, &decls, &values);
            return Ok(self.response(status, names, Some(failed), None, start));
        }
        if let Some(failed) = axiom_violation(&messages, &names, first_print_line) {
            return Ok(self.response(Status::Rejected, names, Some(failed), None, start));
        }
        let hash = self.proof_hash(&source);
        Ok(self.response(Status::Pass, names, None, Some(hash), start))
    }

    /// Reads `dir/file`; a missing file is a bad request (unknown kind or statement).
    fn read(&self, dir: &std::path::Path, file: &str) -> Result<String, CheckError> {
        let path = dir.join(file);
        std::fs::read_to_string(&path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                CheckError::BadRequest(format!("unknown template or statement {file}"))
            }
            _ => CheckError::Setup(format!("cannot read {}: {e}", path.display())),
        })
    }

    /// `0x` + sha256(source || Lean version || library hash).
    fn proof_hash(&self, source: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(source.as_bytes());
        hasher.update(self.runner.version.as_bytes());
        hasher.update(self.runner.merc_hash);
        hex(&hasher.finalize())
    }

    /// Builds a response with the elapsed time since `start`.
    fn response(
        &self,
        status: Status,
        theorems: Vec<String>,
        failed: Option<Failed>,
        proof_hash: Option<String>,
        start: Instant,
    ) -> CheckResponse {
        CheckResponse {
            status,
            theorems,
            failed,
            proof_hash,
            lean_version: self.runner.version.clone(),
            elapsed_ms: u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX),
        }
    }
}

/// Picks the template for a request and checks that a proof matches it.
fn template_kind(req: &CheckRequest) -> Result<&'static str, CheckError> {
    let from_statement = match &req.proof {
        Some(proof) => Some(statement_kind(&proof.statement_id)?),
        None => None,
    };
    match (req.kind.template(), from_statement) {
        (None, None) => Err(CheckError::BadRequest("kind proof needs a proof".into())),
        (None, Some(kind)) => Ok(kind),
        (Some(kind), None) => Ok(kind),
        (Some(kind), Some(stmt)) if kind == stmt => Ok(kind),
        (Some(kind), Some(stmt)) => Err(CheckError::BadRequest(format!(
            "statement for {stmt} does not match kind {kind}"
        ))),
    }
}

/// Template kind of a statement id `stmt_<kind>_v<n>`.
fn statement_kind(id: &str) -> Result<&'static str, CheckError> {
    let bad = || CheckError::BadRequest(format!("bad statement_id {id:?}"));
    let rest = id.strip_prefix("stmt_").ok_or_else(bad)?;
    let (kind, version) = rest.rsplit_once("_v").ok_or_else(bad)?;
    if version.is_empty() || !version.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    [Kind::BuyBand, Kind::SellBand, Kind::Rfq, Kind::Exit]
        .into_iter()
        .filter_map(Kind::template)
        .find(|k| *k == kind)
        .ok_or_else(bad)
}

/// Maps the first Lean error to a status and the theorem that holds it.
fn classify_error(
    error: &Message,
    source: &str,
    decls: &[(usize, String)],
    values: &std::collections::BTreeMap<String, String>,
) -> (Status, Failed) {
    let owner = decls.iter().rev().find(|(line, _)| *line <= error.pos.line);
    let theorem = owner.map(|(_, name)| name.clone());
    if error.kind == "runtime.maxHeartbeats" || error.data.contains("maximum number of heartbeats")
    {
        return (
            Status::Timeout,
            Failed {
                theorem,
                detail: "Lean hit its heartbeat limit".into(),
            },
        );
    }
    let condition = owner
        .and_then(|(line, _)| source.lines().nth(line - 1))
        .and_then(side_condition);
    let detail = match condition {
        Some(prop) => describe(&prop, values),
        None => error.data.chars().take(MAX_DETAIL).collect(),
    };
    (Status::Fail, Failed { theorem, detail })
}

/// Finds a theorem with a non-standard axiom, or without an axiom report.
///
/// Only information messages at or after `first_print_line` count. Lean prints the real
/// reports there. A proof body can print text of the same shape (`trace "..."`) but only
/// above that line, so it cannot stand in for a report.
fn axiom_violation(
    messages: &[Message],
    names: &[String],
    first_print_line: usize,
) -> Option<Failed> {
    for name in names {
        let quoted = format!("'{name}' ");
        let Some(report) = messages.iter().find(|m| {
            m.severity == "information"
                && m.pos.line >= first_print_line
                && m.data.starts_with(&quoted)
        }) else {
            return Some(Failed {
                theorem: Some(name.clone()),
                detail: format!("no axiom report for {name}"),
            });
        };
        if report.data.contains("does not depend on any axioms") {
            continue;
        }
        let list = report
            .data
            .split_once('[')
            .and_then(|(_, rest)| rest.split_once(']'))
            .map(|(inner, _)| inner)
            .unwrap_or_default();
        let extra: Vec<&str> = list
            .split(',')
            .map(str::trim)
            .filter(|a| !a.is_empty() && !STANDARD_AXIOMS.contains(a))
            .collect();
        if !extra.is_empty() || list.is_empty() {
            let detail = format!(
                "{name} depends on non-standard axioms: {}",
                extra.join(", ")
            );
            return Some(Failed {
                theorem: Some(name.clone()),
                detail,
            });
        }
    }
    None
}

/// `0x`-prefixed lower-case hex.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(2 + bytes.len() * 2);
    out.push_str("0x");
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(data: &str) -> Message {
        Message {
            severity: "information".into(),
            data: data.into(),
            pos: Default::default(),
            kind: String::new(),
        }
    }

    #[test]
    fn standard_axioms_pass_and_others_are_rejected() {
        let names = vec!["a".to_string(), "b".to_string()];
        let ok = [
            info("'a' depends on axioms: [propext, Quot.sound]"),
            info("'b' does not depend on any axioms"),
        ];
        assert!(axiom_violation(&ok, &names, 0).is_none());
        let bad = [
            info("'a' depends on axioms: [propext, cheat]"),
            info("'b' does not depend on any axioms"),
        ];
        let failed = axiom_violation(&bad, &names, 0).expect("rejected");
        assert_eq!(failed.theorem.as_deref(), Some("a"));
        assert!(failed.detail.contains("cheat"));
        assert!(
            axiom_violation(&ok[..1], &names, 0).is_some(),
            "missing report must reject"
        );
    }

    #[test]
    fn a_report_printed_above_the_axiom_lines_is_ignored() {
        let at = |line: usize, data: &str| Message {
            pos: crate::lean::Pos { line, column: 0 },
            ..info(data)
        };
        let names = vec!["a".to_string()];
        let forged = at(7, "'a' does not depend on any axioms");
        let real = at(20, "'a' depends on axioms: [propext, cheat]");
        let failed = axiom_violation(&[forged.clone(), real], &names, 20).expect("rejected");
        assert!(failed.detail.contains("cheat"));
        let missing = axiom_violation(&[forged], &names, 20).expect("no real report");
        assert!(missing.detail.contains("no axiom report"));
    }

    #[test]
    fn statement_ids_map_to_kinds() {
        assert_eq!(statement_kind("stmt_buy_band_v1").ok(), Some("buy_band"));
        assert_eq!(statement_kind("stmt_exit_v12").ok(), Some("exit"));
        for bad in [
            "stmt_buy_band",
            "stmt_mint_v1",
            "../stmt_rfq_v1",
            "stmt_rfq_vx",
            "rfq_v1",
        ] {
            assert!(statement_kind(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn hex_is_prefixed() {
        assert_eq!(hex(&[0, 171]), "0x00ab");
    }
}
