//! The `merc topics` command: create the five HCS topics of `deploy/.env`.
//!
//! `create` without `--confirm` lists the topics and sends nothing. With `--confirm` it makes
//! each topic with the agent account as submit key and prints one `HCS_TOPIC_*=0.0.n` line for
//! each. It needs only the operator variables, so it runs before any topic exists. It costs
//! HBAR, so the human runs it. Agents do not.
//!
//! Imports: `merc-chain` (`HieroHcs`), [`crate::settings`] (`OperatorSettings`).
//! Exports: [`TopicsAction`], [`TOPICS`], [`run`], [`env_lines`].
//! Functions: [`run`], [`env_lines`], `create`, `connect`.

use anyhow::{Result, bail};
use merc_chain::ChainError;
use merc_chain::hcs::HieroHcs;

use crate::settings::OperatorSettings;

/// What `merc topics` does.
#[derive(Debug, Clone, Copy)]
pub enum TopicsAction {
    /// Create the five topics.
    Create {
        /// Really send. Without it the command only says what it would do.
        confirm: bool,
    },
}

/// The five topics: the `deploy/.env` name and the topic memo.
pub const TOPICS: [(&str, &str); 5] = [
    (
        "HCS_TOPIC_DECISIONS",
        "Merc decisions: cards, plans, proof hashes",
    ),
    (
        "HCS_TOPIC_JUDGMENTS",
        "Merc judgments: seller labels, p, triage",
    ),
    ("HCS_TOPIC_LEDGER", "Merc ledger: daily books, payments"),
    ("HCS_TOPIC_PLAYBOOK", "Merc playbook: lessons, post-mortems"),
    (
        "HCS_TOPIC_OPS",
        "Merc ops: watchdog trips, upgrades, mode changes",
    ),
];

/// Runs the command.
///
/// # Errors
/// Returns an error for missing or bad operator settings and for a failed topic creation.
pub async fn run(action: TopicsAction) -> Result<()> {
    match action {
        TopicsAction::Create { confirm } => create(confirm).await,
    }
}

/// One `NAME=0.0.n` line for each created topic.
#[must_use]
pub fn env_lines(created: &[(&str, String)]) -> String {
    created
        .iter()
        .map(|(name, id)| format!("{name}={id}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Lists the topics, or creates them with `--confirm`.
async fn create(confirm: bool) -> Result<()> {
    if !confirm {
        println!(
            "dry run: would create {} HCS topics. Add --confirm to send.",
            TOPICS.len()
        );
        for (name, memo) in TOPICS {
            println!("  {name}: {memo}");
        }
        return Ok(());
    }
    let hcs = connect(&OperatorSettings::from_env()?)?;
    let mut created: Vec<(&str, String)> = Vec::new();
    for (name, memo) in TOPICS {
        match hcs.create_topic(memo).await {
            Ok(id) => created.push((name, id)),
            Err(error) => {
                // Keep the topics that exist: the human pastes them and tries the rest again.
                if !created.is_empty() {
                    println!("created before the error:\n{}", env_lines(&created));
                }
                bail!("creating {name} failed: {error}");
            }
        }
    }
    println!("{}", env_lines(&created));
    Ok(())
}

/// A topic client for the operator. Error text never holds the key.
fn connect(op: &OperatorSettings) -> Result<HieroHcs> {
    HieroHcs::new(&op.network, &op.account, &op.key).map_err(|error| match error {
        ChainError::Signer(_) => anyhow::anyhow!("HEDERA_AGENT_PRIVATE_KEY is not a valid key"),
        _ => anyhow::anyhow!("HEDERA_AGENT_ACCOUNT_ID or HEDERA_NETWORK is not valid"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_lines_print_one_line_for_each_topic() {
        let created = vec![
            ("HCS_TOPIC_DECISIONS", "0.0.11".to_owned()),
            ("HCS_TOPIC_OPS", "0.0.12".to_owned()),
        ];
        assert_eq!(
            env_lines(&created),
            "HCS_TOPIC_DECISIONS=0.0.11\nHCS_TOPIC_OPS=0.0.12"
        );
        assert_eq!(env_lines(&[]), "");
    }

    #[test]
    fn topic_names_are_the_names_of_the_env_example() {
        let example = include_str!("../../../../deploy/.env.example");
        for (name, memo) in TOPICS {
            assert!(
                example.contains(&format!("{name}=")),
                "{name} is not in .env.example"
            );
            assert!(memo.len() <= 100, "a topic memo holds at most 100 bytes");
        }
    }
}
