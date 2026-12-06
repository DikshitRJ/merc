// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title MockExchangeRate
/// @notice Stand-in for the Hedera exchange rate system contract at 0x168.
/// @dev Etch it at 0x168. Storage starts empty after `vm.etch`, so a zero rate means the default
/// of 464,000,000 tinycents per HBAR (about 0.046 US dollars), which makes the SaucerSwap mint fee
/// of 500,000,000 tinycents about 1.08 HBAR, as on mainnet.
///
/// Imports: none.
/// Exports: `MockExchangeRate`.
/// Functions: `setRate`, `tinycentsToTinybars`, `tinybarsToTinycents`.
contract MockExchangeRate {
    /// Default tinycents in one HBAR (1e8 tinybars).
    uint256 internal constant DEFAULT_RATE = 464_000_000;

    /// Tinycents per HBAR; zero selects the default.
    uint256 public tinycentsPerHbar;

    /// @notice Test helper: sets the exchange rate.
    /// @param rate Tinycents per HBAR.
    function setRate(
        uint256 rate
    ) external {
        tinycentsPerHbar = rate;
    }

    /// @notice Converts tinycents to tinybars at the current rate, rounded down.
    /// @param tinycents Amount in tinycents.
    /// @return tinybars Amount in tinybars.
    function tinycentsToTinybars(
        uint256 tinycents
    ) external view returns (uint256 tinybars) {
        return tinycents * 1e8 / _rate();
    }

    /// @notice Converts tinybars to tinycents at the current rate, rounded down.
    /// @param tinybars Amount in tinybars.
    /// @return tinycents Amount in tinycents.
    function tinybarsToTinycents(
        uint256 tinybars
    ) external view returns (uint256 tinycents) {
        return tinybars * _rate() / 1e8;
    }

    /// @notice The rate in use.
    /// @return Tinycents per HBAR.
    function _rate() internal view returns (uint256) {
        return tinycentsPerHbar == 0 ? DEFAULT_RATE : tinycentsPerHbar;
    }
}
