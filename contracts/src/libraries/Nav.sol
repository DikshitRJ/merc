// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {FixedPoint} from "./FixedPoint.sol";
import {RangeMath} from "./RangeMath.sol";

/// @title Nav
/// @author Merc
/// @notice Pure math for the vault value (NAV), the mHBAR share price, share minting and the
/// performance fee.
/// @dev Every function rounds against the caller who profits: asset values and payouts round
/// down, shares minted round down. Share price is NAV per share, 1e8 scale. Shares and NAV both
/// have 8 decimals, so a first deposit of `d` tinybars mints `d` share units. Matches the
/// formulas in docs/contracts/MercVault.md section 6. Nothing here reads state.
library Nav {
    /// @notice Share price while no share exists: 1.00.
    uint256 internal constant PAR = FixedPoint.PRICE_SCALE;
    /// @notice 2^96, the scale of a sqrt price.
    uint256 private constant Q96 = 2 ** 96;

    /// @notice Underlying (or HBAR) value of `amount` of a token at its redemption value.
    /// @param amount Token base units.
    /// @param rate Redemption value, 1e8.
    /// @return Value in the token's underlying base units, rounded down.
    function valueAt(
        uint256 amount,
        uint256 rate
    ) internal pure returns (uint256) {
        return FixedPoint.mulDivDown(amount, rate, FixedPoint.PRICE_SCALE);
    }

    /// @notice NAV per share.
    /// @param nav Vault value, tinybars.
    /// @param supply Shares in circulation (including shares locked in the withdraw queue).
    /// @return price NAV per share, 1e8, rounded down. `PAR` while there is no share.
    function sharePrice(
        uint256 nav,
        uint256 supply
    ) internal pure returns (uint256 price) {
        if (supply == 0) return PAR;
        return FixedPoint.mulDivDown(nav, FixedPoint.PRICE_SCALE, supply);
    }

    /// @notice Shares minted for a deposit: `d * supply / nav`, or `d` for the first deposit.
    /// @param deposit Deposit, tinybars.
    /// @param navBefore Vault value before the deposit, tinybars. Must not be zero when
    /// `supply` is not zero.
    /// @param supply Shares in circulation.
    /// @return Shares, rounded down.
    function sharesFor(
        uint256 deposit,
        uint256 navBefore,
        uint256 supply
    ) internal pure returns (uint256) {
        if (supply == 0) return deposit;
        return FixedPoint.mulDivDown(deposit, supply, navBefore);
    }

    /// @notice Entry price after a holder adds `shares` bought at `price` to `held` shares
    /// bought at `oldEntry`. A weighted average, rounded down so the fee never shrinks.
    /// @param held Shares the holder already has (free and locked).
    /// @param oldEntry Their entry price, 1e8. Zero counts as `PAR`.
    /// @param shares Shares just bought.
    /// @param price Price paid, 1e8.
    /// @return Weighted entry price, 1e8.
    function blendEntry(
        uint256 held,
        uint256 oldEntry,
        uint256 shares,
        uint256 price
    ) internal pure returns (uint256) {
        if (held == 0) return price;
        if (oldEntry == 0) oldEntry = PAR;
        return (held * oldEntry + shares * price) / (held + shares);
    }

    /// @notice Payout of a redeemed batch of shares.
    /// @dev The fee is `feeBps` of the gain per share above the entry price. A holder with no
    /// entry price pays from `PAR`.
    /// @param shares Shares redeemed.
    /// @param price Share price now, 1e8.
    /// @param entry Holder's entry price, 1e8. Zero counts as `PAR`.
    /// @param feeBps Performance fee in basis points.
    /// @return gross `shares * price`, tinybars, rounded down.
    /// @return fee Performance fee kept, tinybars, rounded down.
    function payout(
        uint256 shares,
        uint256 price,
        uint256 entry,
        uint256 feeBps
    ) internal pure returns (uint256 gross, uint256 fee) {
        gross = FixedPoint.mulDivDown(shares, price, FixedPoint.PRICE_SCALE);
        if (entry == 0) entry = PAR;
        if (price > entry) {
            uint256 gain = FixedPoint.mulDivDown(shares, price - entry, FixedPoint.PRICE_SCALE);
            fee = FixedPoint.mulDivDown(gain, feeBps, FixedPoint.BPS);
        }
    }

    /// @notice Loss since the start of the settle period and the largest loss allowed.
    /// @param startNav NAV at the start of the period. Zero means no basis yet.
    /// @param nav NAV now.
    /// @param lossBps Daily loss limit in basis points.
    /// @return loss Loss in tinybars, 0 for a gain.
    /// @return cap Largest loss allowed, tinybars, rounded down.
    function dailyLoss(
        uint256 startNav,
        uint256 nav,
        uint256 lossBps
    ) internal pure returns (uint256 loss, uint256 cap) {
        loss = startNav > nav ? startNav - nav : 0;
        cap = FixedPoint.mulDivDown(startNav, lossBps, FixedPoint.BPS);
    }

    /// @notice Token and underlying amounts a V3 position holds at a pool price.
    /// @dev Standard concentrated-liquidity math, rounded down. A price below the range gives
    /// token0 only, a price above it gives token1 only.
    /// @param sqrtPriceX96 Pool sqrt price, Q64.96.
    /// @param tickLower Lower tick of the range.
    /// @param tickUpper Upper tick of the range.
    /// @param liquidity The position's liquidity.
    /// @return amount0 Token0 base units.
    /// @return amount1 Token1 base units.
    function positionAmounts(
        uint160 sqrtPriceX96,
        int24 tickLower,
        int24 tickUpper,
        uint128 liquidity
    ) internal pure returns (uint256 amount0, uint256 amount1) {
        uint160 sa = RangeMath.sqrtPriceAtTick(tickLower);
        uint160 sb = RangeMath.sqrtPriceAtTick(tickUpper);
        if (sa >= sb || liquidity == 0) return (0, 0);
        if (sqrtPriceX96 <= sa) {
            amount0 = _amount0(sa, sb, liquidity);
        } else if (sqrtPriceX96 < sb) {
            amount0 = _amount0(sqrtPriceX96, sb, liquidity);
            amount1 = _amount1(sa, sqrtPriceX96, liquidity);
        } else {
            amount1 = _amount1(sa, sb, liquidity);
        }
    }

    /// @notice Token0 amount between two sqrt prices: `L * 2^96 * (b - a) / b / a`.
    /// @param a Lower sqrt price.
    /// @param b Upper sqrt price.
    /// @param liquidity The liquidity.
    /// @return Token0 base units, rounded down.
    function _amount0(
        uint160 a,
        uint160 b,
        uint128 liquidity
    ) private pure returns (uint256) {
        return
            FixedPoint.mulDivDown(FixedPoint.mulDivDown(uint256(liquidity) * Q96, b - a, b), 1, a);
    }

    /// @notice Token1 amount between two sqrt prices: `L * (b - a) / 2^96`.
    /// @param a Lower sqrt price.
    /// @param b Upper sqrt price.
    /// @param liquidity The liquidity.
    /// @return Token1 base units, rounded down.
    function _amount1(
        uint160 a,
        uint160 b,
        uint128 liquidity
    ) private pure returns (uint256) {
        return FixedPoint.mulDivDown(liquidity, b - a, Q96);
    }
}
