// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MockERC20} from "./MockERC20.sol";

/// @title MockStader
/// @notice Stader stand-in with a settable rate R (1e8). `stake` mints HBARX at R, `unStake`
/// takes HBARX and records a request, `withdraw` pays native HBAR at min(R at unstake, R now)
/// once one day has passed. Fund it with `vm.deal` before a withdrawal.
contract MockStader {
    struct Request {
        uint256 amount;
        uint256 readyAt;
        uint256 rate;
        bool paid;
    }

    uint256 public rate;
    bool public broken;
    MockERC20 public hbarx;
    mapping(address user => Request[]) internal _requests;

    function setToken(
        address token
    ) external {
        hbarx = MockERC20(token);
    }

    function setRate(
        uint256 r
    ) external {
        rate = r;
    }

    function setBroken(
        bool b
    ) external {
        broken = b;
    }

    function getExchangeRate() external view returns (uint256) {
        require(!broken, "broken");
        return rate;
    }

    function stake() external payable {
        hbarx.mint(msg.sender, msg.value * 1e8 / rate);
    }

    function unStake(
        uint256 amount
    ) external {
        hbarx.transferFrom(msg.sender, address(this), amount);
        _requests[msg.sender].push(Request(amount, block.timestamp + 1 days, rate, false));
    }

    function withdraw(
        uint256 index
    ) external {
        Request storage r = _requests[msg.sender][index];
        require(block.timestamp >= r.readyAt && !r.paid, "not ready");
        r.paid = true;
        uint256 r2 = r.rate < rate ? r.rate : rate;
        (bool ok,) = msg.sender.call{value: r.amount * r2 / 1e8}("");
        require(ok, "pay failed");
    }

    function requestCount(
        address user
    ) external view returns (uint256) {
        return _requests[user].length;
    }
}
