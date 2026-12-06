// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title MockHSS
/// @notice HIP-1215 schedule service stand-in etched at 0x16b. Records scheduled calls; tests
/// run them with `vm.prank(payer)` at their second.
contract MockHSS {
    struct Scheduled {
        address to;
        uint256 second;
        uint256 gasLimit;
        uint64 value;
        bytes data;
        address payer;
        bool deleted;
    }

    mapping(address schedule => Scheduled) internal _scheduled;
    mapping(uint256 second => bool) public full;
    address public last;
    uint256 public count;
    int64 public scheduleCode;
    int64 public deleteCode;

    function setScheduleCode(
        int64 code
    ) external {
        scheduleCode = code;
    }

    function setDeleteCode(
        int64 code
    ) external {
        deleteCode = code;
    }

    function setFull(
        uint256 second,
        bool isFull
    ) external {
        full[second] = isFull;
    }

    function hasScheduleCapacity(
        uint256 second,
        uint256
    ) external view returns (bool) {
        return !full[second] && second > block.timestamp && second <= block.timestamp + 62 days;
    }

    function scheduleCall(
        address to,
        uint256 second,
        uint256 gasLimit,
        uint64 value,
        bytes memory data
    ) external returns (int64, address) {
        if (scheduleCode != 0) return (scheduleCode, address(0));
        if (to == address(0)) return (int64(16), address(0)); // INVALID_CONTRACT_ID
        count += 1;
        address schedule = address(uint160(0x5C4ED000 + count));
        _scheduled[schedule] = Scheduled(to, second, gasLimit, value, data, msg.sender, false);
        last = schedule;
        return (22, schedule);
    }

    function deleteSchedule(
        address schedule
    ) external returns (int64) {
        if (deleteCode != 0) return deleteCode;
        Scheduled storage s = _scheduled[schedule];
        if (s.to == address(0) || s.deleted || s.payer != msg.sender) return 201; // INVALID_SCHEDULE_ID
        s.deleted = true;
        return 22;
    }

    function get(
        address schedule
    ) external view returns (Scheduled memory) {
        return _scheduled[schedule];
    }
}
