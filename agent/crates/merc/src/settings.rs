//! Settings from the environment.
//!
//! The binary is the only crate that reads environment variables. `Settings::from_lookup`
//! takes a lookup function, so tests pass a map. A missing variable gives one error that
//! lists every missing name. Error text never contains a value, so keys stay out of logs.
//!
//! Imports: `merc-graph` (config types), `merc-domain` (units), `sha2` (prompt hashes).
//! Exports: [`Settings`], [`LiveSettings`], [`IdentitySettings`], [`OperatorSettings`], [`long_zero`],
//! [`parse_ppm`].
//! Functions: [`Settings::from_lookup`], [`Settings::from_env`], [`OperatorSettings::from_lookup`],
//! [`OperatorSettings::from_env`], [`hash_prompts`].

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use merc_domain::{Amount, EvmAddress, Price, Prob, Token};
use merc_graph::{GraphConfig, Target, Topics};
use sha2::{Digest, Sha256};

/// One tinybar-scaled HBAR: 1e8.
const E8: u128 = 100_000_000;

/// What the live chain client needs.
#[derive(Clone)]
pub struct LiveSettings {
    /// `testnet` or `mainnet`.
    pub network: String,
    /// The agent account, `0.0.n`.
    pub operator: String,
    /// The agent's ECDSA key in hex. Never printed.
    pub key: String,
    /// The JSON-RPC relay.
    pub rpc_url: String,
    /// The mirror node REST URL.
    pub mirror_url: String,
}

impl std::fmt::Debug for LiveSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LiveSettings")
            .field("network", &self.network)
            .field("operator", &self.operator)
            .finish_non_exhaustive()
    }
}

/// What `merc identity` needs to publish the identity records. Every field is optional until a
/// publish step asks for it. Keys are never printed.
#[derive(Clone, Default)]
pub struct IdentitySettings {
    /// The ENS name, for example `merc.eth`.
    pub ens_name: String,
    /// The Sepolia JSON-RPC URL for ENS writes.
    pub ens_rpc_url: Option<String>,
    /// The ENS public resolver address of the name.
    pub ens_resolver: Option<String>,
    /// The key that signs ENS writes. Never printed.
    pub ens_key: Option<String>,
    /// The ERC-8004 identity registry address on Hedera.
    pub registry: Option<String>,
    /// The ERC-8004 agent id, once registered.
    pub agent_id: Option<u64>,
}

impl std::fmt::Debug for IdentitySettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentitySettings")
            .field("ens_name", &self.ens_name)
            .field("registry", &self.registry)
            .field("agent_id", &self.agent_id)
            .finish_non_exhaustive()
    }
}

/// Everything the binary needs to run.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The tick graph settings.
    pub graph: GraphConfig,
    /// Postgres URL.
    pub database_url: String,
    /// lean-checker base URL.
    pub lean_url: String,
    /// lean-checker timeout in seconds.
    pub lean_timeout_secs: u64,
    /// The prompts folder.
    pub prompts_dir: PathBuf,
    /// Seconds between ticks.
    pub tick_secs: u64,
    /// Seconds between heartbeats.
    pub heartbeat_secs: u64,
    /// Live chain settings. `None` when only `--demo` runs.
    pub live: Option<LiveSettings>,
    /// Address the RFQ desk (MCP and A2A) listens on.
    pub api_bind: String,
    /// Public URL and allowed hosts of the desk.
    pub api: merc_api::ApiConfig,
    /// How the read API charges (x402).
    pub pay: merc_api::PayConfig,
    /// The identity records (merc.eth, ERC-8004).
    pub identity: IdentitySettings,
}

/// The Hedera operator alone: what `merc topics` needs, before any topic exists.
#[derive(Clone)]
pub struct OperatorSettings {
    /// `testnet` or `mainnet`.
    pub network: String,
    /// The operator account, `0.0.n`. It pays the fees and is the submit key owner.
    pub account: String,
    /// The operator ECDSA key in hex. Never printed.
    pub key: String,
}

impl std::fmt::Debug for OperatorSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OperatorSettings")
            .field("network", &self.network)
            .field("account", &self.account)
            .finish_non_exhaustive()
    }
}

impl OperatorSettings {
    /// Operator settings from the process environment.
    ///
    /// # Errors
    /// Returns one error that names every missing or wrong variable.
    pub fn from_env() -> Result<Self> {
        Self::from_lookup(&|name| std::env::var(name).ok())
    }

    /// Operator settings from a lookup function.
    ///
    /// # Errors
    /// Returns one error that names every missing or wrong variable. It never holds a value.
    pub fn from_lookup(get: &dyn Fn(&str) -> Option<String>) -> Result<Self> {
        let mut r = Reader {
            get,
            problems: Vec::new(),
        };
        let network = r.opt("HEDERA_NETWORK", "testnet");
        if network != "testnet" && network != "mainnet" {
            r.problems
                .push("HEDERA_NETWORK is not testnet or mainnet".to_owned());
        }
        let account = r.req("HEDERA_AGENT_ACCOUNT_ID");
        let key = r.req("HEDERA_AGENT_PRIVATE_KEY");
        if !r.problems.is_empty() {
            bail!("bad configuration:\n  {}", r.problems.join("\n  "));
        }
        Ok(Self {
            network,
            account,
            key,
        })
    }
}

/// Reads variables and remembers the names that are missing or wrong.
struct Reader<'a> {
    get: &'a dyn Fn(&str) -> Option<String>,
    problems: Vec<String>,
}

impl Reader<'_> {
    /// A required variable. A missing one is recorded and gives an empty string.
    fn req(&mut self, name: &str) -> String {
        if let Some(v) = (self.get)(name).filter(|v| !v.trim().is_empty()) {
            v.trim().to_owned()
        } else {
            self.problems.push(format!("{name} is missing"));
            String::new()
        }
    }

    /// An optional variable with a default.
    fn opt(&mut self, name: &str, default: &str) -> String {
        (self.get)(name)
            .filter(|v| !v.trim().is_empty())
            .map_or_else(|| default.to_owned(), |v| v.trim().to_owned())
    }

    /// An optional variable without a default. An empty value or the `0x` placeholder of
    /// `.env.example` counts as not set.
    fn maybe(&mut self, name: &str) -> Option<String> {
        (self.get)(name)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty() && v != "0x")
    }

    /// A number, with a default.
    fn num<T: std::str::FromStr>(&mut self, name: &str, default: T) -> T {
        match (self.get)(name).filter(|v| !v.trim().is_empty()) {
            None => default,
            Some(v) => v.trim().parse().unwrap_or_else(|_| {
                self.problems.push(format!("{name} is not a number"));
                default
            }),
        }
    }

    /// A probability like `0.50`, with a default.
    fn prob(&mut self, name: &str, default: &str) -> Option<Prob> {
        let text = self.opt(name, default);
        let prob = parse_ppm(&text).and_then(|ppm| Prob::new(ppm).ok());
        if prob.is_none() {
            self.problems.push(format!("{name} is not a probability"));
        }
        prob
    }

    /// An EVM address.
    fn addr(&mut self, name: &str) -> Option<EvmAddress> {
        let text = self.req(name);
        let addr = EvmAddress::parse(&text).ok();
        if addr.is_none() && !text.is_empty() {
            self.problems.push(format!("{name} is not an EVM address"));
        }
        addr
    }
}

/// A decimal fraction to parts per million, without floats. `"0.50"` gives `500000`.
#[must_use]
pub fn parse_ppm(text: &str) -> Option<u32> {
    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
    if frac.len() > 6
        || !whole
            .chars()
            .chain(frac.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: u32 = whole.parse().ok()?;
    let frac: u32 = format!("{frac:0<6}").parse().ok()?;
    whole.checked_mul(1_000_000)?.checked_add(frac)
}

/// The EVM long-zero address of an HTS id `0.0.n`.
///
/// # Errors
/// Returns an error when `id` is not `shard.realm.num`.
pub fn long_zero(id: &str) -> Result<EvmAddress> {
    let num = id
        .rsplit('.')
        .next()
        .and_then(|n| n.parse::<u64>().ok())
        .filter(|_| id.split('.').count() == 3)
        .with_context(|| format!("bad entity id {id}"))?;
    EvmAddress::parse(&format!("0x{num:040x}")).map_err(|e| anyhow::anyhow!("{e}"))
}

/// The host (with the port, when the URL names one) of `url`, or `None` for text that is no URL.
fn url_host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let authority = authority.rsplit('@').next()?;
    (!authority.is_empty()).then(|| authority.to_owned())
}

/// SHA-256 of every prompt file, by path under `dir`. Goes into each card.
///
/// # Errors
/// Returns an error when a file cannot be read.
pub fn hash_prompts(dir: &Path) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for sub in ["steps", "decisions", "skills", "tools"] {
        let Ok(entries) = std::fs::read_dir(dir.join(sub)) else {
            continue;
        };
        for entry in entries {
            let path = entry?.path();
            if path.is_file() {
                let bytes = std::fs::read(&path)?;
                let name = format!(
                    "{sub}/{}",
                    path.file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default()
                );
                out.insert(name, hex(&Sha256::digest(bytes)));
            }
        }
    }
    Ok(out)
}

/// Lowercase hex.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, b| {
        let _ = write!(out, "{b:02x}");
        out
    })
}

impl Settings {
    /// Settings from the process environment (after `deploy/.env` is loaded).
    ///
    /// # Errors
    /// Returns one error that names every missing or wrong variable.
    pub fn from_env(demo: bool) -> Result<Self> {
        Self::from_lookup(demo, &|name| std::env::var(name).ok())
    }

    /// Settings from a lookup function. `demo` needs only `DATABASE_URL`.
    ///
    /// # Errors
    /// Returns one error that names every missing or wrong variable.
    #[allow(clippy::too_many_lines)] // one flat list of variables
    pub fn from_lookup(demo: bool, get: &dyn Fn(&str) -> Option<String>) -> Result<Self> {
        let mut r = Reader {
            get,
            problems: Vec::new(),
        };
        let database_url = r.req("DATABASE_URL");
        let prompts_dir = PathBuf::from(r.opt("PROMPTS_DIR", "../prompts"));
        let lean_url = r.opt("LEAN_CHECKER_URL", "http://localhost:8090");
        let lean_timeout_secs = r.num("LEAN_TIMEOUT_SECS", 10_u64);
        let tick_secs = r.num("TICK_SECS", 45_u64);
        let heartbeat_secs = r.num("HEARTBEAT_SECS", 300_u64);
        for (name, secs) in [("TICK_SECS", tick_secs), ("HEARTBEAT_SECS", heartbeat_secs)] {
            if secs == 0 {
                r.problems.push(format!("{name} must be at least 1"));
            }
        }
        let api_bind = r.opt("API_BIND", "0.0.0.0:8080");
        let public_url = r.opt("API_PUBLIC_URL", "http://localhost:8080");
        let mut allowed_hosts: Vec<String> = r
            .opt("API_ALLOWED_HOSTS", "localhost,127.0.0.1,::1")
            .split(',')
            .map(|h| h.trim().to_owned())
            .filter(|h| !h.is_empty())
            .collect();
        // The public host is always allowed, so a deployment that sets only API_PUBLIC_URL works.
        if let Some(host) = url_host(&public_url)
            && !allowed_hosts.contains(&host)
        {
            allowed_hosts.push(host);
        }
        let api = merc_api::ApiConfig {
            public_url,
            allowed_hosts,
            ..merc_api::ApiConfig::default()
        };
        if api.allowed_hosts.is_empty() {
            r.problems
                .push("API_ALLOWED_HOSTS has no host name".to_owned());
        }

        let network_name = r.opt("X402_NETWORK", "base");
        let pay_network = network_name.parse().unwrap_or_else(|()| {
            r.problems
                .push("X402_NETWORK is not base or base-sepolia".to_owned());
            merc_api::PayNetwork::Base
        });
        // READ_API_PAY_TO is checked when the server starts, so `check-config` stays offline.
        let pay = merc_api::PayConfig {
            facilitator_url: r.opt("X402_FACILITATOR_URL", "https://x402.org/facilitator"),
            pay_to: r.opt("READ_API_PAY_TO", ""),
            price_usd: r.opt("READ_API_PRICE_USD", "0.01"),
            network: pay_network,
        };
        let agent_id = r.maybe("ERC8004_AGENT_ID").and_then(|v| {
            v.parse::<u64>().ok().or_else(|| {
                r.problems
                    .push("ERC8004_AGENT_ID is not a number".to_owned());
                None
            })
        });
        let identity = IdentitySettings {
            ens_name: r.opt("ENS_NAME", "merc.eth"),
            ens_rpc_url: r.maybe("SEPOLIA_RPC_URL"),
            ens_resolver: r.maybe("ENS_RESOLVER"),
            ens_key: r.maybe("ENS_AGENT_PRIVATE_KEY"),
            registry: r.maybe("ERC8004_IDENTITY_REGISTRY"),
            agent_id,
        };

        let (graph, live) = if demo {
            (crate::demo::graph_config(), None)
        } else {
            let network = r.opt("HEDERA_NETWORK", "testnet");
            if network != "testnet" && network != "mainnet" {
                r.problems
                    .push("HEDERA_NETWORK is not testnet or mainnet".to_owned());
            }
            let chain_id = if network == "mainnet" { 295 } else { 296 };
            let live = LiveSettings {
                network,
                operator: r.req("HEDERA_AGENT_ACCOUNT_ID"),
                key: r.req("HEDERA_AGENT_PRIVATE_KEY"),
                rpc_url: r.req("HEDERA_JSON_RPC_URL"),
                mirror_url: r.req("HEDERA_MIRROR_REST_URL"),
            };
            let vault = r.addr("VAULT_ADDRESS");
            let token_id = r.req("HBARX_TOKEN_ID");
            let pool = r.req("SAUCERSWAP_V2_POOL_HBARX_WHBAR");
            let topics = Topics {
                decisions: r.req("HCS_TOPIC_DECISIONS"),
                judgments: r.req("HCS_TOPIC_JUDGMENTS"),
                ledger: r.req("HCS_TOPIC_LEDGER"),
                playbook: r.req("HCS_TOPIC_PLAYBOOK"),
                ops: r.req("HCS_TOPIC_OPS"),
            };
            let evm = long_zero(&token_id).ok();
            if evm.is_none() && !token_id.is_empty() {
                r.problems.push("HBARX_TOKEN_ID is not 0.0.n".to_owned());
            }
            let triage_threshold = r.prob("TRIAGE_THRESHOLD", "0.50");
            let second_look_band = r.prob("SECOND_LOOK_BAND", "0.15");
            let triage_gap_bps = r.num("TRIAGE_GAP_BPS", 30);
            let second_look_max = r.num("SECOND_LOOK_MAX", 1);
            let judge_horizon_h = r.num("JUDGE_HORIZON_HOURS", 30);
            let prove_max_attempts = r.num("PROVE_MAX_ATTEMPTS", 3);
            let gate_loss_bps = r.num("GATE_LOSS_BPS", 500);
            let swap_window = r.num("SWAP_WINDOW", 20);
            let margin: u128 = r.num("MARGIN_M_E8", 1_000_000);
            let inventory_nav_bps = r.num("LIMIT_INVENTORY_NAV_BPS", 3000);
            let daily_loss_bps = r.num("LIMIT_DAILY_LOSS_BPS", 200);
            let above: u128 = r.num("LIMIT_GUARDIAN_ABOVE_HBAR", 50_000);
            let rfq_max_rounds = r.num("RFQ_MAX_ROUNDS", 4);
            let rfq_quote_ttl_secs = r.num("RFQ_QUOTE_TTL_SECS", 60);
            let rfq_session_ttl_secs = r.num("RFQ_SESSION_TTL_SECS", 600);
            let rfq_daily_cap: u128 = r.num("RFQ_DAILY_CAP_TOKENS", 500_000);
            if !r.problems.is_empty() {
                bail!("bad configuration:\n  {}", r.problems.join("\n  "));
            }
            let (Some(vault), Some(evm), Some(triage_threshold), Some(second_look_band)) =
                (vault, evm, triage_threshold, second_look_band)
            else {
                bail!("bad configuration");
            };
            let target = Target {
                token: Token::Hbarx,
                evm,
                token_id,
                pool,
                contracts: Vec::new(),
            };
            let mut graph = GraphConfig::new(vec![target], topics, vault, chain_id);
            graph.triage_threshold = triage_threshold;
            graph.second_look_band = second_look_band;
            graph.triage_gap_bps = triage_gap_bps;
            graph.second_look_max = second_look_max;
            graph.judge_horizon_h = judge_horizon_h;
            graph.prove_max_attempts = prove_max_attempts;
            graph.gate_loss_bps = gate_loss_bps;
            graph.swap_window = swap_window;
            graph.margin = Price::new(margin);
            graph.limits.inventory_nav_bps = inventory_nav_bps;
            graph.limits.daily_loss_bps = daily_loss_bps;
            graph.limits.guardian_above = Amount::new(above.saturating_mul(E8));
            graph.rfq.max_rounds = rfq_max_rounds;
            graph.rfq.quote_ttl_secs = rfq_quote_ttl_secs;
            graph.rfq.session_ttl_secs = rfq_session_ttl_secs;
            graph.rfq.daily_cap = Amount::new(rfq_daily_cap.saturating_mul(E8));
            (graph, Some(live))
        };

        if !r.problems.is_empty() {
            bail!("bad configuration:\n  {}", r.problems.join("\n  "));
        }
        let mut graph = graph;
        graph.prompt_hashes = hash_prompts(&prompts_dir)
            .with_context(|| format!("cannot read prompts in {}", prompts_dir.display()))?;
        Ok(Self {
            graph,
            database_url,
            lean_url,
            lean_timeout_secs,
            prompts_dir,
            tick_secs,
            heartbeat_secs,
            live,
            api_bind,
            api,
            pay,
            identity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ppm_parses_decimals_without_floats() {
        assert_eq!(parse_ppm("0.50"), Some(500_000));
        assert_eq!(parse_ppm("0.15"), Some(150_000));
        assert_eq!(parse_ppm("1"), Some(1_000_000));
        assert_eq!(parse_ppm("0.0000001"), None);
        assert_eq!(parse_ppm("x"), None);
    }

    #[test]
    fn pay_and_identity_have_defaults_and_report_bad_values() {
        let prompts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../prompts");
        let lookup = |extra: &'static [(&'static str, &'static str)]| {
            Settings::from_lookup(true, &move |name| match name {
                "DATABASE_URL" => Some("postgres://x".to_owned()),
                "PROMPTS_DIR" => Some(prompts.to_owned()),
                other => extra
                    .iter()
                    .find(|(k, _)| *k == other)
                    .map(|(_, v)| (*v).to_owned()),
            })
        };
        let s = lookup(&[]).unwrap();
        assert_eq!(s.pay.price_usd, "0.01");
        assert_eq!(s.pay.network, merc_api::PayNetwork::Base);
        assert_eq!(s.identity.ens_name, "merc.eth");
        assert_eq!(s.identity.agent_id, None);
        let bad = lookup(&[("X402_NETWORK", "ethereum"), ("ERC8004_AGENT_ID", "seven")])
            .unwrap_err()
            .to_string();
        assert!(
            bad.contains("X402_NETWORK") && bad.contains("ERC8004_AGENT_ID"),
            "{bad}"
        );
    }

    #[test]
    fn the_public_host_is_allowed_and_zero_intervals_are_refused() {
        let prompts = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../prompts");
        let lookup = |extra: &'static [(&'static str, &'static str)]| {
            Settings::from_lookup(true, &move |name| match name {
                "DATABASE_URL" => Some("postgres://x".to_owned()),
                "PROMPTS_DIR" => Some(prompts.to_owned()),
                other => extra
                    .iter()
                    .find(|(k, _)| *k == other)
                    .map(|(_, v)| (*v).to_owned()),
            })
        };
        let s = lookup(&[("API_PUBLIC_URL", "https://merc.example/base")]).unwrap();
        assert!(s.api.allowed_hosts.contains(&"merc.example".to_owned()));
        assert!(s.api.allowed_hosts.contains(&"::1".to_owned()));
        let bad = lookup(&[("TICK_SECS", "0"), ("HEARTBEAT_SECS", "0")])
            .unwrap_err()
            .to_string();
        assert!(
            bad.contains("TICK_SECS") && bad.contains("HEARTBEAT_SECS"),
            "{bad}"
        );
    }

    #[test]
    fn hts_id_maps_to_long_zero_address() {
        let a = long_zero("0.0.834116").unwrap();
        assert_eq!(a.to_string(), "0x00000000000000000000000000000000000cba44");
        assert!(long_zero("834116").is_err());
    }

    #[test]
    fn operator_settings_default_to_testnet_and_name_every_problem() {
        let lookup = |pairs: &'static [(&'static str, &'static str)]| {
            OperatorSettings::from_lookup(&move |name| {
                pairs
                    .iter()
                    .find(|(k, _)| *k == name)
                    .map(|(_, v)| (*v).to_owned())
            })
        };
        let ok = lookup(&[
            ("HEDERA_AGENT_ACCOUNT_ID", "0.0.1234"),
            ("HEDERA_AGENT_PRIVATE_KEY", "0xkey"),
        ])
        .unwrap();
        assert_eq!(ok.network, "testnet");
        assert_eq!(ok.account, "0.0.1234");
        let missing = lookup(&[]).unwrap_err().to_string();
        assert!(
            missing.contains("HEDERA_AGENT_ACCOUNT_ID")
                && missing.contains("HEDERA_AGENT_PRIVATE_KEY"),
            "{missing}"
        );
        let bad = lookup(&[
            ("HEDERA_NETWORK", "previewnet"),
            ("HEDERA_AGENT_ACCOUNT_ID", "0.0.1"),
            ("HEDERA_AGENT_PRIVATE_KEY", "0xsecret"),
        ])
        .unwrap_err()
        .to_string();
        assert!(
            bad.contains("HEDERA_NETWORK") && !bad.contains("secret"),
            "{bad}"
        );
    }
}
