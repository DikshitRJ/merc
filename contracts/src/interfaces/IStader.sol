// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title IStader
/// @author Merc
/// @notice Stader HBARX staking contract on Hedera (mainnet 0.0.1412503).
/// @dev Only the calls MercVault uses. `unStake` and `withdraw` follow the Stader docs; the
/// fork test `test_stader_hasUnstakeAndWithdrawSelectors` checks that the selectors exist on
/// mainnet. Their behaviour from a contract is not checked on a funded account yet.
interface IStader {
    /// @notice Stakes `msg.value` tinybars and mints HBARX to the caller at the rate R.
    function stake() external payable;

    /// @notice Burns `amount` HBARX of the caller and records an unstake request.
    /// @dev The caller gets the HBAR with `withdraw` after the unbonding time, at the lower of
    /// R at unstake and R at withdrawal.
    /// @param amount HBARX in, base units (8 dp).
    function unStake(
        uint256 amount
    ) external;

    /// @notice Pays the HBAR of the caller's unstake request number `index` (0-based, per caller).
    /// @param index Position of the request in the caller's list.
    function withdraw(
        uint256 index
    ) external;

    /// @notice The redemption value R of one HBARX.
    /// @dev 1e8 scale on Hedera. Stader derives it from its native balance, so on a Foundry fork
    /// (balances in weibars) it reads 1e10 times too high.
    /// @return rate HBAR per HBARX, 1e8.
    function getExchangeRate() external view returns (uint256 rate);
}
