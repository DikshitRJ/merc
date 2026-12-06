// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {Test} from "forge-std/Test.sol";
import {TestnetBase} from "script/TestnetBase.sol";
import {TestnetSell} from "script/TestnetSell.s.sol";
import {TestnetSetup} from "script/TestnetSetup.s.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {TestnetStader} from "src/testnet/TestnetStader.sol";
import {MockCallRecorder} from "test/mocks/MockCallRecorder.sol";
import {MockHTS} from "test/mocks/MockHTS.sol";

/// @title TestnetScriptsTest
/// @notice The testnet setup and seller scripts: the chain guard, the pure helpers, and the
/// calls each step sends, checked on the mock HTS and on call recorders etched at the SaucerSwap
/// testnet addresses. No transaction leaves the test.
contract TestnetScriptsTest is Test {
    address internal constant HTS = address(0x167);
    address internal constant NPM = address(uint160(1_308_184));
    address internal constant FACTORY = address(uint160(1_197_038));
    address internal constant LP_NFT = address(uint160(1_310_436));
    address internal constant ROUTER = address(uint160(1_414_040));
    address internal constant WHBAR_CONTRACT = address(uint160(15_057));
    address internal constant WHBAR_TOKEN = address(uint160(15_058));
    uint256 internal constant RATE = 130_000_000;

    TestnetSetup internal setup;
    TestnetSell internal sell;
    address internal stderPool = makeAddr("pool");

    function setUp() public {
        vm.warp(1_765_000_000);
        setup = new TestnetSetup();
        sell = new TestnetSell();
    }

    function _etchRecorder(
        address at
    ) internal returns (MockCallRecorder r) {
        vm.etch(at, address(new MockCallRecorder()).code);
        return MockCallRecorder(payable(at));
    }

    // ---------------------------------------------------------------- chain guard

    function test_everyStepRefusesAChainThatIsNotTestnet() external {
        uint256[3] memory chains = [uint256(295), 297, 1];
        for (uint256 i = 0; i < chains.length; ++i) {
            vm.chainId(chains[i]);
            bytes memory err = abi.encodeWithSelector(TestnetBase.NotTestnet.selector, chains[i]);
            vm.expectRevert(err);
            setup.deployStader();
            vm.expectRevert(err);
            setup.addLiquidity();
            vm.expectRevert(err);
            setup.printEnv();
            vm.expectRevert(err);
            sell.run();
        }
    }

    // ---------------------------------------------------------------- helpers

    function test_hederaId_showsTheEntityNumber() external view {
        assertEq(setup.hederaId(WHBAR_TOKEN), "0.0.15058");
        assertEq(setup.hederaId(LP_NFT), "0.0.1310436");
        assertEq(setup.hederaId(address(uint160(type(uint64).max))), "0.0.18446744073709551615");
    }

    function test_hederaId_refusesAnAddressThatIsNotAnEntityNumber() external {
        address alias_ = makeAddr("alias");
        vm.expectRevert(abi.encodeWithSelector(TestnetBase.NotLongZero.selector, alias_));
        setup.hederaId(alias_);
    }

    function test_stakeFor_roundsUpSoTheStakeMintsEnough() external view {
        assertEq(setup.stakeFor(1000e8, RATE), 1300e8);
        assertEq(setup.stakeFor(1, RATE), 2, "1 * 1.30 rounds up to 2");
        assertEq(setup.stakeFor(0, RATE), 0);
    }

    function test_poolSqrtPrice_matchesRInBothTokenOrders() external view {
        uint160 s0 = setup.poolSqrtPrice(RATE, true);
        uint160 s1 = setup.poolSqrtPrice(RATE, false);
        assertGt(s0, s1, "HBARX as token0 gives the higher pool price when R is above 1");
        assertApproxEqAbs(RangeMath.poolPrice(s0, true, false), RATE, 2);
        assertApproxEqAbs(RangeMath.poolPrice(s1, false, false), RATE, 2);
    }

    function test_wideTicks_alignToTheSpacing() external view {
        (int24 lo, int24 hi) = setup.wideTicks(30);
        assertEq(lo, -887_250);
        assertEq(hi, 887_250);
        (lo, hi) = setup.wideTicks(60);
        assertEq(lo, -887_220);
        assertEq(hi, 887_220);
    }

    function test_envLines_listTheNamesTheVaultScriptsRead() external {
        address stader = makeAddr("stader");
        address hbarx = address(uint160(8_123_456));
        string memory lines = setup.envLines(stader, hbarx, stderPool);
        assertTrue(
            vm.contains(lines, string.concat("STADER_STAKING_CONTRACT=", vm.toString(stader)))
        );
        assertTrue(vm.contains(lines, "HBARX_TOKEN_ID=0.0.8123456"));
        assertTrue(vm.contains(lines, "WHBAR_TOKEN_ID=0.0.15058"));
        assertTrue(vm.contains(lines, "SAUCE_TOKEN_ID=0.0.1183558"));
        assertTrue(vm.contains(lines, "SAUCERSWAP_V2_LP_NFT_TOKEN_ID=0.0.1310436"));
        assertTrue(
            vm.contains(
                lines, string.concat("SAUCERSWAP_V2_POOL_HBARX_WHBAR=", vm.toString(stderPool))
            )
        );
        assertTrue(vm.contains(lines, "SAUCERSWAP_V2_POSITION_MANAGER=0x"));
        // xSAUCE stays empty: no stand-in for it yet.
        assertTrue(vm.contains(lines, "\nXSAUCE_TOKEN_ID=\n"));
        assertTrue(vm.contains(lines, "\nINFINITY_POOL_CONTRACT=\n"));
        assertTrue(vm.contains(lines, "\nSAUCERSWAP_V2_POOL_XSAUCE_SAUCE=\n"));
    }

    function test_envLines_saysWhenThePoolIsMissing() external view {
        string memory lines = setup.envLines(address(1), address(uint160(8_123_456)), address(0));
        assertTrue(vm.contains(lines, "SAUCERSWAP_V2_POOL_HBARX_WHBAR=  #"));
    }

    function test_swapParams_buildsTheExactInputSingleStruct() external {
        // The selector is the one the testnet router has (checked against its bytecode).
        assertEq(
            bytes4(
                keccak256(
                    "exactInputSingle((address,address,uint24,address,uint256,uint256,uint256,uint160))"
                )
            ),
            bytes4(0x414bf389)
        );
        address me = makeAddr("me");
        bytes memory data = sell.swapCall(address(11), address(12), me, 1000, 5e8, 3e8);
        assertEq(
            data,
            abi.encodeWithSelector(
                bytes4(0x414bf389), address(11), address(12), uint24(1500), me, 1000, 5e8, 3e8, 0
            )
        );
    }

    // ---------------------------------------------------------------- step 1: deployStader

    function test_deployStader_makesTheStandInTokenAndFundsIt() external {
        vm.chainId(296);
        vm.etch(HTS, address(new MockHTS()).code);
        vm.deal(address(this), 100_000 ether);
        TestnetStader stader = TestnetStader(setup.deployStader());
        assertEq(stader.getExchangeRate(), RATE, "default R");
        assertEq(stader.delay(), 1 hours, "default delay");
        assertTrue(stader.token() != address(0), "token created");
        assertEq(MockHTS(HTS).lastToken(), stader.token());
        assertEq(MockHTS(HTS).lastValue(), 20 ether, "default creation fee, 20 HBAR in wei");
        assertEq(address(stader).balance, 1000 ether, "default funding, 1000 HBAR in wei");
        assertTrue(stader.owner() != address(0));
    }

    // ---------------------------------------------------------------- step 2: addLiquidity

    /// Stands up the recorders and a stader stub whose token sorts above WHBAR, as on testnet.
    function _liquidityRig() internal returns (MockCallRecorder stader, address hbarx) {
        vm.chainId(296);
        hbarx = address(uint160(8_123_456));
        stader = _etchRecorder(makeAddr("stader"));
        stader.set(hbarx, address(0), RATE);
        _etchRecorder(HTS);
        _etchRecorder(NPM).set(address(0), stderPool, 0);
        _etchRecorder(WHBAR_CONTRACT);
        _etchRecorder(WHBAR_TOKEN);
        _etchRecorder(hbarx);
        vm.deal(address(this), 100_000 ether);
    }

    function test_addLiquidity_sendsStakeWrapPoolApprovalsAndMint() external {
        (MockCallRecorder stader, address hbarx) = _liquidityRig();
        setup.addLiquidityFor(address(stader));

        // Defaults: 500 HBARX of liquidity, 100 HBARX to sell, R 1.30, fee 20 HBAR (weibars).
        MockCallRecorder.Call memory c = stader.callAt(0);
        assertEq(bytes4(c.data), bytes4(keccak256("stake()")));
        assertEq(c.value, 780e8 * 1e10, "600 HBARX * 1.30 in tinybars, as weibars");

        c = MockCallRecorder(payable(WHBAR_CONTRACT)).callAt(0);
        assertEq(bytes4(c.data), bytes4(keccak256("deposit()")));
        assertEq(c.value, 650e8 * 1e10, "500 HBARX * 1.30 of WHBAR");

        MockCallRecorder npm = MockCallRecorder(payable(NPM));
        assertEq(npm.count(), 3, "create pool, mint, refund");
        c = npm.callAt(0);
        assertEq(
            bytes4(c.data),
            bytes4(keccak256("createAndInitializePoolIfNecessary(address,address,uint24,uint160)"))
        );
        assertEq(c.value, 20 ether);
        (address t0, address t1, uint24 fee, uint160 sqrtP) =
            abi.decode(_args(c.data), (address, address, uint24, uint160));
        assertEq(t0, WHBAR_TOKEN, "WHBAR sorts first");
        assertEq(t1, hbarx);
        assertEq(fee, 1500);
        assertEq(sqrtP, setup.poolSqrtPrice(RATE, false));

        c = npm.callAt(1);
        assertEq(bytes4(c.data), Npm.mint.selector);
        assertEq(c.value, 20 ether);
        Npm.MintParams memory m = abi.decode(_args(c.data), (Npm.MintParams));
        assertEq(m.token0, WHBAR_TOKEN);
        assertEq(m.token1, hbarx);
        assertEq(m.fee, 1500);
        assertEq(m.tickLower, -887_250);
        assertEq(m.tickUpper, 887_250);
        assertEq(m.amount0Desired, 650e8, "WHBAR");
        assertEq(m.amount1Desired, 500e8, "HBARX");
        assertEq(m.amount0Min, 0);
        assertEq(m.amount1Min, 0);
        assertEq(m.deadline, block.timestamp + 1 hours);
        assertEq(bytes4(npm.callAt(2).data), bytes4(keccak256("refundETH()")));

        MockCallRecorder hb = MockCallRecorder(payable(hbarx));
        c = hb.callAt(0);
        assertEq(bytes4(c.data), IERC20.approve.selector);
        (address spender, uint256 amount) = abi.decode(_args(c.data), (address, uint256));
        assertEq(spender, NPM);
        assertEq(amount, 500e8);
        (spender, amount) = abi.decode(
            _args(MockCallRecorder(payable(WHBAR_TOKEN)).callAt(0).data), (address, uint256)
        );
        assertEq(spender, NPM);
        assertEq(amount, 650e8);
    }

    function test_addLiquidity_associatesTheAccountWithTheThreeTokens() external {
        (MockCallRecorder stader, address hbarx) = _liquidityRig();
        setup.addLiquidityFor(address(stader));
        MockCallRecorder hts = MockCallRecorder(payable(HTS));
        assertEq(hts.count(), 3);
        address[3] memory tokens = [hbarx, WHBAR_TOKEN, LP_NFT];
        for (uint256 i = 0; i < 3; ++i) {
            MockCallRecorder.Call memory c = hts.callAt(i);
            assertEq(bytes4(c.data), bytes4(keccak256("associateToken(address,address)")));
            (address account, address token) = abi.decode(_args(c.data), (address, address));
            assertEq(account, c.from, "the account associates itself");
            assertEq(token, tokens[i]);
        }
    }

    function test_addLiquidity_revertsWhenStaderHasNoTokenYet() external {
        vm.chainId(296);
        MockCallRecorder stader = _etchRecorder(makeAddr("stader"));
        vm.expectRevert(TestnetSetup.TokenNotCreated.selector);
        setup.addLiquidityFor(address(stader));
    }

    // ---------------------------------------------------------------- step 3: printEnv

    function test_printEnv_readsTheTokenAndThePoolFromTheChain() external {
        (MockCallRecorder stader,) = _liquidityRig();
        _etchRecorder(FACTORY).set(address(0), stderPool, 0);
        setup.printEnvFor(address(stader)); // logs the lines; it reverts if a read fails
    }

    // ---------------------------------------------------------------- the seller

    function test_sell_refusesZeroThenApprovesTheRouterAndSwaps() external {
        vm.chainId(296);
        address hbarx = address(uint160(8_123_456));
        vm.expectRevert(TestnetSell.ZeroSell.selector);
        sell.sellFor(hbarx, WHBAR_TOKEN, ROUTER, 0, 0);

        _etchRecorder(HTS);
        _etchRecorder(ROUTER);
        _etchRecorder(hbarx);
        sell.sellFor(hbarx, WHBAR_TOKEN, ROUTER, 25, 0);

        MockCallRecorder.Call memory a = MockCallRecorder(payable(hbarx)).callAt(0);
        assertEq(bytes4(a.data), IERC20.approve.selector);
        (address spender, uint256 amount) = abi.decode(_args(a.data), (address, uint256));
        assertEq(spender, ROUTER);
        assertEq(amount, 25e8);

        MockCallRecorder.Call memory s = MockCallRecorder(payable(ROUTER)).callAt(0);
        assertEq(bytes4(s.data), bytes4(0x414bf389));
        assertEq(s.value, 0);
        assertEq(
            s.data, sell.swapCall(hbarx, WHBAR_TOKEN, s.from, block.timestamp + 1 hours, 25e8, 0)
        );
    }

    /// The call data without its 4-byte selector.
    function _args(
        bytes memory data
    ) internal pure returns (bytes memory out) {
        out = new bytes(data.length - 4);
        for (uint256 i = 0; i < out.length; ++i) {
            out[i] = data[i + 4];
        }
    }
}
