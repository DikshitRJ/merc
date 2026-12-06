// SPDX-License-Identifier: Apache-2.0
pragma solidity 0.8.30;

/// @title IHederaExchangeRate
/// @author Merc
/// @notice The Hedera exchange rate system contract at 0x168 (HIP-475).
/// @dev It converts between US tinycents and tinybars at the rate of the current consensus time.
/// A call inside one transaction always sees the same rate.
///
/// Imports: none.
/// Exports: `IHederaExchangeRate`.
/// Functions: `tinycentsToTinybars`, `tinybarsToTinycents`.
interface IHederaExchangeRate {
    /// @notice Converts tinycents to tinybars.
    /// @param tinycents Amount in tinycents.
    /// @return tinybars Amount in tinybars.
    function tinycentsToTinybars(
        uint256 tinycents
    ) external returns (uint256 tinybars);

    /// @notice Converts tinybars to tinycents.
    /// @param tinybars Amount in tinybars.
    /// @return tinycents Amount in tinycents.
    function tinybarsToTinycents(
        uint256 tinybars
    ) external returns (uint256 tinycents);
}
