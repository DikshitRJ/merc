// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercScript} from "./MercScript.sol";
import {ERC1967Proxy} from "@openzeppelin/contracts/proxy/ERC1967/ERC1967Proxy.sol";
import {SafeCast} from "@openzeppelin/contracts/utils/math/SafeCast.sol";
import {console} from "forge-std/console.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";

/// @title Deploy
/// @author Merc
/// @notice The forge phase of the vault deploy: it deploys the adapter libraries and the linked
/// MercVault implementation. It also builds the creation code of the ERC1967 proxy, which
/// `scripts/ops.sh deploy` sends with `cast send --create`.
/// @dev Why the proxy is not created here. `initialize` associates the vault with the position
/// NFT through HTS (0x167). Forge runs every call of a script on a local EVM first, where 0x167
/// has no code, so the proxy constructor would revert and stop the script (issue 73). Cast
/// estimates gas on the Hedera relay, where HTS is real.
/// Usage (testnet, guardian or deployer key), all through `scripts/ops.sh deploy`:
/// 1. `forge script script/Deploy.s.sol --rpc-url hedera_testnet --account deployer --broadcast`
/// deploys the libraries and the implementation.
/// 2. `forge script script/Deploy.s.sol --sig "printProxyCreationCode(address)" <impl>` prints
/// the proxy creation code. It sends nothing.
/// 3. `cast send --create <code> --account deployer` creates the proxy.
/// Forge deploys the four external libraries (StaderAdapter, InfinityPoolAdapter,
/// SaucerV2Adapter, Pooling) first and links them into the implementation. Settings come from the
/// deploy/.env names listed in docs/contracts/MercVault.md section 9.
contract Deploy is MercScript {
    /// @notice Everything `initialize` needs.
    /// @param agent The Merc agent account (ECDSA EVM address).
    /// @param guardian The human guardian EOA.
    /// @param limits The first risk limits.
    /// @param positionManager SaucerSwap V2 NonfungiblePositionManager.
    /// @param positionNft HTS token of the V2 position NFTs (SSV2-LP).
    struct Params {
        address agent;
        address guardian;
        IMercVault.Limits limits;
        address positionManager;
        address positionNft;
    }

    /// @notice 100% in basis points.
    uint256 internal constant BPS = 10_000;

    /// @notice A deploy parameter is zero, out of range, or the agent equals the guardian.
    /// @param name The parameter.
    error DeployBadParam(string name);

    /// @notice Reads the parameters from the environment, checks them and deploys the
    /// implementation. It sends no HTS call, so it runs on forge's local EVM.
    /// @return impl The implementation. Forge records its real address in the broadcast file.
    function run() external returns (address impl) {
        return deployImplementation(paramsFromEnv());
    }

    /// @notice Prints `PROXY_CREATION_CODE <hex>` for the implementation at `impl`. Sends nothing.
    /// @dev `ops.sh` reads this line and sends it with `cast send --create`.
    /// @param impl The implementation, read from the broadcast file receipt.
    function printProxyCreationCode(
        address impl
    ) external view {
        console.log(string.concat("PROXY_CREATION_CODE ", vm.toString(proxyCreationCode(impl))));
    }

    /// @notice Builds the parameters from deploy/.env names.
    /// @dev HBAR amounts in the environment are whole HBAR and become 8-decimal base units.
    /// @return p The parameters.
    function paramsFromEnv() public view returns (Params memory p) {
        p.agent = _envHederaAddress("AGENT_EVM_ADDRESS");
        p.guardian = _envHederaAddress("GUARDIAN_EVM_ADDRESS");
        p.positionManager = _envHederaAddress("SAUCERSWAP_V2_POSITION_MANAGER");
        p.positionNft = _envHederaAddress("SAUCERSWAP_V2_LP_NFT_TOKEN_ID");
        p.limits = limitsFromEnv();
    }

    /// @notice Builds the risk limits from deploy/.env names.
    /// @return l The limits.
    function limitsFromEnv() public view returns (IMercVault.Limits memory l) {
        l.inventoryNavBps = SafeCast.toUint16(vm.envUint("LIMIT_INVENTORY_NAV_BPS"));
        l.dailyLossBps = SafeCast.toUint16(vm.envUint("LIMIT_DAILY_LOSS_BPS"));
        l.maxPoolDiscountBps = SafeCast.toUint16(vm.envUint("LIMIT_MAX_POOL_DISCOUNT_BPS"));
        l.performanceFeeBps = SafeCast.toUint16(vm.envUint("LIMIT_PERFORMANCE_FEE_BPS"));
        l.minMargin = SafeCast.toUint128(vm.envUint("MARGIN_M_E8"));
        l.guardianAbove = vm.envUint("LIMIT_GUARDIAN_ABOVE_HBAR") * 1e8;
        l.depositCap = vm.envUint("LIMIT_DEPOSIT_CAP_HBAR") * 1e8;
        l.windDownFloor = vm.envUint("LIMIT_WIND_DOWN_FLOOR_HBAR") * 1e8;
        l.heartbeatTimeout = SafeCast.toUint32(vm.envUint("HEARTBEAT_TIMEOUT_SECS"));
        l.deadManDelay = SafeCast.toUint32(vm.envUint("DEAD_MAN_DELAY_SECS"));
        l.watchdogInterval = SafeCast.toUint32(vm.envUint("WATCHDOG_INTERVAL_SECS"));
    }

    /// @notice Deploys the implementation.
    /// @dev Reverts with `DeployBadParam` before any transaction if a parameter is unsafe.
    /// @param p The parameters.
    /// @return impl The implementation.
    function deployImplementation(
        Params memory p
    ) public returns (address impl) {
        _check(p);
        vm.startBroadcast();
        impl = address(new MercVault());
        vm.stopBroadcast();
        console.log("MercVault implementation:", impl);
    }

    /// @notice The `initialize` call data of the proxy.
    /// @param p The parameters.
    /// @return The ABI-encoded call.
    function initData(
        Params memory p
    ) public pure returns (bytes memory) {
        return abi.encodeCall(
            MercVault.initialize, (p.agent, p.guardian, p.limits, p.positionManager, p.positionNft)
        );
    }

    /// @notice The creation code of the ERC1967 proxy: its bytecode, then `(impl, initData)`.
    /// @dev Reads and checks the parameters from the environment, like `run`.
    /// @param impl The implementation address from the chain, never a local result.
    /// @return The creation code, ready for `cast send --create`.
    function proxyCreationCode(
        address impl
    ) public view returns (bytes memory) {
        if (impl == address(0)) revert DeployBadParam("implementation");
        Params memory p = paramsFromEnv();
        _check(p);
        return bytes.concat(type(ERC1967Proxy).creationCode, abi.encode(impl, initData(p)));
    }

    /// @notice Rejects zero addresses, an agent that equals the guardian, a share above 100%
    /// and a zero time limit. `initialize` does not check limits, so the script does.
    /// @param p The parameters.
    function _check(
        Params memory p
    ) private pure {
        if (p.agent == address(0) || p.agent == p.guardian) revert DeployBadParam("agent");
        if (p.guardian == address(0)) revert DeployBadParam("guardian");
        if (p.positionManager == address(0)) revert DeployBadParam("positionManager");
        if (p.positionNft == address(0)) revert DeployBadParam("positionNft");
        IMercVault.Limits memory l = p.limits;
        if (l.inventoryNavBps > BPS) revert DeployBadParam("inventoryNavBps");
        if (l.dailyLossBps > BPS) revert DeployBadParam("dailyLossBps");
        if (l.maxPoolDiscountBps > BPS) revert DeployBadParam("maxPoolDiscountBps");
        if (l.performanceFeeBps > BPS) revert DeployBadParam("performanceFeeBps");
        if (l.heartbeatTimeout == 0) revert DeployBadParam("heartbeatTimeout");
        if (l.deadManDelay == 0) revert DeployBadParam("deadManDelay");
        if (l.watchdogInterval == 0) revert DeployBadParam("watchdogInterval");
    }
}
