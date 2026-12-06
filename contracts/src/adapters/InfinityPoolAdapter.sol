// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IInfinityPool} from "../interfaces/IInfinityPool.sol";
import {FixedPoint} from "../libraries/FixedPoint.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {SafeERC20} from "@openzeppelin/contracts/token/ERC20/utils/SafeERC20.sol";

/// @title InfinityPoolAdapter
/// @author Merc
/// @notice Reads the xSAUCE redemption value rho from the SaucerSwap Infinity Pool and enters
/// and leaves it.
/// @dev External library, linked into MercVault and run with DELEGATECALL in the vault's
/// context. Holds no state. rho = SAUCE held by the pool / xSAUCE supply, both 6 dp, rounded
/// down. `enter` and `leave` move SAUCE and xSAUCE between the pool and the vault.
library InfinityPoolAdapter {
    /// @notice rho at 1e8, rounded down. Reverts if a read fails or the supply is zero.
    /// @param pool The Infinity Pool contract.
    /// @param sauce The SAUCE token.
    /// @param xsauce The xSAUCE token.
    /// @return rho, SAUCE per xSAUCE at 1e8.
    function ratio(
        address pool,
        address sauce,
        address xsauce
    ) external view returns (uint256) {
        return FixedPoint.mulDivDown(
            IERC20(sauce).balanceOf(pool), FixedPoint.PRICE_SCALE, IERC20(xsauce).totalSupply()
        );
    }

    /// @notice Deposits `amount` SAUCE of the vault and mints xSAUCE at rho to the vault.
    /// @dev Approves the pool for the amount first and clears the allowance after the call.
    /// @param pool The Infinity Pool contract.
    /// @param sauce The SAUCE token.
    /// @param amount SAUCE in, base units (6 dp).
    function enter(
        address pool,
        address sauce,
        uint256 amount
    ) external {
        SafeERC20.forceApprove(IERC20(sauce), pool, amount);
        IInfinityPool(pool).enter(amount);
        SafeERC20.forceApprove(IERC20(sauce), pool, 0);
    }

    /// @notice Burns `share` xSAUCE of the vault and pays SAUCE at rho to the vault.
    /// @dev Approves the pool for the amount first, in case it pulls the xSAUCE, and clears the
    /// allowance after the call.
    /// @param pool The Infinity Pool contract.
    /// @param xsauce The xSAUCE token.
    /// @param share xSAUCE in, base units (6 dp).
    function leave(
        address pool,
        address xsauce,
        uint256 share
    ) external {
        SafeERC20.forceApprove(IERC20(xsauce), pool, share);
        IInfinityPool(pool).leave(share);
        SafeERC20.forceApprove(IERC20(xsauce), pool, 0);
    }

    /// @notice Same as `ratio`, but returns `ok = false` instead of reverting.
    /// @param pool The Infinity Pool contract.
    /// @param sauce The SAUCE token.
    /// @param xsauce The xSAUCE token.
    /// @return ok True if both reads worked and the supply is not zero.
    /// @return rho SAUCE per xSAUCE at 1e8, 0 when `ok` is false.
    function tryRatio(
        address pool,
        address sauce,
        address xsauce
    ) external view returns (bool ok, uint256 rho) {
        (bool okBalance, uint256 held) = _readUint(sauce, abi.encodeCall(IERC20.balanceOf, (pool)));
        (bool okSupply, uint256 supply) = _readUint(xsauce, abi.encodeCall(IERC20.totalSupply, ()));
        if (!okBalance || !okSupply || supply == 0) return (false, 0);
        return (true, FixedPoint.mulDivDown(held, FixedPoint.PRICE_SCALE, supply));
    }

    /// @notice Static call that returns one uint256.
    /// @param target The contract.
    /// @param data The call data.
    /// @return ok True if the call worked.
    /// @return value The value.
    function _readUint(
        address target,
        bytes memory data
    ) private view returns (bool ok, uint256 value) {
        bytes memory ret;
        (ok, ret) = target.staticcall(data);
        if (!ok || ret.length < 32) return (false, 0);
        return (true, abi.decode(ret, (uint256)));
    }
}
