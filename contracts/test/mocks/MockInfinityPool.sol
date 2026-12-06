// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MockERC20} from "./MockERC20.sol";

/// @title MockInfinityPool
/// @notice Infinity Pool stand-in. rho comes from token balances. `enter` takes SAUCE and mints
/// xSAUCE at rho, `leave` burns xSAUCE and pays SAUCE at rho. Call `setTokens` first.
contract MockInfinityPool {
    MockERC20 public sauce;
    MockERC20 public xsauce;

    function setTokens(
        address sauceToken,
        address xsauceToken
    ) external {
        sauce = MockERC20(sauceToken);
        xsauce = MockERC20(xsauceToken);
    }

    function enter(
        uint256 amount
    ) external {
        uint256 held = sauce.balanceOf(address(this));
        uint256 supply = xsauce.totalSupply();
        sauce.transferFrom(msg.sender, address(this), amount);
        xsauce.mint(msg.sender, supply == 0 ? amount : amount * supply / held);
    }

    function leave(
        uint256 share
    ) external {
        uint256 out = share * sauce.balanceOf(address(this)) / xsauce.totalSupply();
        xsauce.burn(msg.sender, share);
        sauce.transfer(msg.sender, out);
    }
}
