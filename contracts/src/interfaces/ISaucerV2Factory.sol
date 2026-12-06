// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title ISaucerV2Factory
/// @author Merc
/// @notice The one SaucerSwap V2 factory function Merc reads (mainnet factory 0.0.3948369).
/// @dev `mintFee` is the HBAR fee of `mint` and `increaseLiquidity` in US tinycents. Convert it
/// to tinybars at the network exchange rate (`IHederaExchangeRate`).
///
/// Imports: none.
/// Exports: `ISaucerV2Factory`.
/// Functions: `mintFee`.
interface ISaucerV2Factory {
    /// @notice The fee a new position or an increase of liquidity pays, in US tinycents.
    /// @return tinycents The fee in tinycents (1e-8 US cent).
    function mintFee() external view returns (uint256 tinycents);
}
