// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IHederaExchangeRate} from "../interfaces/IHederaExchangeRate.sol";
import {INonfungiblePositionManager as Npm} from "../interfaces/INonfungiblePositionManager.sol";
import {ISaucerV2Factory} from "../interfaces/ISaucerV2Factory.sol";
import {FixedPoint} from "./FixedPoint.sol";

/// @title SaucerMintFee
/// @author Merc
/// @notice Prices the HBAR fee of a SaucerSwap V2 `mint` in tinybars.
/// @dev Internal functions only, so the code is part of the contract that calls it (the
/// SaucerV2Adapter, and the fork test probe). The factory returns the fee in US tinycents. The
/// exchange rate system contract at 0x168 converts it. A transaction sees one rate, so the value
/// the vault sends is at least what the position manager asks, and the position manager gives
/// the excess back with `refundETH`. The margin only covers a rounding difference.
///
/// Imports: the exchange rate, factory and position manager interfaces, and FixedPoint.
/// Exports: `SaucerMintFee` (`MARGIN_BPS`, `base`, `withMargin`, `quote`,
/// `SaucerMintFeeUnavailable`). Functions: `base`, `withMargin`, `quote`.
library SaucerMintFee {
    /// The exchange rate system contract.
    address internal constant EXCHANGE_RATE = address(0x168);

    /// Safety margin on the fee in basis points. The vault gets the excess back.
    uint256 internal constant MARGIN_BPS = 200;

    /// @notice The fee could not be read or converted.
    /// @param npm The position manager.
    error SaucerMintFeeUnavailable(address npm);

    /// @notice The fee of one mint in tinybars, as the position manager computes it.
    /// @dev Reads `factory()` from `npm`, then `mintFee()` from the factory, then converts the
    /// tinycents at 0x168. The conversion is a normal call because the system contract declares
    /// it non-view.
    /// @param npm The position manager.
    /// @return tinybars The fee in tinybars, rounded down by the system contract.
    function base(
        address npm
    ) internal returns (uint256 tinybars) {
        (bool ok, bytes memory ret) = npm.staticcall(abi.encodeCall(Npm.factory, ()));
        if (!ok || ret.length < 32) revert SaucerMintFeeUnavailable(npm);
        address factory = abi.decode(ret, (address));
        (ok, ret) = factory.staticcall(abi.encodeCall(ISaucerV2Factory.mintFee, ()));
        if (!ok || ret.length < 32) revert SaucerMintFeeUnavailable(npm);
        uint256 tinycents = abi.decode(ret, (uint256));
        (ok, ret) = EXCHANGE_RATE.call(
            abi.encodeCall(IHederaExchangeRate.tinycentsToTinybars, (tinycents))
        );
        if (!ok || ret.length < 32) revert SaucerMintFeeUnavailable(npm);
        return abi.decode(ret, (uint256));
    }

    /// @notice Adds the safety margin to a fee, rounded up.
    /// @param fee The fee in tinybars.
    /// @return The fee plus `MARGIN_BPS`.
    function withMargin(
        uint256 fee
    ) internal pure returns (uint256) {
        return fee + FixedPoint.mulDivUp(fee, MARGIN_BPS, FixedPoint.BPS);
    }

    /// @notice The HBAR value to send with one mint: the fee plus the margin.
    /// @param npm The position manager.
    /// @return tinybars The value in tinybars.
    function quote(
        address npm
    ) internal returns (uint256 tinybars) {
        return withMargin(base(npm));
    }
}
