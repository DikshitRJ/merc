// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

/// @title MockStader
/// @notice Stader stand-in with a settable rate R (1e8).
contract MockStader {
    uint256 public rate;
    bool public broken;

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

    function stake() external payable {}
}
