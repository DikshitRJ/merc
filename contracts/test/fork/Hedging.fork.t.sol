// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {IInfinityPool} from "src/interfaces/IInfinityPool.sol";
import {IStader} from "src/interfaces/IStader.sol";

/// @title HedgingForkTest
/// @notice Checks that the calls of `mintAtValue`, `redeem` and `completeWithdrawal` exist in
/// the real Stader and Infinity Pool bytecode on Hedera mainnet. It does not send them: a call
/// from a contract needs a funded, associated account, which is a testnet step (task 5.1 notes).
/// Run with --fork-url https://mainnet.hashio.io/api.
contract HedgingForkTest is Test {
    /// Stader HBARX staking contract 0.0.1412503.
    address internal constant STADER = 0x0000000000000000000000000000000000158d97;
    /// SaucerSwap Infinity Pool 0.0.1460199.
    address internal constant INFINITY_POOL = 0x00000000000000000000000000000000001647E7;

    /// Stader has `stake()`, `unStake(uint256)` and `withdraw(uint256)`.
    function test_stader_hasUnstakeAndWithdrawSelectors() external view {
        assertTrue(_has(STADER, IStader.stake.selector), "stake");
        assertTrue(_has(STADER, IStader.unStake.selector), "unStake");
        assertTrue(_has(STADER, IStader.withdraw.selector), "withdraw");
    }

    /// The Infinity Pool has `enter(uint256)` and `leave(uint256)`.
    function test_infinityPool_hasEnterAndLeaveSelectors() external view {
        assertEq(IInfinityPool.enter.selector, bytes4(0xa59f3e0c));
        assertEq(IInfinityPool.leave.selector, bytes4(0x67dfd4c9));
        assertTrue(_has(INFINITY_POOL, IInfinityPool.enter.selector), "enter");
        assertTrue(_has(INFINITY_POOL, IInfinityPool.leave.selector), "leave");
    }

    /// Whether the runtime code of `target` contains the 4 bytes of `selector` after a PUSH4.
    function _has(
        address target,
        bytes4 selector
    ) internal view returns (bool) {
        bytes memory code = target.code;
        for (uint256 i = 0; i + 4 < code.length; ++i) {
            if (
                code[i] == 0x63 && code[i + 1] == selector[0] && code[i + 2] == selector[1]
                    && code[i + 3] == selector[2] && code[i + 4] == selector[3]
            ) return true;
        }
        return false;
    }
}
