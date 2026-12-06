// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";
import {VaultTestBase} from "test/utils/VaultTestBase.sol";

/// @title MercVaultRfqTest
/// @notice fillQuote and quoteDigest (spec vault-rfq-hedge: quote settlement).
/// @dev The signer is a second agent key that the guardian adds, so the tests can sign with
/// `vm.sign`. The vault holds native HBAR (tinybars) to pay for HBARX.
contract MercVaultRfqTest is VaultTestBase {
    uint256 internal constant HBAR_FUND = 5_000_000e8;
    uint256 internal constant AMOUNT = 25_000e8;
    uint128 internal constant PRICE = 128_000_000;
    uint128 internal constant BOUND = 129_000_000; // RATE - minMargin
    uint64 internal constant NONCE = 1;

    uint256 internal signerKey;
    address internal signer;
    address internal seller = makeAddr("seller");

    function setUp() public override {
        super.setUp();
        (signer, signerKey) = makeAddrAndKey("rfq-agent");
        bytes32 role = vault.AGENT_ROLE();
        vm.prank(guardian);
        vault.grantRole(role, signer);
        vm.deal(address(vault), HBAR_FUND);
        hbarx.mint(seller, 1_000_000e8);
        vm.prank(address(0xdead)); // keeps the total supply, so rho stays 1.12
        xsauce.transfer(seller, 100_000e6);
        vm.startPrank(seller);
        hbarx.approve(address(vault), type(uint256).max);
        xsauce.approve(address(vault), type(uint256).max);
        vm.stopPrank();
    }

    // ---------------------------------------------------------------- helpers

    function _quote() internal view returns (IMercVault.Quote memory) {
        return IMercVault.Quote({
            seller: seller,
            token: address(hbarx),
            amount: AMOUNT,
            price: PRICE,
            bound: BOUND,
            nonce: NONCE,
            expiry: uint64(block.timestamp + 60),
            proofHash: PROOF
        });
    }

    function _sign(
        IMercVault.Quote memory q,
        uint256 key
    ) internal view returns (bytes memory) {
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(key, vault.quoteDigest(q));
        return abi.encodePacked(r, s, v);
    }

    function _fill(
        IMercVault.Quote memory q
    ) internal returns (uint256) {
        bytes memory sig = _sign(q, signerKey);
        vm.prank(seller);
        return vault.fillQuote(q, sig);
    }

    // ---------------------------------------------------------------- settlement

    function test_fillQuote_paysHbarForHbarx() external {
        IMercVault.Quote memory q = _quote();
        bytes32 digest = vault.quoteDigest(q);
        vm.expectEmit(address(vault));
        emit IMercVault.QuoteFilled(digest, seller, address(hbarx), AMOUNT, PRICE, PROOF);
        uint256 paid = _fill(q);
        assertEq(paid, 32_000e8, "25000 * 1.28");
        assertEq(seller.balance, 32_000e8);
        assertEq(address(vault).balance, HBAR_FUND - 32_000e8);
        assertEq(hbarx.balanceOf(seller), 1_000_000e8 - AMOUNT);
        assertEq(hbarx.balanceOf(address(vault)), 1_000_000e8 + AMOUNT);
        assertTrue(vault.nonceUsed(NONCE));
    }

    function test_fillQuote_paysSauceForXsauce() external {
        IMercVault.Quote memory q = _quote();
        q.token = address(xsauce);
        q.amount = 1000e6;
        q.price = 111_000_000;
        q.bound = 111_000_000; // RHO 1.12 - 0.01
        uint256 before = sauce.balanceOf(seller);
        assertEq(_fill(q), 1110e6);
        assertEq(sauce.balanceOf(seller) - before, 1110e6);
        assertEq(xsauce.balanceOf(seller), 99_000e6);
    }

    /// amount * price / 1e8 rounds down.
    function test_fillQuote_roundsDown() external {
        IMercVault.Quote memory q = _quote();
        q.amount = 3;
        q.price = 128_000_001;
        assertEq(_fill(q), 3); // 3.84 -> 3
    }

    function testFuzz_fillQuote_paidIsFloor(
        uint64 amount,
        uint128 price
    ) external {
        amount = uint64(bound(amount, 1, 30_000e8));
        price = uint128(bound(price, 1, BOUND));
        IMercVault.Quote memory q = _quote();
        q.amount = amount;
        q.price = price;
        assertEq(_fill(q), (uint256(amount) * price) / 1e8);
    }

    /// Scenario: Replay.
    function test_fillQuote_secondFillRevertsWithNonceUsed() external {
        IMercVault.Quote memory q = _quote();
        _fill(q);
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.QuoteNonceUsed.selector, NONCE));
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    /// Scenario: Expired quote.
    function test_fillQuote_revertsAfterExpiry() external {
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.warp(q.expiry + 1);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.QuoteExpired.selector, q.expiry));
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_worksAtTheExpirySecond() external {
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.warp(q.expiry);
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    // ---------------------------------------------------------------- authorization

    function test_fillQuote_revertsForWrongSigner() external {
        IMercVault.Quote memory q = _quote();
        (, uint256 otherKey) = makeAddrAndKey("not-an-agent");
        bytes memory sig = _sign(q, otherKey);
        vm.expectRevert(IMercVault.QuoteNotAuthorized.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsForGarbageSignature() external {
        IMercVault.Quote memory q = _quote();
        vm.expectRevert(IMercVault.QuoteNotAuthorized.selector);
        vm.prank(seller);
        vault.fillQuote(q, hex"1234");
    }

    function test_fillQuote_revertsWhenCallerIsNotTheSeller() external {
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(IMercVault.QuoteNotAuthorized.selector);
        vm.prank(stranger);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsWhenAFieldChangedAfterSigning() external {
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        q.amount += 1;
        vm.expectRevert(IMercVault.QuoteNotAuthorized.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    // ---------------------------------------------------------------- price and limits

    function test_fillQuote_revertsWhenPriceAboveBound() external {
        IMercVault.Quote memory q = _quote();
        q.price = BOUND + 1;
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.QuotePriceTooHigh.selector, BOUND + 1, BOUND)
        );
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsWhenBoundLeavesLessThanMinMargin() external {
        IMercVault.Quote memory q = _quote();
        q.bound = BOUND + 1; // rate - minMargin is BOUND
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.QuotePriceTooHigh.selector, BOUND + 1, BOUND)
        );
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsWhenSizeAboveGuardianLimit() external {
        IMercVault.Quote memory q = _quote();
        q.amount = 40_000e8; // 40000 * 1.30 = 52000 > 50000
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(
            abi.encodeWithSelector(IMercVault.SizeAboveLimit.selector, 52_000e8, 50_000e8)
        );
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsForZeroAmount() external {
        IMercVault.Quote memory q = _quote();
        q.amount = 0;
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(IMercVault.ZeroAmount.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsForUnknownToken() external {
        IMercVault.Quote memory q = _quote();
        q.token = address(sauce);
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.TokenNotEnabled.selector, sauce));
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsWhileBuySideIsPaused() external {
        vm.prank(agent);
        vault.pullBuySide(address(hbarx));
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(abi.encodeWithSelector(IMercVault.BuySidePaused.selector, hbarx));
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsAfterEmergencyStop() external {
        vm.prank(guardian);
        vault.emergencyStop();
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(IMercVault.VaultStopped.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsWhenInventoryWouldPassTheNavShare() external {
        IMercVault.Limits memory l = vault.limits();
        l.inventoryNavBps = 1000; // the vault holds about 18% in HBARX and xSAUCE already
        vm.prank(guardian);
        vault.setLimits(l);
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectPartialRevert(IMercVault.InventoryCapExceeded.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
        assertFalse(vault.nonceUsed(NONCE));
    }

    function test_fillQuote_revertsAfterTheDailyLossLimit() external {
        vm.prank(guardian);
        vault.settle(); // the loss basis is the NAV now
        vm.deal(address(vault), HBAR_FUND - 200_000e8); // about 2.7% of NAV, limit is 2%
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectPartialRevert(IMercVault.DailyLossExceeded.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
        vm.deal(address(vault), HBAR_FUND - 100_000e8); // 1.4%: inside the limit
        vm.prank(seller);
        vault.fillQuote(q, sig);
        assertTrue(vault.nonceUsed(NONCE));
    }

    function test_fillQuote_revertsWhenNavCannotBeRead() external {
        saucePool.setOracleFails(true);
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(IMercVault.NavUnavailable.selector);
        vm.prank(seller);
        vault.fillQuote(q, sig);
    }

    function test_fillQuote_revertsWhenVaultHasNoHbarToPay() external {
        // Less HBARX and no native HBAR keep the NAV share of the inventory within its limit.
        vm.deal(address(vault), 0);
        hbarx.burn(address(vault), 900_000e8);
        IMercVault.Quote memory q = _quote();
        bytes memory sig = _sign(q, signerKey);
        vm.expectRevert(
            abi.encodeWithSelector(MercVault.NativeTransferFailed.selector, seller, 32_000e8)
        );
        vm.prank(seller);
        vault.fillQuote(q, sig);
        assertFalse(vault.nonceUsed(NONCE), "revert undoes the nonce");
    }

    // ---------------------------------------------------------------- EIP-712

    function test_typehashesMatchTheDocs() external view {
        assertEq(
            vault.DOMAIN_TYPEHASH(),
            0x8b73c3c69bb8fe3d512ecc4cf759cc79239f7b179b0ffacaa9a75d522b39400f
        );
        assertEq(
            vault.QUOTE_TYPEHASH(),
            0xf22461b08f1473a7bcf6c09200dd39a1db5be526bab9d8977e6c8ad59d0fd08f
        );
    }

    /// Shared test vector. The agent (Rust, sign_quote) must produce the same digest. The same
    /// values are in openspec/changes/m5-rfq-and-hedge/agents/eip712-quote-vector.json.
    function test_quoteDigest_matchesTheSharedVector() external {
        address fixedVault = address(0x00000000000000000000000000000000000cAFe5);
        MercVault impl = new MercVault();
        deployCodeTo(
            "ERC1967Proxy.sol:ERC1967Proxy",
            abi.encode(
                address(impl),
                abi.encodeCall(
                    MercVault.initialize, (agent, guardian, _limits(), address(npm), lpNft)
                )
            ),
            fixedVault
        );
        vm.chainId(296);
        IMercVault.Quote memory q = IMercVault.Quote({
            seller: 0x1111111111111111111111111111111111111111,
            token: 0x00000000000000000000000000000000000cbA44,
            amount: 2_500_000_000_000,
            price: 128_000_000,
            bound: 129_000_000,
            nonce: 7,
            expiry: 1_765_000_600,
            proofHash: 0x00000000000000000000000000000000000000000000000000000000000000aa
        });
        assertEq(
            MercVault(payable(fixedVault)).quoteDigest(q),
            0x577a4f4e242b88f2bec1d3cbb6a60a58d47e4dc6780482372c62db344db741ee
        );
        // Test key 1 gives the signature in the vector file (RFC 6979, so it is stable).
        (uint8 v, bytes32 r, bytes32 s) = vm.sign(1, MercVault(payable(fixedVault)).quoteDigest(q));
        assertEq(
            abi.encodePacked(r, s, v),
            hex"4fe7208a24e16e7ac1654bf989b8384e1cfafb911ddfe35912cdf22118f4d244445ce8ef88e236cffec9920c5a4da7b4489bad157c7a50b10115eb7406ecc2451c"
        );
    }
}
