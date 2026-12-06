// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {StdInvariant} from "forge-std/StdInvariant.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {Pooling} from "src/libraries/Pooling.sol";
import {PoolingHandler} from "test/invariant/PoolingHandler.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultPoolingInvariantTest
/// @notice The NAV and payout invariants of docs/TESTING.md section 3 (spec vault-pooling).
/// The vault holds only native HBAR here, so NAV is its balance and every number can be
/// checked exactly.
contract MercVaultPoolingInvariantTest is StdInvariant, VaultTestBase {
    PoolingHandler internal handler;
    address internal token;

    function setUp() public override {
        super.setUp();
        vault = _newVault();
        vm.deal(guardian, 10e8);
        vm.prank(guardian);
        token = vault.createShareToken{value: 10e8}(
            hex"02aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899"
        );
        IMercVault.Limits memory l = vault.limits();
        l.depositCap = type(uint128).max;
        vm.prank(guardian);
        vault.setLimits(l);
        handler = new PoolingHandler(vault, token, guardian);
        for (uint256 i = 0; i < 3; ++i) {
            MockHTS(HTS).setKyc(token, handler.actors(i), true);
        }
        targetContract(address(handler));
        bytes4[] memory selectors = new bytes4[](5);
        selectors[0] = PoolingHandler.deposit.selector;
        selectors[1] = PoolingHandler.requestWithdraw.selector;
        selectors[2] = PoolingHandler.settle.selector;
        selectors[3] = PoolingHandler.gift.selector;
        selectors[4] = PoolingHandler.lose.selector;
        targetSelector(FuzzSelector({addr: address(handler), selectors: selectors}));
    }

    /// The handler reaches the real paths, so the invariants do not hold on a vault that only
    /// reverts. Drives 400 pseudo-random calls, then checks every invariant.
    function test_handlerExploresRealPaths() external {
        for (uint256 i = 0; i < 400; ++i) {
            uint256 s = uint256(keccak256(abi.encode("pooling", i)));
            uint256 a = s % 8;
            if (a < 3) handler.deposit(s >> 8, s >> 16);
            else if (a < 5) handler.requestWithdraw(s >> 8, s >> 16);
            else if (a == 5) handler.settle();
            else if (a == 6) handler.gift(s >> 8);
            else if (i % 40 == 0) handler.lose(s >> 8);
        }
        handler.settle();
        assertGt(handler.calls("deposit.ok"), 20, "deposits ran");
        assertGt(handler.calls("request.ok"), 20, "requests ran");
        assertGt(handler.calls("settle.ok"), 10, "settles ran");
        assertGt(handler.totalOut(), 0, "something was paid");
        this.invariant_noHbarAppearsOrVanishes();
        this.invariant_sharesNeverClaimMoreThanNav();
        this.invariant_lockedSharesAreHeldByTheVault();
        this.invariant_supplyNeverReturnsToZero();
        this.invariant_priceOnlyFallsAfterALoss();
        this.invariant_holdersGainOnlyFromGifts();
    }

    /// Review finding (ops review): the price check was switched off for good by the first loss.
    /// After a loss, a price fall that no loss explains must still be flagged.
    function test_handlerKeepsWatchingThePriceAfterALoss() external {
        handler.deposit(0, 10_000e8);
        handler.lose(1000e8);
        handler.gift(0);
        assertFalse(handler.priceFellWithoutLoss(), "a loss explains its own fall");
        vm.deal(address(vault), address(vault).balance - 500e8); // a silent fall
        handler.gift(0);
        assertTrue(handler.priceFellWithoutLoss(), "the unexplained fall is caught");
    }

    /// The vault balance is exactly what came in, was given, was lost and went out.
    function invariant_noHbarAppearsOrVanishes() public view {
        assertEq(
            address(vault).balance,
            handler.totalIn() + handler.gifts() - handler.losses() - handler.totalOut()
        );
    }

    /// Outstanding shares, valued at the share price, never claim more than NAV.
    function invariant_sharesNeverClaimMoreThanNav() public view {
        uint256 supply = IERC20(token).totalSupply();
        if (supply == 0) return;
        assertLe(supply * vault.sharePrice() / 1e8, vault.nav());
        assertEq(vault.nav(), address(vault).balance, "only native HBAR is held");
    }

    /// Every locked share sits in the vault until settle burns it. The dead shares of the first
    /// deposit sit there too.
    function invariant_lockedSharesAreHeldByTheVault() public view {
        uint256 dead = IERC20(token).totalSupply() == 0 ? 0 : Pooling.DEAD_SHARES;
        assertEq(IERC20(token).balanceOf(address(vault)), handler.lockedShares() + dead);
    }

    /// Once the first deposit is in, the supply never falls below the dead shares, so the pool is
    /// never empty again.
    function invariant_supplyNeverReturnsToZero() public view {
        if (handler.calls("deposit.ok") == 0) return;
        assertGe(IERC20(token).totalSupply(), Pooling.DEAD_SHARES);
    }

    /// Deposits and payouts round in the vault's favour, so the price never falls by itself.
    function invariant_priceOnlyFallsAfterALoss() public view {
        assertFalse(handler.priceFellWithoutLoss());
    }

    /// Holders together never take out more than they put in plus what was given to the vault.
    function invariant_holdersGainOnlyFromGifts() public view {
        assertLe(handler.totalOut(), handler.totalIn() + handler.gifts());
    }
}
