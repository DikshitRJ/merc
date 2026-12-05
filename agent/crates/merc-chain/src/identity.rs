//! Identity records of Merc: the ERC-8004 registration file, the merc.eth text records, the
//! HCS-11 profile and the HCS-14 UAID (docs/INTERFACES.md §5).
//!
//! The builders are pure functions of an [`Identity`], so tests need no network. [`IdentityClient`]
//! sends the two on-chain writes: the ENS records on Sepolia and the ERC-8004 registration on
//! Hedera. Both need a funded key, so only the human runs them (`merc identity publish`).
//!
//! Imports: `alloy` (`sol!`, provider, keccak), `erc8004` (registry client), `sha2`, `serde_json`,
//! `merc-domain` units.
//! Exports: [`Identity`], [`registration_file`], [`ens_records`], [`ens_stats`], [`uaid`],
//! [`hcs11_profile`], [`namehash`], [`ens_multicall`], [`IdentityClient`].
//! Functions: the builders above, `base58`, `fmt_e8`.

use std::collections::BTreeMap;

use alloy::primitives::{Address, B256, keccak256};
use alloy::providers::Provider;
use alloy::sol;
use alloy::sol_types::SolCall;
use erc8004::{Deployment, Erc8004};
use merc_domain::{Amount, EvmAddress, Price};
use serde_json::{Value, json};
use sha2::{Digest, Sha384};

use crate::ChainError;
use crate::net::{Timeouts, within};
use crate::types::TxRef;

sol! {
    /// The ENS public resolver calls Merc uses.
    #[allow(missing_docs)]
    #[sol(rpc)]
    interface IPublicResolver {
        function setText(bytes32 node, string key, string value) external;
        function multicall(bytes[] data) external returns (bytes[] results);
    }
}

/// What Merc says about itself. The `merc` binary builds it from its settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// Display name.
    pub name: String,
    /// One-sentence description.
    pub description: String,
    /// ENS name, for example `merc.eth`.
    pub ens_name: String,
    /// Public base URL of the endpoints.
    pub public_url: String,
    /// The vault address.
    pub vault: EvmAddress,
    /// Hedera chain id: 295 mainnet, 296 testnet.
    pub chain_id: u64,
    /// HCS topics as (label, topic id).
    pub topics: Vec<(String, String)>,
    /// The agent account EVM address.
    pub agent_address: EvmAddress,
    /// The ERC-8004 identity registry as `eip155:<chain>:<address>`, once known.
    pub registry: Option<String>,
    /// The ERC-8004 agent id, once registered.
    pub agent_id: Option<u64>,
    /// Software version.
    pub version: String,
}

impl Identity {
    /// The host name of the public URL: no scheme, user info, port, path, query or fragment.
    fn host(&self) -> &str {
        let rest = self
            .public_url
            .split_once("://")
            .map_or(self.public_url.as_str(), |(_, rest)| rest);
        let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
        let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
        if host.starts_with('[') {
            // An IPv6 literal keeps its brackets and drops the port.
            return host.find(']').map_or(host, |end| &host[..=end]);
        }
        host.split(':').next().unwrap_or(host)
    }

    /// The public URL without a trailing slash.
    fn base(&self) -> &str {
        self.public_url.trim_end_matches('/')
    }

    /// The topics as a JSON object.
    fn topics_json(&self) -> Value {
        Value::Object(
            self.topics
                .iter()
                .map(|(label, id)| (label.clone(), Value::String(id.clone())))
                .collect(),
        )
    }
}

/// The ERC-8004 registration file served at `/.well-known/agent-registration.json`.
///
/// The `registrations` list is empty until the agent is registered.
#[must_use]
pub fn registration_file(id: &Identity) -> Value {
    let base = id.base();
    let registrations: Vec<Value> = match (&id.registry, id.agent_id) {
        (Some(registry), Some(agent_id)) => {
            vec![json!({"agentId": agent_id, "agentRegistry": registry})]
        }
        _ => Vec::new(),
    };
    json!({
        "type": "https://eips.ethereum.org/EIPS/eip-8004#registration-v1",
        "name": id.name,
        "description": id.description,
        "services": [
            {"name": "MCP", "endpoint": format!("{base}/mcp"), "version": "2025-06-18"},
            {"name": "A2A", "endpoint": format!("{base}/.well-known/agent-card.json"), "version": "0.3.0"},
            {"name": "UCP", "endpoint": format!("{base}/.well-known/ucp"), "version": "1"},
            {"name": "ENS", "endpoint": id.ens_name, "version": "v1"}
        ],
        "x402Support": true,
        "active": true,
        "registrations": registrations,
        "supportedTrust": ["reputation", "crypto-economic"],
        "vault": {"chainId": id.chain_id, "address": id.vault.as_str()},
        "hcsTopics": id.topics_json(),
        "uaid": uaid(id),
    })
}

/// The merc.eth text records that change rarely (docs/INTERFACES.md §5).
#[must_use]
pub fn ens_records(id: &Identity) -> BTreeMap<String, String> {
    let base = id.base();
    let mut records = BTreeMap::new();
    let topics: Vec<String> = id.topics.iter().map(|(l, t)| format!("{l}={t}")).collect();
    records.insert(
        "agent-context".to_owned(),
        format!(
            "{} Vault {} on chain {}. HCS topics: {}. Risk: the vault trades staked HBAR tokens; depositors can lose value.",
            id.description,
            id.vault.as_str(),
            id.chain_id,
            topics.join(", ")
        ),
    );
    records.insert("agent-endpoint[mcp]".to_owned(), format!("{base}/mcp"));
    records.insert("agent-endpoint[a2a]".to_owned(), format!("{base}/a2a"));
    if let (Some(registry), Some(agent_id)) = (&id.registry, id.agent_id) {
        records.insert(
            "agent-registration".to_owned(),
            format!("{registry}:{agent_id}"),
        );
    }
    records.insert(
        format!("accounts[{}]", id.chain_id),
        id.agent_address.as_str().to_owned(),
    );
    records.insert("payment-preference".to_owned(), "HBAR".to_owned());
    records
}

/// The stats records that the daily settle refreshes (`merc.nav`, `merc.sharePrice`, ...).
///
/// `brier_ppm` is the Brier score in parts per million, if there is one.
#[must_use]
pub fn ens_stats(
    nav: Amount,
    share_price: Price,
    brier_ppm: Option<u32>,
    status: &str,
) -> BTreeMap<String, String> {
    let mut records = BTreeMap::new();
    records.insert("merc.nav".to_owned(), nav.get().to_string());
    records.insert("merc.sharePrice".to_owned(), fmt_e8(share_price.get()));
    if let Some(ppm) = brier_ppm {
        records.insert(
            "merc.brier".to_owned(),
            format!("{}.{:06}", ppm / 1_000_000, ppm % 1_000_000),
        );
    }
    records.insert("merc.status".to_owned(), status.to_owned());
    records
}

/// A 1e8-scaled integer as a decimal string, for example `110000000` gives `1.10000000`.
fn fmt_e8(value: u128) -> String {
    format!("{}.{:08}", value / 100_000_000, value % 100_000_000)
}

/// Base58 (Bitcoin alphabet) of `bytes`.
fn base58(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
    let zeros = bytes.iter().take_while(|b| **b == 0).count();
    let mut digits: Vec<u8> = Vec::new();
    for &byte in bytes {
        let mut carry = u32::from(byte);
        for digit in &mut digits {
            carry = carry.saturating_add(u32::from(*digit).saturating_mul(256));
            *digit = u8::try_from(carry % 58).unwrap_or(0);
            carry /= 58;
        }
        while carry > 0 {
            digits.push(u8::try_from(carry % 58).unwrap_or(0));
            carry /= 58;
        }
    }
    let mut out = String::new();
    out.extend(std::iter::repeat_n('1', zeros));
    for digit in digits.iter().rev() {
        out.push(char::from(
            ALPHABET.get(usize::from(*digit)).copied().unwrap_or(b'1'),
        ));
    }
    out
}

/// The HCS-14 universal agent id of Merc.
///
/// The id is the base58 SHA-384 of the canonical JSON (sorted keys) of the registry, name,
/// version, protocol and native id. The same identity always gives the same UAID.
#[must_use]
pub fn uaid(id: &Identity) -> String {
    let canonical = json!({
        "name": id.name,
        "nativeId": id.ens_name,
        "protocol": "a2a",
        "registry": "erc8004",
        "version": id.version,
    });
    let digest = Sha384::digest(canonical.to_string().as_bytes());
    // Token id 0 is a valid ERC-8004 id, so an agent that is not registered has no `uid`.
    let uid = id
        .agent_id
        .map_or_else(String::new, |n| format!("uid={n};"));
    format!(
        "uaid:aid:{};{uid}registry=erc8004;proto=a2a;nativeId={};domain={}",
        base58(digest.as_slice()),
        id.ens_name,
        id.host()
    )
}

/// The HCS-11 AI agent profile (docs/INTERFACES.md §5).
#[must_use]
pub fn hcs11_profile(id: &Identity) -> Value {
    let base = id.base();
    json!({
        "version": "1.0",
        "type": 1,
        "display_name": id.name,
        "alias": id.ens_name,
        "bio": id.description,
        "uaid": uaid(id),
        "properties": {
            "nativeId": id.ens_name,
            "endpoints": {"mcp": format!("{base}/mcp"), "a2a": format!("{base}/a2a"), "ucp": format!("{base}/.well-known/ucp")},
            "vault": id.vault.as_str(),
            "topics": id.topics_json(),
        },
        "aiAgent": {
            "type": 0,
            "capabilities": [4, 6],
            "model": "merc",
            "creator": id.name,
        },
    })
}

/// The ENS namehash of `name` (EIP-137).
#[must_use]
pub fn namehash(name: &str) -> B256 {
    let mut node = B256::ZERO;
    if name.is_empty() {
        return node;
    }
    for label in name.rsplit('.') {
        let mut buf = [0u8; 64];
        buf[..32].copy_from_slice(node.as_slice());
        buf[32..].copy_from_slice(keccak256(label.as_bytes()).as_slice());
        node = keccak256(buf);
    }
    node
}

/// The `multicall` call data that sets every record of `name` in one transaction.
#[must_use]
pub fn ens_multicall(name: &str, records: &BTreeMap<String, String>) -> Vec<u8> {
    let node = namehash(name);
    let data = records
        .iter()
        .map(|(key, value)| {
            IPublicResolver::setTextCall {
                node,
                key: key.clone(),
                value: value.clone(),
            }
            .abi_encode()
            .into()
        })
        .collect();
    IPublicResolver::multicallCall { data }.abi_encode()
}

/// Sends the identity writes with an alloy provider that holds the signing wallet.
///
/// Every call has a timeout. A send never retries.
#[derive(Debug, Clone)]
pub struct IdentityClient<P> {
    provider: P,
    timeouts: Timeouts,
}

impl<P: Provider + Clone> IdentityClient<P> {
    /// A client over `provider`. Use the Sepolia provider for ENS and the Hedera provider for
    /// the registry.
    pub fn new(provider: P) -> Self {
        Self {
            provider,
            timeouts: Timeouts::default(),
        }
    }

    /// Sets the text records of `name` through `resolver` in one `multicall` transaction.
    ///
    /// # Errors
    /// Returns [`ChainError::InvalidInput`] for a bad resolver address, and [`ChainError::Rpc`]
    /// or [`ChainError::Reverted`] when the transaction fails.
    pub async fn set_ens_records(
        &self,
        resolver: &EvmAddress,
        name: &str,
        records: &BTreeMap<String, String>,
    ) -> Result<TxRef, ChainError> {
        let resolver: Address = resolver
            .as_str()
            .parse()
            .map_err(|_| ChainError::InvalidInput("resolver address"))?;
        let contract = IPublicResolver::new(resolver, &self.provider);
        let data = records
            .iter()
            .map(|(key, value)| {
                IPublicResolver::setTextCall {
                    node: namehash(name),
                    key: key.clone(),
                    value: value.clone(),
                }
                .abi_encode()
                .into()
            })
            .collect();
        let pending = within(self.timeouts.send, async {
            contract
                .multicall(data)
                .send()
                .await
                .map_err(|e| ChainError::Rpc(e.to_string()))
        })
        .await?;
        let receipt = within(self.timeouts.confirm, async {
            pending
                .get_receipt()
                .await
                .map_err(|e| ChainError::Rpc(e.to_string()))
        })
        .await?;
        let tx = format!("{:#x}", receipt.transaction_hash);
        if !receipt.status() {
            return Err(ChainError::Reverted {
                tx,
                reason: "status 0".into(),
            });
        }
        Ok(TxRef { tx_id: tx })
    }

    /// Registers the agent in the ERC-8004 identity registry and returns the agent id.
    ///
    /// `agent_uri` points to the registration file.
    ///
    /// # Errors
    /// Returns [`ChainError::InvalidInput`] for a bad registry address and [`ChainError::Rpc`]
    /// when the registration fails.
    pub async fn register_agent(
        &self,
        registry: &EvmAddress,
        chain_id: u64,
        agent_uri: &str,
    ) -> Result<(TxRef, u64), ChainError> {
        let identity_registry: Address = registry
            .as_str()
            .parse()
            .map_err(|_| ChainError::InvalidInput("registry address"))?;
        let deployment = Deployment {
            id: "merc",
            name: "Merc registry",
            chain_id,
            testnet: chain_id != 295,
            identity_registry,
            reputation_registry: Address::ZERO,
            validation_registry: Address::ZERO,
        };
        let erc = Erc8004::new(self.provider.clone(), deployment);
        let outcome = within(self.timeouts.confirm, async {
            erc.identity()
                .register_agent(agent_uri, &[])
                .await
                .map_err(|e| ChainError::Rpc(e.to_string()))
        })
        .await?;
        let agent_id = u64::try_from(outcome.value)
            .map_err(|_| ChainError::Decode("agent id does not fit in u64".into()))?;
        Ok((
            TxRef {
                tx_id: format!("{:#x}", outcome.tx_hash),
            },
            agent_id,
        ))
    }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::hex;

    use super::*;

    fn sample() -> Identity {
        Identity {
            name: "Merc".to_owned(),
            description: "Merc buys staked HBAR tokens at a price it can prove is safe.".to_owned(),
            ens_name: "merc.eth".to_owned(),
            public_url: "https://merc.example/".to_owned(),
            vault: EvmAddress::parse(&format!("0x{}", "11".repeat(20))).unwrap(),
            chain_id: 296,
            topics: vec![("decisions".to_owned(), "0.0.5001".to_owned())],
            agent_address: EvmAddress::parse(&format!("0x{}", "22".repeat(20))).unwrap(),
            registry: Some(format!("eip155:296:0x{}", "33".repeat(20))),
            agent_id: Some(7),
            version: "0.1.0".to_owned(),
        }
    }

    #[test]
    fn namehash_matches_eip_137_vectors() {
        assert_eq!(namehash(""), B256::ZERO);
        assert_eq!(
            hex::encode(namehash("eth")),
            "93cdeb708b7545dc668eb9280176169d1c33cfd8ed6f04690a0bcc88a93fc4ae"
        );
        assert_eq!(
            hex::encode(namehash("foo.eth")),
            "de9b09fd7c5f901e23a3f19fecc54828e9c848539801e86591bd9801b019f84f"
        );
    }

    #[test]
    fn base58_matches_known_values() {
        assert_eq!(base58(b"hello world"), "StV1DL6CwTryKyV");
        assert_eq!(base58(&[0, 0, 1]), "112");
        assert_eq!(base58(&[]), "");
    }

    #[test]
    fn registration_file_is_conformant_and_lists_the_endpoints() {
        let value = registration_file(&sample());
        let file = erc8004::RegistrationFile::from_value(&value).unwrap();
        assert!(file.conformance().is_empty(), "{:?}", file.conformance());
        let services = value["services"].as_array().unwrap();
        let endpoint = |name: &str| {
            services
                .iter()
                .find(|s| s["name"] == name)
                .and_then(|s| s["endpoint"].as_str())
                .unwrap()
                .to_owned()
        };
        assert_eq!(endpoint("MCP"), "https://merc.example/mcp");
        assert_eq!(endpoint("UCP"), "https://merc.example/.well-known/ucp");
        assert_eq!(value["registrations"][0]["agentId"], 7);
    }

    #[test]
    fn an_unregistered_agent_has_no_registrations() {
        let mut id = sample();
        id.agent_id = None;
        assert_eq!(registration_file(&id)["registrations"], json!([]));
        assert!(!ens_records(&id).contains_key("agent-registration"));
    }

    #[test]
    fn ens_records_hold_endpoints_registration_and_account() {
        let records = ens_records(&sample());
        assert_eq!(records["agent-endpoint[mcp]"], "https://merc.example/mcp");
        assert_eq!(records["agent-endpoint[a2a]"], "https://merc.example/a2a");
        assert_eq!(
            records["agent-registration"],
            format!("eip155:296:0x{}:7", "33".repeat(20))
        );
        assert_eq!(records["accounts[296]"], format!("0x{}", "22".repeat(20)));
        assert_eq!(records["payment-preference"], "HBAR");
        assert!(records["agent-context"].contains("decisions=0.0.5001"));
    }

    #[test]
    fn ens_stats_format_without_floats() {
        let stats = ens_stats(
            Amount::new(5_000_000_000_000),
            Price::new(110_000_000),
            Some(183_200),
            "normal",
        );
        assert_eq!(stats["merc.nav"], "5000000000000");
        assert_eq!(stats["merc.sharePrice"], "1.10000000");
        assert_eq!(stats["merc.brier"], "0.183200");
        assert_eq!(stats["merc.status"], "normal");
    }

    #[test]
    fn uaid_is_stable_and_names_the_native_id() {
        let id = sample();
        let a = uaid(&id);
        assert_eq!(a, uaid(&id));
        assert!(a.starts_with("uaid:aid:"));
        assert!(
            a.ends_with(";uid=7;registry=erc8004;proto=a2a;nativeId=merc.eth;domain=merc.example"),
            "{a}"
        );
        let mut other = id;
        other.name = "Other".to_owned();
        assert_ne!(a, uaid(&other));
    }

    #[test]
    fn the_uaid_domain_is_the_bare_host() {
        let mut id = sample();
        for (url, host) in [
            ("http://localhost:8080", "localhost"),
            ("https://merc.example/a/b?x=1#f", "merc.example"),
            ("https://merc.example?x=1", "merc.example"),
            ("https://user:pw@merc.example:443/", "merc.example"),
            ("http://[::1]:8080/", "[::1]"),
            ("merc.example", "merc.example"),
        ] {
            id.public_url = url.to_owned();
            assert!(uaid(&id).ends_with(&format!(";domain={host}")), "{url}");
        }
    }

    #[test]
    fn an_unregistered_agent_has_no_uid_in_its_uaid() {
        let mut id = sample();
        id.agent_id = None;
        assert!(!uaid(&id).contains("uid="));
        id.agent_id = Some(0);
        assert!(uaid(&id).contains(";uid=0;"), "id 0 is a real id");
    }

    #[test]
    fn hcs11_profile_carries_the_uaid() {
        let id = sample();
        let profile = hcs11_profile(&id);
        assert_eq!(profile["uaid"], uaid(&id));
        assert_eq!(profile["alias"], "merc.eth");
        assert_eq!(
            profile["properties"]["endpoints"]["mcp"],
            "https://merc.example/mcp"
        );
    }

    #[test]
    fn ens_multicall_encodes_one_set_text_per_record() {
        let records = ens_records(&sample());
        let data = ens_multicall("merc.eth", &records);
        let decoded = IPublicResolver::multicallCall::abi_decode(&data).unwrap();
        assert_eq!(decoded.data.len(), records.len());
        let first = IPublicResolver::setTextCall::abi_decode(&decoded.data[0]).unwrap();
        assert_eq!(first.node, namehash("merc.eth"));
        assert_eq!(first.key, "accounts[296]");
    }
}
