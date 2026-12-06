// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {Test} from "forge-std/Test.sol";
import {IHederaScheduleService} from "src/interfaces/IHederaScheduleService.sol";
import {HederaSchedule} from "src/libraries/HederaSchedule.sol";

/// @title ScheduleForkTest
/// @notice Proves the HIP-1215 calls MercVault makes are live on Hedera mainnet (Day-1
/// question: scheduleCall signature). A Foundry fork cannot run 0x16b (its code is 0xfe), so
/// these tests ask Hedera itself through eth_call. Run with --fork-url
/// https://mainnet.hashio.io/api.
contract ScheduleForkTest is Test {
    /// Any existing contract can stand in as the scheduling vault: the HBARX/WHBAR pool.
    address internal constant CALLER = 0x7eed8ad5b0b83D24Bd4777C5a64E89E07F6Fb692;

    function test_selectorsMatchHip1215() external pure {
        assertEq(IHederaScheduleService.scheduleCall.selector, bytes4(0x6f5bfde8));
        assertEq(IHederaScheduleService.deleteSchedule.selector, bytes4(0x72d42394));
        assertEq(IHederaScheduleService.hasScheduleCapacity.selector, bytes4(0xdfb4a999));
    }

    /// The exact call data HederaSchedule sends returns SUCCESS (22) and a schedule address.
    function test_scheduleCallFromAContractSucceeds() external {
        bytes memory data = HederaSchedule.encodeScheduleCall(
            CALLER, block.timestamp + 600, 1_000_000, abi.encodeWithSignature("watchdog()")
        );
        (int64 rc, address schedule) = abi.decode(_ethCall(CALLER, data), (int64, address));
        assertEq(rc, int64(22));
        assertTrue(schedule != address(0));
    }

    /// Capacity is true a few minutes ahead and false past the 62-day limit.
    function test_capacityWindow() external {
        assertTrue(_capacity(block.timestamp + 600));
        assertFalse(_capacity(block.timestamp + 63 days));
    }

    function _capacity(
        uint256 second
    ) internal returns (bool) {
        bytes memory data =
            abi.encodeCall(IHederaScheduleService.hasScheduleCapacity, (second, 1_000_000));
        return abi.decode(_ethCall(address(0), data), (bool));
    }

    function _ethCall(
        address from,
        bytes memory data
    ) internal returns (bytes memory) {
        string memory fromField =
            from == address(0) ? "" : string.concat('"from":"', vm.toString(from), '",');
        string memory params = string.concat(
            "[{",
            fromField,
            '"to":"',
            vm.toString(HederaSchedule.HSS),
            '","data":"',
            vm.toString(data),
            '"},"latest"]'
        );
        return vm.rpc("eth_call", params);
    }
}
