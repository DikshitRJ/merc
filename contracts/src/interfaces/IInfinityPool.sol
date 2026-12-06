// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title IInfinityPool
/// @author Merc
/// @notice SaucerSwap Infinity Pool (xSAUCE staking, mainnet 0.0.1460199).
/// @dev Selectors `enter` 0xa59f3e0c and `leave` 0x67dfd4c9 exist in the mainnet bytecode.
/// MercVault reads rho from balances (`InfinityPoolAdapter.ratio`) and calls these for
/// `mintAtValue` and `redeem`.
interface IInfinityPool {
    /// @notice Deposits SAUCE and mints xSAUCE at rho.
    /// @param amount SAUCE in, base units (6 dp).
    function enter(
        uint256 amount
    ) external;

    /// @notice Burns xSAUCE and pays SAUCE at rho.
    /// @param share xSAUCE in, base units (6 dp).
    function leave(
        uint256 share
    ) external;
}
