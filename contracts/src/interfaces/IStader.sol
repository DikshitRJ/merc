// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// @title IStader
/// @author Merc
/// @notice Stader HBARX staking contract on Hedera (mainnet 0.0.1412503).
/// @dev Only the calls MercVault uses so far. `unStake` and `withdraw` come with the hedging
/// milestone (M5) after their signatures are checked against mainnet.
interface IStader {
    /// @notice Stakes `msg.value` tinybars and mints HBARX to the caller at the rate R.
    function stake() external payable;

    /// @notice The redemption value R of one HBARX.
    /// @dev 1e8 scale on Hedera. Stader derives it from its native balance, so on a Foundry fork
    /// (balances in weibars) it reads 1e10 times too high.
    /// @return rate HBAR per HBARX, 1e8.
    function getExchangeRate() external view returns (uint256 rate);
}
