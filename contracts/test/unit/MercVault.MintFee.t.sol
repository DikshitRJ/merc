// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {SaucerV2Adapter} from "src/adapters/SaucerV2Adapter.sol";
import {INonfungiblePositionManager as INpm} from "src/interfaces/INonfungiblePositionManager.sol";
import {SaucerMintFee} from "src/libraries/SaucerMintFee.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultMintFeeTest
/// @notice Every SaucerSwap V2 mint needs an HBAR fee (issue 77). The vault reads the factory's
/// `mintFee`, converts it through the exchange rate system contract 0x168, sends it with
/// `multicall([mint, refundETH])` and gets the excess back. The mock position manager refuses a
/// mint without the fee, as the real one does (`MF`).
///
/// Imports: the adapter and fee library errors, and the vault test base.
/// Exports: `MercVaultMintFeeTest`.
/// Functions: one test per scenario of the mint-fee requirement.
contract MercVaultMintFeeTest is VaultTestBase {
    /// The exact fee in tinybars at the mock rate: 500,000,000 tinycents at 464,000,000 per HBAR,
    /// rounded down.
    uint256 internal constant FEE = 107_758_620;
    /// The fee for 1,000,000,000 tinycents (or half the tinycents per HBAR), rounded down.
    uint256 internal constant FEE_DOUBLE = 215_517_241;

    /// A band placement pays the fee and gets the excess back, so the net cost is the exact fee.
    function test_placeBandCostsExactlyTheMintFee() external {
        uint256 before = address(vault).balance;
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        assertEq(npm.lastFee(), FEE, "the mock charged the converted fee");
        assertEq(before - address(vault).balance, FEE, "the vault paid the fee and no more");
        assertEq(address(npm).balance, 0, "the position manager keeps no excess");
        assertEq(npm.FEE_SINK().balance, FEE, "the fee went to the fee sink");
        (uint256 buyId,) = _positions(address(hbarx));
        assertGt(_liquidity(buyId), 0);
    }

    /// Two bands are two mints, so two fees.
    function test_twoBandsPayTwoFees() external {
        uint256 before = address(vault).balance;
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _hbarxSell(), PROOF);
        assertEq(before - address(vault).balance, 2 * FEE);
        assertEq(npm.feesPaid(), 2 * FEE);
    }

    /// A band with no amount mints nothing and pays nothing.
    function test_noBandPaysNoFee() external {
        uint256 before = address(vault).balance;
        vm.prank(agent);
        vault.setBands(address(hbarx), _noBand(), _noBand(), PROOF);
        assertEq(address(vault).balance, before);
    }

    /// A recenter replaces the bands, so it pays the fee again.
    function test_recenterPaysTheFeeAgain() external {
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        uint256 before = address(vault).balance;
        stader.setRate(131_000_000);
        _setPoolPrice(hbarxPool, address(hbarx), 131_000_000);
        vm.prank(agent);
        vault.recenter(address(hbarx));
        assertEq(before - address(vault).balance, FEE);
    }

    /// The fee follows the exchange rate: at half the tinycents per HBAR it is twice as many
    /// tinybars.
    function test_feeFollowsTheExchangeRate() external {
        (bool ok,) = EXCHANGE_RATE.call(abi.encodeWithSignature("setRate(uint256)", 232_000_000));
        assertTrue(ok);
        uint256 before = address(vault).balance;
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        assertEq(before - address(vault).balance, FEE_DOUBLE);
    }

    /// The factory's fee in tinycents is read on every placement, so a change applies at once.
    function test_feeFollowsTheFactoryFee() external {
        npm.setMintFee(1_000_000_000);
        uint256 before = address(vault).balance;
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        assertEq(before - address(vault).balance, FEE_DOUBLE);
    }

    /// A vault with less HBAR than the fee (and margin) refuses with a clear error.
    function test_missingHbarRevertsWithAClearError() external {
        vm.deal(address(vault), FEE - 1);
        uint256 needed = SaucerMintFee.withMargin(FEE);
        vm.expectRevert(
            abi.encodeWithSelector(
                SaucerV2Adapter.SaucerV2AdapterNoHbarForFee.selector, needed, FEE - 1
            )
        );
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
    }

    /// The balance must cover the margin too, because the position manager checks the sent value.
    function test_exactFeeWithoutMarginIsNotEnough() external {
        vm.deal(address(vault), FEE);
        vm.expectPartialRevert(SaucerV2Adapter.SaucerV2AdapterNoHbarForFee.selector);
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
    }

    /// With no exchange rate contract the vault cannot price the fee and refuses.
    function test_missingExchangeRateRevertsWithAClearError() external {
        vm.etch(EXCHANGE_RATE, "");
        vm.expectPartialRevert(SaucerMintFee.SaucerMintFeeUnavailable.selector);
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
    }

    /// NAV counts native HBAR, so a placement lowers it by the fee and nothing else.
    function test_navFallsByTheFee() external {
        uint256 before = vault.nav();
        vm.prank(agent);
        vault.setBands(address(hbarx), _hbarxBuy(), _noBand(), PROOF);
        assertApproxEqAbs(before - vault.nav(), FEE, 2, "NAV falls by the fee");
    }

    /// The mock refuses a mint that does not carry the fee, as the real manager does.
    function test_mockPositionManagerRefusesAMintWithoutTheFee() external {
        vm.expectRevert(bytes("MF"));
        npm.mint(
            INpm.MintParams(
                address(hbarx),
                address(whbar),
                1500,
                -300,
                -30,
                0,
                1e8,
                0,
                0,
                address(this),
                block.timestamp
            )
        );
    }
}
