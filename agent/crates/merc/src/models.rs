//! The real model clients: settings from the environment and the wiring of the clients.
//!
//! Only the binary reads environment variables. [`ModelSettings::from_lookup`] reads the `LLM_*`,
//! `DECISION_*`, `CF_GATEWAY_ID`, `EMBEDDING_*`, `X402_*`, `BUDGET_*` and `MODE_*` variables and lists every
//! missing or wrong name in one error. No error or debug text contains the Base key.
//! [`build`] makes the paying client, the three model clients and the budget tracker, and loads
//! the prompts.
//!
//! Imports: `merc-models` (clients, budget, x402, prompts).
//! Exports: [`ModelSettings`], [`Models`].
//! Functions: [`ModelSettings::from_lookup`], [`ModelSettings::from_env`], [`build`].

use std::path::Path;
use std::sync::Arc;

use anyhow::{Result, bail};
use merc_models::{
    BudgetConfig, BudgetTracker, CloudflareEmbedder, CloudflareLlm, Gateway, JevClient, JevConfig,
    LlmConfig, PayerConfig, PaymentLog, PromptStore, X402Payer, parse_usd_micros,
};

/// Settings of the model clients, the payer and the budget.
#[derive(Clone)]
pub struct ModelSettings {
    llm_base_url: String,
    llm_api_key: Option<String>,
    llm: LlmConfig,
    decision_base_url: String,
    decision_api_key: Option<String>,
    decision_gateway_id: Option<String>,
    decision: JevConfig,
    embedding_model: String,
    embedding_dim: usize,
    x402_key: String,
    payer: PayerConfig,
    budget: BudgetConfig,
}

impl std::fmt::Debug for ModelSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelSettings")
            .field("llm", &self.llm)
            .field("decision", &self.decision)
            .field("payer", &self.payer)
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

/// Reads variables and remembers the names that are missing or wrong.
struct Reader<'a> {
    get: &'a dyn Fn(&str) -> Option<String>,
    problems: Vec<String>,
}

impl Reader<'_> {
    fn raw(&self, name: &str) -> Option<String> {
        (self.get)(name)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    }

    fn req(&mut self, name: &str) -> String {
        self.raw(name).unwrap_or_else(|| {
            self.problems.push(format!("{name} is missing"));
            String::new()
        })
    }

    fn opt(&self, name: &str, default: &str) -> String {
        self.raw(name).unwrap_or_else(|| default.to_owned())
    }

    fn num<T: std::str::FromStr>(&mut self, name: &str, default: T) -> T {
        match self.raw(name) {
            None => default,
            Some(v) => v.parse().unwrap_or_else(|_| {
                self.problems.push(format!("{name} is not a number"));
                default
            }),
        }
    }

    /// A USD amount like `0.05`, in micro-USD.
    fn usd(&mut self, name: &str, default: &str) -> u64 {
        let text = self.opt(name, default);
        parse_usd_micros(&text).unwrap_or_else(|_| {
            self.problems.push(format!("{name} is not a USD amount"));
            0
        })
    }
}

impl ModelSettings {
    /// Settings from the process environment.
    ///
    /// # Errors
    /// One error naming every missing or wrong variable.
    pub fn from_env(horizon_hours: u32) -> Result<Self> {
        Self::from_lookup(horizon_hours, &|name| std::env::var(name).ok())
    }

    /// Settings from a lookup function. `horizon_hours` is `JUDGE_HORIZON_HOURS`.
    ///
    /// # Errors
    /// One error naming every missing or wrong variable.
    pub fn from_lookup(horizon_hours: u32, get: &dyn Fn(&str) -> Option<String>) -> Result<Self> {
        let mut r = Reader {
            get,
            problems: Vec::new(),
        };
        let llm_base_url = r.req("LLM_BASE_URL");
        let llm_api_key = r.raw("LLM_API_KEY");
        let llm = LlmConfig {
            strong_model: r.req("LLM_STRONG_MODEL"),
            cheap_model: r.req("LLM_CHEAP_MODEL"),
            max_tool_rounds: r.num("LLM_MAX_TOOL_ROUNDS", 12),
            max_tokens: r.num("LLM_MAX_TOKENS", 4096),
            horizon_hours,
        };
        let decision_base_url = r.req("DECISION_BASE_URL");
        // The Cloudflare REST API takes the same Workers AI token as the LLM by default.
        let decision_api_key = r.raw("DECISION_API_KEY").or_else(|| llm_api_key.clone());
        let decision_gateway_id = r.raw("CF_GATEWAY_ID");
        let decision_api = r.opt("DECISION_API", "cloudflare");
        if decision_api != "cloudflare" && decision_api != "typesafe" {
            r.problems
                .push("DECISION_API is not cloudflare or typesafe".to_owned());
        }
        let decision = JevConfig {
            model: r.req("DECISION_MODEL"),
            path: r.opt("DECISION_PATH", "/ai/run"),
            horizon_hours,
            wrap_input: decision_api == "cloudflare",
        };
        let embedding_model = r.req("EMBEDDING_MODEL");
        let embedding_dim = r.num("EMBEDDING_DIM", 1024_usize);
        let x402_key = r.req("X402_PAYER_PRIVATE_KEY");
        let network = r.opt("X402_NETWORK", "base");
        let cap = r.usd("X402_MAX_USD_PER_CALL", "0.05");
        let mut payer = PayerConfig::for_network(&network, cap).unwrap_or_else(|e| {
            r.problems.push(e.to_string());
            PayerConfig {
                max_micros_per_call: 0,
                asset: String::new(),
                networks: Vec::new(),
                timeout_secs: merc_models::DEFAULT_TIMEOUT_SECS,
            }
        });
        payer.timeout_secs = r.num("MODEL_HTTP_TIMEOUT_SECS", merc_models::DEFAULT_TIMEOUT_SECS);
        let budget = BudgetConfig {
            max_micros_day: r.usd("BUDGET_MAX_USD_DAY", "5.00"),
            floor_micros_day: r.usd("BUDGET_FLOOR_USD_DAY", "0.50"),
            alpha_bps: r.num("BUDGET_ALPHA_BPS", 2_000_u32),
            frugal_below_micros: r.usd("MODE_FRUGAL_BELOW_USD", "2.00"),
            survival_below_micros: r.usd("MODE_SURVIVAL_BELOW_USD", "0.25"),
        };
        if !r.problems.is_empty() {
            bail!("bad configuration:\n  {}", r.problems.join("\n  "));
        }
        Ok(Self {
            llm_base_url,
            llm_api_key,
            llm,
            decision_base_url,
            decision_api_key,
            decision_gateway_id,
            decision,
            embedding_model,
            embedding_dim,
            x402_key,
            payer,
            budget,
        })
    }
}

/// The wired model side of the agent.
pub struct Models {
    /// Investigate, Second look and Plan.
    pub llm: CloudflareLlm,
    /// Triage and Judge.
    pub decision: JevClient,
    /// Embeddings.
    pub embedder: CloudflareEmbedder,
    /// Today's spending, shared with the graph.
    pub budget: Arc<BudgetTracker>,
    /// Payments waiting to be stored.
    pub payments: Arc<PaymentLog>,
    /// The live prompts (reloaded on `SIGHUP`).
    pub prompts: Arc<PromptStore>,
    /// The Base address that pays, for the operator to top up.
    pub payer_address: String,
}

/// Builds the paying client, the model clients and the budget tracker, and loads the prompts
/// from `prompts_dir`.
///
/// # Errors
/// An error for a bad Base key or a prompt file that does not load.
pub fn build(settings: &ModelSettings, prompts_dir: &Path) -> Result<Models> {
    let budget = Arc::new(BudgetTracker::new(settings.budget));
    let payments = Arc::new(PaymentLog::default());
    let payer = X402Payer::new(
        &settings.x402_key,
        settings.payer.clone(),
        Arc::clone(&payments),
        Arc::clone(&budget),
    )?;
    let prompts =
        Arc::new(PromptStore::load(prompts_dir).map_err(|e| {
            anyhow::anyhow!("cannot load prompts in {}: {e}", prompts_dir.display())
        })?);
    let llm_gateway = Gateway::new(
        payer.client().clone(),
        &settings.llm_base_url,
        settings.llm_api_key.clone(),
    );
    let mut decision_gateway = Gateway::new(
        payer.client().clone(),
        &settings.decision_base_url,
        settings.decision_api_key.clone(),
    );
    if let Some(id) = &settings.decision_gateway_id {
        decision_gateway = decision_gateway.with_header("cf-aig-gateway-id", id);
    }
    Ok(Models {
        llm: CloudflareLlm::new(
            llm_gateway.clone(),
            settings.llm.clone(),
            Arc::clone(&prompts),
            Arc::clone(&budget),
        ),
        decision: JevClient::new(
            decision_gateway,
            settings.decision.clone(),
            Arc::clone(&prompts),
            Arc::clone(&budget),
        ),
        embedder: CloudflareEmbedder::new(
            llm_gateway,
            &settings.embedding_model,
            settings.embedding_dim,
            Arc::clone(&budget),
        ),
        budget,
        payments,
        prompts,
        payer_address: payer.address().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    const KEY: &str = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80";

    fn lookup(extra: &[(&str, &str)]) -> BTreeMap<String, String> {
        let mut env: BTreeMap<String, String> = [
            ("LLM_BASE_URL", "http://gateway/compat"),
            ("LLM_STRONG_MODEL", "strong"),
            ("LLM_CHEAP_MODEL", "cheap"),
            ("DECISION_BASE_URL", "http://gateway"),
            ("DECISION_MODEL", "typesafe/jev"),
            ("EMBEDDING_MODEL", "bge-m3"),
            ("X402_PAYER_PRIVATE_KEY", KEY),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
        for (k, v) in extra {
            env.insert((*k).to_owned(), (*v).to_owned());
        }
        env
    }

    #[test]
    fn defaults_match_the_env_example() {
        let env = lookup(&[]);
        let s = ModelSettings::from_lookup(30, &|n| env.get(n).cloned()).unwrap();
        assert_eq!(s.llm.max_tool_rounds, 12);
        assert_eq!(s.llm.max_tokens, 4096);
        assert_eq!(s.payer.timeout_secs, 120);
        assert_eq!(s.decision.path, "/ai/run");
        assert!(s.decision.wrap_input);
        assert_eq!(s.embedding_dim, 1024);
        assert_eq!(s.payer.max_micros_per_call, 50_000);
        assert_eq!(s.budget.max_micros_day, 5_000_000);
        assert_eq!(s.budget.floor_micros_day, 500_000);
        assert_eq!(s.budget.frugal_below_micros, 2_000_000);
        assert_eq!(s.budget.survival_below_micros, 250_000);
    }

    #[test]
    fn every_missing_name_is_listed_and_the_key_stays_out() {
        let env = lookup(&[("X402_NETWORK", "mainnet"), ("BUDGET_ALPHA_BPS", "x")]);
        let mut env = env;
        env.remove("LLM_BASE_URL");
        env.remove("DECISION_MODEL");
        let err = ModelSettings::from_lookup(30, &|n| env.get(n).cloned()).unwrap_err();
        let text = format!("{err}");
        for name in [
            "LLM_BASE_URL is missing",
            "DECISION_MODEL is missing",
            "X402_NETWORK",
            "BUDGET_ALPHA_BPS",
        ] {
            assert!(text.contains(name), "{text}");
        }
        assert!(!text.contains(KEY));
        let ok = lookup(&[]);
        let s = ModelSettings::from_lookup(30, &|n| ok.get(n).cloned()).unwrap();
        assert!(!format!("{s:?}").contains(KEY));
    }

    #[test]
    fn decision_api_picks_the_body_and_refuses_unknown_values() {
        let env = lookup(&[("DECISION_API", "typesafe")]);
        let s = ModelSettings::from_lookup(30, &|n| env.get(n).cloned()).unwrap();
        assert!(!s.decision.wrap_input);
        let env = lookup(&[("DECISION_API", "ollama")]);
        let err = ModelSettings::from_lookup(30, &|n| env.get(n).cloned()).unwrap_err();
        assert!(format!("{err}").contains("DECISION_API"), "{err}");
    }

    #[test]
    fn the_decision_key_falls_back_to_the_llm_key_and_stays_hidden() {
        let env = lookup(&[("LLM_API_KEY", "llm-token"), ("CF_GATEWAY_ID", "merc")]);
        let s = ModelSettings::from_lookup(30, &|n| env.get(n).cloned()).unwrap();
        assert_eq!(s.decision_api_key.as_deref(), Some("llm-token"));
        assert_eq!(s.decision_gateway_id.as_deref(), Some("merc"));
        let env = lookup(&[
            ("LLM_API_KEY", "llm-token"),
            ("DECISION_API_KEY", "jev-token"),
        ]);
        let s = ModelSettings::from_lookup(30, &|n| env.get(n).cloned()).unwrap();
        assert_eq!(s.decision_api_key.as_deref(), Some("jev-token"));
        let text = format!("{s:?}");
        assert!(
            !text.contains("jev-token") && !text.contains("llm-token"),
            "{text}"
        );
    }
}
