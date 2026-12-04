// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {IStader} from "../interfaces/IStader.sol";

/// @title StaderAdapter
/// @author Merc
/// @notice Reads the HBARX redemption value R from Stader.
/// @dev External library, linked into MercVault and run with DELEGATECALL in the vault's
/// context. Holds no state. Stake, unstake and withdraw arrive with the hedging milestone (M5).
library StaderAdapter {
    /// @notice R, HBAR per HBARX at 1e8, as Stader reports it (an integer, so already rounded
    /// down). Reverts if Stader reverts.
    /// @param stader The Stader staking contract.
    /// @return R at 1e8.
    function rate(
        address stader
    ) external view returns (uint256) {
        return IStader(stader).getExchangeRate();
    }

    /// @notice Same as `rate`, but returns `ok = false` instead of reverting.
    /// @param stader The Stader staking contract.
    /// @return ok True if the read worked.
    /// @return r R at 1e8, 0 when `ok` is false.
    function tryRate(
        address stader
    ) external view returns (bool ok, uint256 r) {
        bytes memory ret;
        (ok, ret) = stader.staticcall(abi.encodeCall(IStader.getExchangeRate, ()));
        if (!ok || ret.length < 32) return (false, 0);
        return (true, abi.decode(ret, (uint256)));
    }
}
