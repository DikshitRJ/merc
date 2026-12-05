// SPDX-License-Identifier: MIT
pragma solidity 0.8.30;

import {MercScript} from "./MercScript.sol";
import {console} from "forge-std/console.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";

/// @title Configure
/// @author Merc
/// @notice Configures a freshly deployed MercVault: the guardian adds HBARX and xSAUCE, then
/// the agent sends the first heartbeat and the first watchdog run.
/// @dev Two signers, so run it in two steps:
/// `forge script script/Configure.s.sol --sig "runGuardian()" --account guardian --broadcast`
/// then `forge script script/Configure.s.sol --sig "runAgent()" --account agent --broadcast`.
/// xSAUCE is skipped while SAUCERSWAP_V2_POOL_XSAUCE_SAUCE is not set: no xSAUCE/SAUCE V2 pool
/// exists on mainnet. Two M6 steps are optional: the SAUCE price oracle runs when
/// SAUCERSWAP_V2_POOL_SAUCE_WHBAR is set, and `createShareToken` (mHBAR) runs when
/// GUARDIAN_KYC_PUBLIC_KEY is set and the vault has no share token yet. MHBAR_CREATE_FEE is the
/// value sent with the creation call, in the unit of the RPC (weibars on the Hedera relay).
contract Configure is MercScript {
    /// @notice Env name of the xSAUCE/SAUCE V2 pool. Empty skips xSAUCE.
    string internal constant XSAUCE_POOL = "SAUCERSWAP_V2_POOL_XSAUCE_SAUCE";
    /// @notice Env name of the SAUCE/WHBAR V2 pool for the SAUCE price. Empty skips the oracle.
    string internal constant SAUCE_POOL = "SAUCERSWAP_V2_POOL_SAUCE_WHBAR";
    /// @notice Env name of the guardian's compressed public key (hex, 33 bytes), the mHBAR KYC key.
    string internal constant KYC_KEY = "GUARDIAN_KYC_PUBLIC_KEY";
    /// @notice Env name of the value sent with `createShareToken`.
    string internal constant MHBAR_FEE = "MHBAR_CREATE_FEE";

    /// @notice Runs both steps. Needs the guardian and the agent keys in one forge run.
    function run() external {
        runGuardian();
        runAgent();
    }

    /// @notice Guardian step: `setTokenConfig` for HBARX, and for xSAUCE when its pool is set.
    /// Then the SAUCE price oracle and the mHBAR share token, each when its env name is set.
    function runGuardian() public {
        MercVault vault = MercVault(payable(_envHederaAddress("VAULT_ADDRESS")));
        address guardian = _envHederaAddress("GUARDIAN_EVM_ADDRESS");
        // The xSAUCE names are read only when its pool is set.
        bool withXsauce = _envOptionalHederaAddress(XSAUCE_POOL) != address(0);
        IMercVault.TokenConfig memory hbarx = hbarxConfig();
        address hbarxAddr = hbarxToken();
        IMercVault.TokenConfig memory xsauce;
        address xsauceAddr;
        if (withXsauce) (xsauce, xsauceAddr) = (xsauceConfig(), xsauceToken());
        vm.startBroadcast(guardian);
        vault.setTokenConfig(hbarxAddr, hbarx);
        if (withXsauce) vault.setTokenConfig(xsauceAddr, xsauce);
        address saucePool = _envOptionalHederaAddress(SAUCE_POOL);
        if (saucePool != address(0)) {
            vault.setSauceOracle(_envHederaAddress("SAUCE_TOKEN_ID"), saucePool);
        }
        bytes memory kycKey = vm.envOr(KYC_KEY, bytes(""));
        bool createToken = kycKey.length != 0 && vault.shareToken() == address(0);
        if (createToken) vault.createShareToken{value: vm.envUint(MHBAR_FEE)}(kycKey);
        vm.stopBroadcast();
        if (!withXsauce) {
            console.log("xSAUCE skipped: SAUCERSWAP_V2_POOL_XSAUCE_SAUCE is not set");
        }
        if (saucePool == address(0)) console.log("SAUCE oracle skipped: pool is not set");
        console.log("mHBAR share token:", vault.shareToken());
    }

    /// @notice Agent step: the first `heartbeat` starts the dead man's switch, then
    /// `watchdog` records the baselines and schedules its next run.
    function runAgent() public {
        MercVault vault = MercVault(payable(_envHederaAddress("VAULT_ADDRESS")));
        address agent = _envHederaAddress("AGENT_EVM_ADDRESS");
        vm.startBroadcast(agent);
        vault.heartbeat();
        uint256 reasons = vault.watchdog();
        vm.stopBroadcast();
        console.log("watchdog reasons (0 = all invariants hold):", reasons);
    }

    /// @notice The HBARX token address (HBARX_TOKEN_ID).
    /// @return The EVM address.
    function hbarxToken() public view returns (address) {
        return _envHederaAddress("HBARX_TOKEN_ID");
    }

    /// @notice The xSAUCE token address (XSAUCE_TOKEN_ID).
    /// @return The EVM address.
    function xsauceToken() public view returns (address) {
        return _envHederaAddress("XSAUCE_TOKEN_ID");
    }

    /// @notice HBARX config: WHBAR underlying, the HBARX/WHBAR V2 pool, Stader, redeemed in about
    /// a day.
    /// @return cfg The configuration.
    function hbarxConfig() public view returns (IMercVault.TokenConfig memory cfg) {
        cfg.underlying = _envHederaAddress("WHBAR_TOKEN_ID");
        cfg.pool = _envHederaAddress("SAUCERSWAP_V2_POOL_HBARX_WHBAR");
        cfg.stakingTarget = _envHederaAddress("STADER_STAKING_CONTRACT");
        cfg.instantRedeem = false;
        cfg.enabled = true;
    }

    /// @notice xSAUCE config: SAUCE underlying, the optional xSAUCE/SAUCE V2 pool, the Infinity
    /// Pool, redeemed at once.
    /// @return cfg The configuration (`pool` is zero when not set).
    function xsauceConfig() public view returns (IMercVault.TokenConfig memory cfg) {
        cfg.underlying = _envHederaAddress("SAUCE_TOKEN_ID");
        cfg.pool = _envOptionalHederaAddress(XSAUCE_POOL);
        cfg.stakingTarget = _envHederaAddress("INFINITY_POOL_CONTRACT");
        cfg.instantRedeem = true;
        cfg.enabled = true;
    }
}
