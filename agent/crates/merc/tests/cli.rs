//! Integration tests for the `merc` binary: config checks and a whole demo tick.
//!
//! The demo test needs Postgres (`DATABASE_URL`, docs/TESTING.md §2).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::process::{Command, Output};

const PROMPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../prompts");

/// Runs `merc` with a clean environment plus `env`.
fn merc(args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_merc"))
        .args(args)
        .env_clear()
        .env("PROMPTS_DIR", PROMPTS)
        .envs(env.iter().copied())
        .output()
        .expect("merc runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Every live variable, with fake values.
fn full_env() -> Vec<(&'static str, &'static str)> {
    vec![
        ("DATABASE_URL", "postgres://merc:merc@127.0.0.1:1/merc"),
        ("HEDERA_AGENT_ACCOUNT_ID", "0.0.1234"),
        ("HEDERA_AGENT_PRIVATE_KEY", "0xsecret-key-value"),
        ("HEDERA_JSON_RPC_URL", "http://127.0.0.1:1"),
        ("HEDERA_MIRROR_REST_URL", "http://127.0.0.1:1"),
        (
            "VAULT_ADDRESS",
            "0x00000000000000000000000000000000004a3b2d",
        ),
        ("HBARX_TOKEN_ID", "0.0.834116"),
        (
            "SAUCERSWAP_V2_POOL_HBARX_WHBAR",
            "0x00000000000000000000000000000000004a3b2c",
        ),
        ("HCS_TOPIC_DECISIONS", "0.0.1001"),
        ("HCS_TOPIC_JUDGMENTS", "0.0.1002"),
        ("HCS_TOPIC_LEDGER", "0.0.1003"),
        ("HCS_TOPIC_PLAYBOOK", "0.0.1004"),
        ("HCS_TOPIC_OPS", "0.0.1005"),
    ]
}

#[test]
fn check_config_names_every_missing_variable() {
    let out = merc(&["check-config", "--offline"], &[]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    for name in [
        "DATABASE_URL",
        "HEDERA_AGENT_ACCOUNT_ID",
        "VAULT_ADDRESS",
        "HCS_TOPIC_OPS",
    ] {
        assert!(err.contains(name), "{name} not named in: {err}");
    }
}

#[test]
fn check_config_accepts_a_full_environment_and_hides_keys() {
    let out = merc(&["check-config", "--offline"], &full_env());
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("config ok"));
    assert!(!text(&out.stdout).contains("secret-key-value"));
    assert!(!text(&out.stderr).contains("secret-key-value"));
}

#[test]
fn check_config_rejects_a_bad_address() {
    let mut env = full_env();
    env.retain(|(k, _)| *k != "VAULT_ADDRESS");
    env.push(("VAULT_ADDRESS", "not-an-address"));
    let out = merc(&["check-config", "--offline"], &env);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("VAULT_ADDRESS is not an EVM address"));
}

#[test]
fn live_tick_needs_the_model_settings_without_the_fake_models_flag() {
    // The refusal happens after the database connects, so this needs Postgres.
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let mut env = full_env();
    env.retain(|(k, _)| *k != "DATABASE_URL");
    env.push(("DATABASE_URL", url.as_str()));
    env.push((
        "HEDERA_AGENT_PRIVATE_KEY",
        "0x0000000000000000000000000000000000000000000000000000000000000001",
    ));
    let out = merc(&["tick", "--once"], &env);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("LLM_BASE_URL is missing"),
        "{}",
        text(&out.stderr)
    );
}

/// Scenario: Big seller tick, through the binary. One demo tick sets bands after the HCS commit.
#[test]
fn demo_tick_runs_end_to_end() {
    let url = std::env::var("DATABASE_URL").expect("DATABASE_URL");
    let out = merc(
        &["--demo", "tick", "--once"],
        &[("DATABASE_URL", url.as_str())],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("outcome=executed"),
        "{}",
        text(&out.stdout)
    );
}

/// Runs `merc --demo identity ...`. The identity commands never touch Postgres.
fn identity(args: &[&str], extra: &[(&str, &str)]) -> Output {
    let mut env = vec![("DATABASE_URL", "postgres://merc:merc@127.0.0.1:1/merc")];
    env.extend_from_slice(extra);
    let mut all = vec!["--demo", "identity"];
    all.extend_from_slice(args);
    merc(&all, &env)
}

#[test]
fn identity_print_shows_every_record_and_sends_nothing() {
    let out = identity(
        &["print"],
        &[
            ("API_PUBLIC_URL", "https://merc.example"),
            (
                "ERC8004_IDENTITY_REGISTRY",
                "0x3333333333333333333333333333333333333333",
            ),
            ("ERC8004_AGENT_ID", "7"),
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let doc: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        doc["ens"]["agent-endpoint[mcp]"],
        "https://merc.example/mcp"
    );
    assert_eq!(
        doc["ens"]["agent-registration"],
        "eip155:296:0x3333333333333333333333333333333333333333:7"
    );
    assert_eq!(doc["registration"]["registrations"][0]["agentId"], 7);
    assert_eq!(doc["hcs11"]["alias"], "merc.eth");
    assert!(doc["uaid"].as_str().unwrap().starts_with("uaid:aid:"));
    assert_eq!(doc["hcs11"]["uaid"], doc["uaid"]);
}

#[test]
fn identity_publish_is_a_dry_run_without_confirm() {
    let out = identity(&["publish", "--ens", "--register"], &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("dry run"));
    let none = identity(&["publish"], &[]);
    assert!(!none.status.success());
    assert!(text(&none.stderr).contains("--ens"));
}

#[test]
fn identity_publish_names_the_missing_ens_settings() {
    let out = identity(&["publish", "--ens", "--confirm"], &[]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(
        err.contains("SEPOLIA_RPC_URL") && err.contains("ENS_AGENT_PRIVATE_KEY"),
        "{err}"
    );
}

/// Runs `merc topics ...` with only the Hedera operator variables. Topics need no Postgres.
fn topics(args: &[&str], extra: &[(&str, &str)]) -> Output {
    let mut all = vec!["topics"];
    all.extend_from_slice(args);
    merc(&all, extra)
}

const TOPIC_NAMES: [&str; 5] = [
    "HCS_TOPIC_DECISIONS",
    "HCS_TOPIC_JUDGMENTS",
    "HCS_TOPIC_LEDGER",
    "HCS_TOPIC_PLAYBOOK",
    "HCS_TOPIC_OPS",
];

#[test]
fn topics_create_is_a_dry_run_without_confirm() {
    let out = topics(&["create"], &[]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let shown = text(&out.stdout);
    assert!(shown.contains("dry run"), "{shown}");
    assert!(shown.contains("--confirm"), "{shown}");
    for name in TOPIC_NAMES {
        assert!(shown.contains(name), "{name} is missing: {shown}");
    }
    assert!(
        !shown.contains("0.0."),
        "a dry run prints no topic id: {shown}"
    );
}

#[test]
fn topics_create_confirm_names_every_missing_operator_setting() {
    let out = topics(&["create", "--confirm"], &[]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(
        err.contains("HEDERA_AGENT_ACCOUNT_ID") && err.contains("HEDERA_AGENT_PRIVATE_KEY"),
        "{err}"
    );
}

#[test]
fn topics_create_confirm_refuses_a_bad_network_and_a_bad_key_without_echoing_the_key() {
    let env = [
        ("HEDERA_AGENT_ACCOUNT_ID", "0.0.1234"),
        ("HEDERA_AGENT_PRIVATE_KEY", "0xsecret-key-value"),
    ];
    let out = topics(&["create", "--confirm"], &env);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("not a valid key"), "{err}");
    assert!(!err.contains("secret-key-value"), "{err}");
    assert!(!text(&out.stdout).contains("0.0."));

    let mut bad = env.to_vec();
    bad.push(("HEDERA_NETWORK", "marker-network"));
    let out = topics(&["create", "--confirm"], &bad);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("HEDERA_NETWORK"));
}
