// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title IHederaScheduleService
/// @author Merc
/// @notice The part of the Hedera Schedule Service system contract (0x16b) that MercVault calls.
/// @dev HIP-1215, live on mainnet since release 0.68. Selectors: `scheduleCall` 0x6f5bfde8,
/// `deleteSchedule(address)` 0x72d42394, `hasScheduleCapacity` 0xdfb4a999. Calls go through
/// `HederaSchedule`. `scheduleCall` does not revert; it returns a response code (22 is
/// SUCCESS) and `address(0)` on failure.
interface IHederaScheduleService {
    /// @notice Schedules `to.call{value}(callData)` at `expirySecond`, paid by the caller.
    /// @param to The contract to call.
    /// @param expirySecond Unix second of execution. At most 62 days ahead.
    /// @param gasLimit Gas for the scheduled call. Hedera charges at least 80% of it.
    /// @param value Tinybars sent with the call.
    /// @param callData The call data.
    /// @return responseCode The Hedera response code.
    /// @return scheduleAddress The schedule's address, `address(0)` on failure.
    function scheduleCall(
        address to,
        uint256 expirySecond,
        uint256 gasLimit,
        uint64 value,
        bytes memory callData
    ) external returns (int64 responseCode, address scheduleAddress);

    /// @notice Deletes a pending schedule that the caller created.
    /// @param scheduleAddress The schedule.
    /// @return responseCode The Hedera response code.
    function deleteSchedule(
        address scheduleAddress
    ) external returns (int64 responseCode);

    /// @notice Whether `expirySecond` can take one more call with `gasLimit`.
    /// @param expirySecond The Unix second.
    /// @param gasLimit The gas limit.
    /// @return hasCapacity False when the second is full, in the past or too far ahead.
    function hasScheduleCapacity(
        uint256 expirySecond,
        uint256 gasLimit
    ) external view returns (bool hasCapacity);
}
