// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {IV2Factory, IV2PoolInitializer, IWhbar} from "./ISaucerTestnet.sol";
import {TestnetBase} from "./TestnetBase.sol";
import {IERC20} from "@openzeppelin/contracts/token/ERC20/IERC20.sol";
import {console} from "forge-std/console.sol";
import {INonfungiblePositionManager as Npm} from "src/interfaces/INonfungiblePositionManager.sol";
import {FixedPoint} from "src/libraries/FixedPoint.sol";
import {RangeMath} from "src/libraries/RangeMath.sol";
import {TestnetStader} from "src/testnet/TestnetStader.sol";

/// @title TestnetSetup
/// @author Merc
/// @notice Builds the testnet stand-ins in three steps: the Stader stand-in and its HBARX token,
/// an HBARX/WHBAR V2 pool with a wide position, and the `deploy/.env` lines. Refuses any chain
/// except Hedera testnet (296).
/// @dev Run each step with `scripts/ops.sh testnet-setup --step NAME`, or by hand:
/// `forge script script/TestnetSetup.s.sol --sig "deployStader()" --rpc-url hedera_testnet
/// --account NAME --skip-simulation`. The steps are separate because the HBARX token id exists only
/// after step 1 ran on the chain (see `TestnetBase`). Settings, all optional, whole HBAR or
/// whole HBARX unless noted: TESTNET_STADER_RATE_E8 (130000000), TESTNET_STADER_DELAY_SECS (3600),
/// TESTNET_STADER_FUND_HBAR (1000), TESTNET_LIQ_HBARX (500), TESTNET_SELL_STOCK_HBARX (100),
/// TESTNET_TOKEN_FEE_HBAR (20), TESTNET_V2_FEE_HBAR (20). Step 2 needs STADER_STAKING_CONTRACT.
/// Nothing here has run on the live testnet yet: the fee amounts and the WHBAR, position manager
/// and refund calls follow the SaucerSwap docs and are checked against mocks only.
contract TestnetSetup is TestnetBase {
    /// @notice The settings of the steps.
    /// @param rate First R of the Stader stand-in, 1e8.
    /// @param delay Unstake delay of the stand-in, seconds.
    /// @param fundHbar HBAR the stand-in holds for withdrawals, whole HBAR.
    /// @param liqHbarx HBARX that goes into the pool position, whole HBARX.
    /// @param stockHbarx Extra HBARX for the seller, whole HBARX.
    /// @param tokenFeeHbar HTS token creation fee, whole HBAR.
    /// @param v2FeeHbar Fee of pool creation and of a position mint, whole HBAR each.
    struct Plan {
        uint256 rate;
        uint256 delay;
        uint256 fundHbar;
        uint256 liqHbarx;
        uint256 stockHbarx;
        uint256 tokenFeeHbar;
        uint256 v2FeeHbar;
    }

    /// @notice The stand-in Stader has no HBARX token yet, so step 1 did not finish.
    error TokenNotCreated();

    /// @notice Step 1: deploys the Stader stand-in, creates its HBARX token and funds it.
    /// @return stader The stand-in. Record it as STADER_STAKING_CONTRACT and check it on HashScan.
    function deployStader() external onlyTestnet returns (address stader) {
        Plan memory p = planFromEnv();
        vm.startBroadcast();
        TestnetStader s = new TestnetStader(p.rate, p.delay);
        stader = address(s);
        _send(
            "createToken",
            stader,
            _weiOfHbar(p.tokenFeeHbar),
            abi.encodeCall(TestnetStader.createToken, ())
        );
        _send("fund", stader, _weiOfHbar(p.fundHbar), abi.encodeCall(TestnetStader.fund, ()));
        vm.stopBroadcast();
        console.log("TestnetStader:", stader);
        console.log("Next: set STADER_STAKING_CONTRACT to it, then run the liquidity step.");
    }

    /// @notice Step 2: gets test HBARX and WHBAR, creates and initializes the HBARX/WHBAR pool
    /// at R and adds a full-range position owned by the sender.
    /// @dev Stakes `liq + stock` HBARX worth of HBAR at the stand-in, wraps the WHBAR for the
    /// position, pays the V2 fee twice (pool creation, mint) and takes back what is left with
    /// `refundETH`. Reverts with `TokenNotCreated` before any transaction if step 1 is not done.
    function addLiquidity() external onlyTestnet {
        addLiquidityFor(_envHederaAddress("STADER_STAKING_CONTRACT"));
    }

    /// @notice Step 2 for a given stand-in. `addLiquidity` reads it from STADER_STAKING_CONTRACT.
    /// @param staderAddress The Stader stand-in of step 1.
    function addLiquidityFor(
        address staderAddress
    ) public onlyTestnet {
        Plan memory p = planFromEnv();
        TestnetStader stader = TestnetStader(staderAddress);
        address hbarx = stader.token();
        if (hbarx == address(0)) revert TokenNotCreated();
        uint256 rate = stader.getExchangeRate();
        uint256 liq = p.liqHbarx * 1e8;
        uint256 whbarIn = stakeFor(liq, rate);
        uint256 feeWei = _weiOfHbar(p.v2FeeHbar);

        vm.startBroadcast();
        (, address me,) = vm.readCallers();
        _associate(me, hbarx);
        _associate(me, WHBAR_TOKEN);
        _associate(me, LP_NFT);
        _send(
            "stake",
            address(stader),
            _weiOfTinybars(stakeFor((p.liqHbarx + p.stockHbarx) * 1e8, rate)),
            abi.encodeCall(TestnetStader.stake, ())
        );
        _send(
            "wrap HBAR", WHBAR_CONTRACT, _weiOfTinybars(whbarIn), abi.encodeCall(IWhbar.deposit, ())
        );
        _poolAndPosition(me, hbarx, rate, liq, whbarIn, feeWei);
        vm.stopBroadcast();
        console.log("Next: run the env step and copy the lines into deploy/.env.");
    }

    /// @notice Step 3, read only: prints the `deploy/.env` lines of the stand-ins.
    function printEnv() external view onlyTestnet {
        printEnvFor(_envHederaAddress("STADER_STAKING_CONTRACT"));
    }

    /// @notice Step 3 for a given stand-in. `printEnv` reads it from STADER_STAKING_CONTRACT.
    /// @param stader The Stader stand-in of step 1.
    function printEnvFor(
        address stader
    ) public view onlyTestnet {
        address hbarx = TestnetStader(stader).token();
        if (hbarx == address(0)) revert TokenNotCreated();
        address pool = IV2Factory(FACTORY).getPool(hbarx, WHBAR_TOKEN, POOL_FEE);
        console.log(envLines(stader, hbarx, pool));
    }

    /// @notice Reads the settings from the environment, with the defaults of the contract note.
    /// @return p The settings.
    function planFromEnv() public view returns (Plan memory p) {
        p.rate = vm.envOr("TESTNET_STADER_RATE_E8", uint256(130_000_000));
        p.delay = vm.envOr("TESTNET_STADER_DELAY_SECS", uint256(1 hours));
        p.fundHbar = vm.envOr("TESTNET_STADER_FUND_HBAR", uint256(1000));
        p.liqHbarx = vm.envOr("TESTNET_LIQ_HBARX", uint256(500));
        p.stockHbarx = vm.envOr("TESTNET_SELL_STOCK_HBARX", uint256(100));
        p.tokenFeeHbar = vm.envOr("TESTNET_TOKEN_FEE_HBAR", uint256(20));
        p.v2FeeHbar = vm.envOr("TESTNET_V2_FEE_HBAR", uint256(20));
    }

    /// @notice Tinybars to stake so that the stake mints at least `hbarx` base units at `rate`.
    /// @param hbarx HBARX in base units (8 dp).
    /// @param rate R, 1e8.
    /// @return Tinybars, rounded up.
    function stakeFor(
        uint256 hbarx,
        uint256 rate
    ) public pure returns (uint256) {
        return FixedPoint.mulDivUp(hbarx, rate, FixedPoint.PRICE_SCALE);
    }

    /// @notice The pool start price for R, as a Q64.96 square root of token1 per token0. Both
    /// tokens have 8 decimals, so the raw price is R (HBARX as token0) or 1 / R (HBARX as token1).
    /// @param rate R, 1e8.
    /// @param hbarxIsToken0 True when the HBARX address sorts below WHBAR.
    /// @return The square root price.
    function poolSqrtPrice(
        uint256 rate,
        bool hbarxIsToken0
    ) public pure returns (uint160) {
        if (hbarxIsToken0) return RangeMath.sqrtPriceFromPrice(rate, false);
        uint256 q192 = 2 ** 192;
        // casting to 'uint160' is safe because the root of Q192 / R stays below 2^96 * 2^32
        // forge-lint: disable-next-line(unsafe-typecast)
        return uint160(FixedPoint.isqrt(FixedPoint.mulDivDown(q192, FixedPoint.PRICE_SCALE, rate)));
    }

    /// @notice The widest tick range that the pool spacing allows.
    /// @param spacing Tick spacing of the pool (30 for the 1500 tier).
    /// @return lower The lower tick.
    /// @return upper The upper tick.
    function wideTicks(
        int24 spacing
    ) public pure returns (int24 lower, int24 upper) {
        upper = (RangeMath.MAX_TICK / spacing) * spacing;
        lower = -upper;
    }

    /// @notice The `deploy/.env` lines for the stand-ins. xSAUCE and the SAUCE oracle pool stay
    /// empty: the stand-ins do not cover them.
    /// @param stader The Stader stand-in.
    /// @param hbarx Its HBARX token.
    /// @param pool The HBARX/WHBAR pool, or zero if it does not exist.
    /// @return The lines, one name=value for each line.
    function envLines(
        address stader,
        address hbarx,
        address pool
    ) public pure returns (string memory) {
        string memory poolLine = pool == address(0)
            ? "SAUCERSWAP_V2_POOL_HBARX_WHBAR=  # not found: run the liquidity step first"
            : string.concat("SAUCERSWAP_V2_POOL_HBARX_WHBAR=", vm.toString(pool));
        return string.concat(
            "STADER_STAKING_CONTRACT=",
            vm.toString(stader),
            "\nHBARX_TOKEN_ID=",
            hederaId(hbarx),
            "\nWHBAR_TOKEN_ID=",
            hederaId(WHBAR_TOKEN),
            "\nSAUCE_TOKEN_ID=",
            hederaId(SAUCE),
            "\nSAUCERSWAP_V2_POSITION_MANAGER=",
            vm.toString(NPM),
            "\nSAUCERSWAP_V2_LP_NFT_TOKEN_ID=",
            hederaId(LP_NFT),
            "\n",
            poolLine,
            "\nSAUCERSWAP_V2_SWAP_ROUTER=",
            vm.toString(ROUTER),
            "\nSAUCERSWAP_V2_POOL_XSAUCE_SAUCE=\nSAUCERSWAP_V2_POOL_SAUCE_WHBAR=\nXSAUCE_TOKEN_ID=\nINFINITY_POOL_CONTRACT=\n"
        );
    }

    /// @notice Creates the pool, approves the position manager and mints the full-range position.
    /// @param me The position owner.
    /// @param hbarx The HBARX token.
    /// @param rate R, 1e8.
    /// @param liq HBARX for the position, base units.
    /// @param whbarIn WHBAR for the position, base units.
    /// @param feeWei V2 fee of each call, weibars.
    function _poolAndPosition(
        address me,
        address hbarx,
        uint256 rate,
        uint256 liq,
        uint256 whbarIn,
        uint256 feeWei
    ) internal {
        bool hbarxIs0 = hbarx < WHBAR_TOKEN;
        (address t0, address t1) = hbarxIs0 ? (hbarx, WHBAR_TOKEN) : (WHBAR_TOKEN, hbarx);
        _send(
            "create and initialize pool",
            NPM,
            feeWei,
            abi.encodeCall(
                IV2PoolInitializer.createAndInitializePoolIfNecessary,
                (t0, t1, POOL_FEE, poolSqrtPrice(rate, hbarxIs0))
            )
        );
        _send("approve HBARX", hbarx, 0, abi.encodeCall(IERC20.approve, (NPM, liq)));
        _send("approve WHBAR", WHBAR_TOKEN, 0, abi.encodeCall(IERC20.approve, (NPM, whbarIn)));
        (int24 lower, int24 upper) = wideTicks(30);
        Npm.MintParams memory m = Npm.MintParams({
            token0: t0,
            token1: t1,
            fee: POOL_FEE,
            tickLower: lower,
            tickUpper: upper,
            amount0Desired: hbarxIs0 ? liq : whbarIn,
            amount1Desired: hbarxIs0 ? whbarIn : liq,
            amount0Min: 0,
            amount1Min: 0,
            recipient: me,
            deadline: block.timestamp + 1 hours
        });
        _send("mint full-range position", NPM, feeWei, abi.encodeCall(Npm.mint, (m)));
        _send("refund unused fee", NPM, 0, abi.encodeCall(IV2PoolInitializer.refundETH, ()));
    }
}
