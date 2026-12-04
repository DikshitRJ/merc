// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {FixedPoint} from "../libraries/FixedPoint.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";

/// @title InfinityPoolAdapter
/// @author Merc
/// @notice Reads the xSAUCE redemption value rho from the SaucerSwap Infinity Pool.
/// @dev External library, linked into MercVault and run with DELEGATECALL in the vault's
/// context. Holds no state. rho = SAUCE held by the pool / xSAUCE supply, both 6 dp, rounded
/// down. Enter and leave arrive with the hedging milestone (M5).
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
