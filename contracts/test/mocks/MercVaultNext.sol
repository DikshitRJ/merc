// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercVault} from "src/MercVault.sol";

/// @title MercVaultNext
/// @notice A next MercVault version for upgrade tests: same storage, one new view.
/// @custom:oz-upgrades-from src/MercVault.sol:MercVault
contract MercVaultNext is MercVault {
    /// Marks the new implementation.
    function version() external pure returns (uint256) {
        return 2;
    }
}
