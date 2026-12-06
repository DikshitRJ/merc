// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IStader} from "../interfaces/IStader.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";

/// @title StaderAdapter
/// @author Merc
/// @notice Reads the HBARX redemption value R from Stader and mints, unstakes and collects HBARX.
/// @dev External library, linked into MercVault and run with DELEGATECALL in the vault's
/// context, so HBAR and HBARX move between Stader and the vault. Holds no state.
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

    /// @notice Stakes `amount` tinybars of the vault's HBAR and mints HBARX at R to the vault.
    /// @param stader The Stader staking contract.
    /// @param amount HBAR to stake, tinybars.
    function stake(
        address stader,
        uint256 amount
    ) external {
        // The target is the stakingTarget that the guardian configured, never a caller argument.
        // slither-disable-next-line arbitrary-send-eth
        IStader(stader).stake{value: amount}();
    }

    /// @notice Starts an unstake of `amount` HBARX held by the vault.
    /// @dev Approves Stader for the amount first and clears the allowance after the call.
    /// @param stader The Stader staking contract.
    /// @param hbarx The HBARX token.
    /// @param amount HBARX to unstake, base units.
    function unStake(
        address stader,
        address hbarx,
        uint256 amount
    ) external {
        SafeERC20.forceApprove(IERC20(hbarx), stader, amount);
        IStader(stader).unStake(amount);
        SafeERC20.forceApprove(IERC20(hbarx), stader, 0);
    }

    /// @notice Collects the HBAR of the vault's unstake request number `index`.
    /// @param stader The Stader staking contract.
    /// @param index Position of the request in the vault's list at Stader.
    function withdraw(
        address stader,
        uint256 index
    ) external {
        IStader(stader).withdraw(index);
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
