//! The `merc identity` command: print or publish the identity records.
//!
//! `print` writes the ERC-8004 registration file, the merc.eth records, the HCS-11 profile and
//! the HCS-14 UAID as JSON and sends nothing. `publish` sends the ENS records on Sepolia and
//! registers the agent in the ERC-8004 registry on Hedera. It needs funded keys, so it refuses
//! to send without `--confirm`. The human runs it. Agents never do.
//!
//! Imports: `merc-chain` (identity builders and client), `alloy` (provider, signer),
//! [`crate::front`], [`crate::settings`].
//! Exports: [`IdentityAction`], [`run`].
//! Functions: [`run`], `print`, `publish_ens`, `register`, `wallet_client`.

use alloy::providers::{Provider, ProviderBuilder};
use alloy::signers::local::PrivateKeySigner;
use anyhow::{Context, Result, bail};
use merc_chain::identity::{self, IdentityClient};
use merc_domain::EvmAddress;
use serde_json::json;

use crate::front;
use crate::settings::Settings;

/// What `merc identity` does.
#[derive(Debug, Clone, Copy)]
pub enum IdentityAction {
    /// Print the records. Sends nothing.
    Print,
    /// Send the records.
    Publish {
        /// Set the merc.eth text records on Sepolia.
        ens: bool,
        /// Register the agent in the ERC-8004 identity registry on Hedera.
        register: bool,
        /// Really send. Without it the command only says what it would do.
        confirm: bool,
    },
}

/// Runs the command.
///
/// # Errors
/// Returns an error for missing settings, a bad key or a failed transaction.
pub async fn run(action: IdentityAction, settings: &Settings) -> Result<()> {
    match action {
        IdentityAction::Print => print(settings),
        IdentityAction::Publish {
            ens,
            register: reg,
            confirm,
        } => {
            if !ens && !reg {
                bail!("choose what to publish: --ens, --register or both");
            }
            if !confirm {
                println!(
                    "dry run: would publish ens={ens} register={reg}. Add --confirm to send transactions."
                );
                return Ok(());
            }
            if ens {
                publish_ens(settings).await?;
            }
            if reg {
                register(settings).await?;
            }
            Ok(())
        }
    }
}

/// Prints every identity record as one JSON document.
fn print(settings: &Settings) -> Result<()> {
    let address = front::agent_address(settings)?;
    let id = front::identity(settings, &address);
    let doc = json!({
        "registration": identity::registration_file(&id),
        "ens": identity::ens_records(&id),
        "hcs11": identity::hcs11_profile(&id),
        "uaid": identity::uaid(&id),
    });
    println!("{}", serde_json::to_string_pretty(&doc)?);
    Ok(())
}

/// A provider that signs with `key`.
fn wallet_client(url: &str, key: &str) -> Result<IdentityClient<impl Provider + Clone + use<>>> {
    let signer: PrivateKeySigner = key
        .trim()
        .parse()
        .map_err(|_| anyhow::anyhow!("the signing key is not a valid key"))?;
    let url = url.parse().context("the JSON-RPC URL is not a URL")?;
    Ok(IdentityClient::new(
        ProviderBuilder::new().wallet(signer).connect_http(url),
    ))
}

/// Sets the merc.eth text records.
async fn publish_ens(settings: &Settings) -> Result<()> {
    let ens = &settings.identity;
    let (Some(url), Some(resolver), Some(key)) =
        (&ens.ens_rpc_url, &ens.ens_resolver, &ens.ens_key)
    else {
        bail!("--ens needs SEPOLIA_RPC_URL, ENS_RESOLVER and ENS_AGENT_PRIVATE_KEY");
    };
    let resolver = EvmAddress::parse(resolver).context("ENS_RESOLVER is not an EVM address")?;
    let address = front::agent_address(settings)?;
    let records = identity::ens_records(&front::identity(settings, &address));
    let tx = wallet_client(url, key)?
        .set_ens_records(&resolver, &ens.ens_name, &records)
        .await
        .context("setting the ENS records failed")?;
    println!("ens records set in {}", tx.tx_id);
    Ok(())
}

/// Registers the agent in the ERC-8004 registry.
async fn register(settings: &Settings) -> Result<()> {
    let live = settings
        .live
        .as_ref()
        .context("--register needs the live settings")?;
    if let Some(id) = settings.identity.agent_id {
        bail!("the agent is already registered (ERC8004_AGENT_ID={id}): not registering again");
    }
    let registry = settings
        .identity
        .registry
        .as_deref()
        .context("--register needs ERC8004_IDENTITY_REGISTRY")?;
    let registry =
        EvmAddress::parse(registry).context("ERC8004_IDENTITY_REGISTRY is not an EVM address")?;
    let uri = format!(
        "{}/.well-known/agent-registration.json",
        settings.api.public_url.trim_end_matches('/')
    );
    let (tx, agent_id) = wallet_client(&live.rpc_url, &live.key)?
        .register_agent(&registry, settings.graph.chain_id, &uri)
        .await
        .context("registering the agent failed")?;
    println!(
        "registered in {}: set ERC8004_AGENT_ID={agent_id}",
        tx.tx_id
    );
    Ok(())
}
