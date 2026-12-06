// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IHederaScheduleService} from "../interfaces/IHederaScheduleService.sol";
import {IMercVault} from "../interfaces/IMercVault.sol";

/// @title HederaSchedule
/// @author Merc
/// @notice Wrappers for HIP-1215 scheduled self-calls through the schedule service at 0x16b.
/// @dev The schedule service returns a response code instead of reverting. `schedule` and
/// `remove` revert with `SystemCallReverted(0x16b, code)` unless the code is SUCCESS (22).
/// `trySchedule` returns the code so safety paths can go on and emit `SystemCallFailed`.
/// When a second is full, the wrappers move to the next second, up to `MAX_TRIES` times.
library HederaSchedule {
    /// @notice The schedule service system contract.
    address internal constant HSS = address(0x16b);
    /// @notice Hedera response code SUCCESS.
    int64 internal constant SUCCESS = 22;
    /// @notice Hedera response code UNKNOWN, used when the call gives no code.
    int64 internal constant UNKNOWN = 21;
    /// @notice Hedera response code INVALID_SCHEDULE_ID (expired or removed schedule).
    int64 internal constant INVALID_SCHEDULE_ID = 201;
    /// @notice Hedera response code SCHEDULE_ALREADY_DELETED.
    int64 internal constant ALREADY_DELETED = 212;
    /// @notice Hedera response code SCHEDULE_ALREADY_EXECUTED.
    int64 internal constant ALREADY_EXECUTED = 213;
    /// @notice Seconds tried when the requested second has no capacity.
    uint256 internal constant MAX_TRIES = 8;

    /// @notice Schedules `to.call(data)` at or just after `at`; reverts on failure.
    /// @param to The contract to call.
    /// @param at Requested Unix second.
    /// @param gasLimit Gas for the scheduled call.
    /// @param data The call data.
    /// @return scheduleAddress The schedule.
    /// @return second The second it fires.
    function schedule(
        address to,
        uint256 at,
        uint256 gasLimit,
        bytes memory data
    ) internal returns (address scheduleAddress, uint256 second) {
        int64 rc;
        (rc, scheduleAddress, second) = trySchedule(to, at, gasLimit, data);
        if (rc != SUCCESS) revert IMercVault.SystemCallReverted(HSS, rc);
    }

    /// @notice Schedules `to.call(data)` at or just after `at`; never reverts.
    /// @param to The contract to call.
    /// @param at Requested Unix second.
    /// @param gasLimit Gas for the scheduled call.
    /// @param data The call data.
    /// @return rc The response code. SUCCESS only with a non-zero schedule address.
    /// @return scheduleAddress The schedule, `address(0)` on failure.
    /// @return second The second it fires.
    function trySchedule(
        address to,
        uint256 at,
        uint256 gasLimit,
        bytes memory data
    ) internal returns (int64 rc, address scheduleAddress, uint256 second) {
        second = findSecond(at, gasLimit);
        (bool ok, bytes memory ret) = HSS.call(encodeScheduleCall(to, second, gasLimit, data));
        if (!ok || ret.length < 64) return (UNKNOWN, address(0), second);
        (rc, scheduleAddress) = abi.decode(ret, (int64, address));
        if (rc == SUCCESS && scheduleAddress == address(0)) rc = UNKNOWN;
    }

    /// @notice Deletes a schedule. Never reverts.
    /// @param scheduleAddress The schedule.
    /// @return rc The response code, or UNKNOWN if the call failed.
    function tryRemove(
        address scheduleAddress
    ) internal returns (int64 rc) {
        (bool ok, bytes memory ret) =
            HSS.call(abi.encodeCall(IHederaScheduleService.deleteSchedule, (scheduleAddress)));
        rc = (!ok || ret.length < 32) ? UNKNOWN : abi.decode(ret, (int64));
    }

    /// @notice Whether a delete failed only because the schedule no longer exists: it ran,
    /// it was deleted, or it expired.
    /// @param rc The response code of `deleteSchedule`.
    /// @return True for INVALID_SCHEDULE_ID, SCHEDULE_ALREADY_DELETED or SCHEDULE_ALREADY_EXECUTED.
    function isGone(
        int64 rc
    ) internal pure returns (bool) {
        return rc == INVALID_SCHEDULE_ID || rc == ALREADY_DELETED || rc == ALREADY_EXECUTED;
    }

    /// @notice First second from `at` with capacity for `gasLimit`, or `at` if none of
    /// `MAX_TRIES` seconds has room (the schedule call then reports the error).
    /// @param at Requested Unix second.
    /// @param gasLimit Gas for the scheduled call.
    /// @return The second to use.
    function findSecond(
        uint256 at,
        uint256 gasLimit
    ) internal view returns (uint256) {
        for (uint256 i = 0; i < MAX_TRIES; ++i) {
            (bool ok, bytes memory ret) = HSS.staticcall(
                abi.encodeCall(IHederaScheduleService.hasScheduleCapacity, (at + i, gasLimit))
            );
            if (ok && ret.length >= 32 && abi.decode(ret, (bool))) return at + i;
        }
        return at;
    }

    /// @notice Call data of `scheduleCall` with no value. Fork tests reuse it.
    /// @param to The contract to call.
    /// @param second Unix second of execution.
    /// @param gasLimit Gas for the scheduled call.
    /// @param data The call data.
    /// @return The encoded call.
    function encodeScheduleCall(
        address to,
        uint256 second,
        uint256 gasLimit,
        bytes memory data
    ) internal pure returns (bytes memory) {
        return abi.encodeCall(
            IHederaScheduleService.scheduleCall, (to, second, gasLimit, uint64(0), data)
        );
    }
}
