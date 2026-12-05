//! Scheduled transactions through hiero-sdk.
//!
//! `HieroSchedule` builds the `ScheduleCreate` of a vault `deposit()` for the UCP checkout. The
//! depositor is the payer of the schedule and signs it with `ScheduleSign`. Merc pays only the
//! fee of the create transaction. The payer may never be the operator account: the operator signs
//! the create, and Hedera counts that signature on the schedule, so the deposit would run at once
//! with the operator's HBAR.
//!
//! Imports: `hiero-sdk` (client, `ScheduleCreateTransaction`, `ContractExecuteTransaction`), `alloy`
//! (the `deposit()` selector), `time`, `chrono`.
//! Exports: [`HieroSchedule`], [`deposit_calldata`], [`DEPOSIT_GAS`].
//! Functions: [`deposit_calldata`], [`refuse_operator`].

use std::str::FromStr;

use alloy::sol_types::SolCall;
use chrono::{DateTime, Utc};
use hiero_sdk::{
    AccountId, Client, ContractExecuteTransaction, ContractId, Hbar, PrivateKey,
    ScheduleCreateTransaction,
};
use merc_domain::{Amount, EvmAddress};
use time::OffsetDateTime;

use crate::ChainError;
use crate::net::{Timeouts, within};
use crate::traits::DepositScheduler;
use crate::types::ScheduleRef;
use crate::vault::IMercVault;

/// Gas limit of the scheduled `deposit()` call.
pub const DEPOSIT_GAS: u64 = 600_000;

/// The ABI call data of `MercVault.deposit()`: the 4-byte selector.
#[must_use]
pub fn deposit_calldata() -> Vec<u8> {
    IMercVault::depositCall {}.abi_encode()
}

/// Refuses a payer that is the operator account.
///
/// The operator signs the `ScheduleCreate`, and that signature counts on the schedule. A schedule
/// with the operator as payer therefore has all its signatures and runs at once.
///
/// # Errors
/// Returns [`ChainError::InvalidInput`] when `payer` is `operator`, or when there is no operator.
pub fn refuse_operator(payer: AccountId, operator: Option<AccountId>) -> Result<(), ChainError> {
    if operator.is_none_or(|op| op == payer) {
        return Err(ChainError::InvalidInput("depositor account"));
    }
    Ok(())
}

/// Creates scheduled deposits with the agent's operator account.
pub struct HieroSchedule {
    client: Client,
    timeouts: Timeouts,
}

impl std::fmt::Debug for HieroSchedule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HieroSchedule").finish_non_exhaustive()
    }
}

impl HieroSchedule {
    /// A scheduler on `network` (`testnet`, `mainnet`, `previewnet`, `localhost`) that pays the
    /// create fee from `operator` (`0.0.n`) with its ECDSA key in hex.
    ///
    /// Call it inside a tokio runtime: the hiero client starts its network tasks here.
    ///
    /// # Errors
    /// Returns [`ChainError::InvalidInput`] for a bad network or account id, and
    /// [`ChainError::Signer`] for a bad key. Errors never contain the key.
    pub fn new(network: &str, operator: &str, ecdsa_key: &str) -> Result<Self, ChainError> {
        let client =
            Client::for_name(network).map_err(|_| ChainError::InvalidInput("hedera network"))?;
        let account = AccountId::from_str(operator)
            .map_err(|_| ChainError::InvalidInput("operator account id"))?;
        let key = PrivateKey::from_str_ecdsa(ecdsa_key.trim())
            .map_err(|_| ChainError::Signer("invalid operator key".into()))?;
        client.set_operator(account, key);
        Ok(Self {
            client,
            timeouts: Timeouts::default(),
        })
    }

    /// Sets the time limits. A create never retries: a retry could make two schedules.
    #[must_use]
    pub const fn with_timeouts(mut self, timeouts: Timeouts) -> Self {
        self.timeouts = timeouts;
        self
    }
}

impl DepositScheduler for HieroSchedule {
    async fn schedule_deposit(
        &self,
        vault: &EvmAddress,
        depositor: &str,
        amount: Amount,
        expires_at: DateTime<Utc>,
    ) -> Result<ScheduleRef, ChainError> {
        let payer = AccountId::from_str(depositor)
            .map_err(|_| ChainError::InvalidInput("depositor account id"))?;
        refuse_operator(payer, self.client.get_operator_account_id())?;
        let contract = ContractId::from_evm_address(0, 0, vault.as_str())
            .map_err(|_| ChainError::InvalidInput("vault address"))?;
        let tinybars =
            i64::try_from(amount.get()).map_err(|_| ChainError::InvalidInput("deposit amount"))?;
        let expiry = OffsetDateTime::from_unix_timestamp(expires_at.timestamp())
            .map_err(|_| ChainError::InvalidInput("expiry"))?;

        let mut deposit = ContractExecuteTransaction::new();
        deposit
            .contract_id(contract)
            .gas(DEPOSIT_GAS)
            .payable_amount(Hbar::from_tinybars(tinybars))
            .function_parameters(deposit_calldata());

        // Boxed: the hiero transaction future is large (clippy::large_futures).
        let response = within(
            self.timeouts.send,
            Box::pin(async {
                ScheduleCreateTransaction::new()
                    .scheduled_transaction(deposit)
                    .payer_account_id(payer)
                    .expiration_time(expiry)
                    .wait_for_expiry(false)
                    .schedule_memo("merc deposit")
                    .execute(&self.client)
                    .await
                    .map_err(|e| ChainError::Hedera(e.to_string()))
            }),
        )
        .await?;
        let receipt = within(self.timeouts.confirm, async {
            response
                .get_receipt(&self.client)
                .await
                .map_err(|e| ChainError::Hedera(e.to_string()))
        })
        .await?;
        let schedule_id = receipt
            .schedule_id
            .ok_or_else(|| ChainError::Hedera("receipt has no schedule id".into()))?;
        tracing::info!(%schedule_id, depositor, "deposit scheduled");
        Ok(ScheduleRef {
            schedule_id: schedule_id.to_string(),
            expires_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deposit_calldata_is_the_selector_of_deposit() {
        // keccak256("deposit()")[..4]
        assert_eq!(deposit_calldata(), vec![0xd0, 0xe3, 0x0d, 0xb0]);
    }

    #[tokio::test]
    async fn bad_config_is_rejected_without_leaking_the_key() {
        let key = "0xdeadbeef-not-a-key";
        let err = HieroSchedule::new("testnet", "0.0.1234", key).unwrap_err();
        assert!(!err.to_string().contains("deadbeef"));
        assert!(matches!(
            HieroSchedule::new("nonet", "0.0.1234", key),
            Err(ChainError::InvalidInput(_))
        ));
    }

    #[test]
    fn the_operator_cannot_be_the_payer() {
        let op = AccountId::from_str("0.0.1234").unwrap();
        let other = AccountId::from_str("0.0.5678").unwrap();
        assert!(matches!(
            refuse_operator(op, Some(op)),
            Err(ChainError::InvalidInput(_))
        ));
        assert!(matches!(
            refuse_operator(other, None),
            Err(ChainError::InvalidInput(_))
        ));
        assert!(refuse_operator(other, Some(op)).is_ok());
    }

    /// The refusal comes before any network call, so this needs no network.
    #[tokio::test]
    async fn a_schedule_with_the_operator_as_payer_is_refused() {
        let key = PrivateKey::generate_ecdsa().to_string_raw();
        let schedule = HieroSchedule::new("testnet", "0.0.1234", &key).unwrap();
        let vault = EvmAddress::parse("0x00000000000000000000000000000000000abcde").unwrap();
        let err = schedule
            .schedule_deposit(&vault, "0.0.1234", Amount::new(1), Utc::now())
            .await
            .unwrap_err();
        assert!(matches!(err, ChainError::InvalidInput(_)), "{err}");
    }

    /// Needs a funded testnet operator and a deployed vault. No live network in CI.
    #[tokio::test]
    #[ignore = "needs HEDERA_OPERATOR_ID, HEDERA_OPERATOR_KEY, MERC_TEST_VAULT, MERC_TEST_DEPOSITOR on testnet"]
    async fn schedules_a_deposit_on_testnet() {
        let env = |k: &str| std::env::var(k).unwrap();
        let schedule = HieroSchedule::new(
            "testnet",
            &env("HEDERA_OPERATOR_ID"),
            &env("HEDERA_OPERATOR_KEY"),
        )
        .unwrap();
        let vault = EvmAddress::parse(&env("MERC_TEST_VAULT")).unwrap();
        let expiry = Utc::now() + chrono::Duration::minutes(10);
        let r = schedule
            .schedule_deposit(
                &vault,
                &env("MERC_TEST_DEPOSITOR"),
                Amount::new(100_000_000),
                expiry,
            )
            .await
            .unwrap();
        assert!(r.schedule_id.starts_with("0.0."));
    }
}
