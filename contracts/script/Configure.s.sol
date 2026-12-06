// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

import {MercScript} from "./MercScript.sol";
import {console} from "forge-std/console.sol";
import {MercVault} from "src/MercVault.sol";
import {IMercVault} from "src/interfaces/IMercVault.sol";

/// @title Configure
/// @author Merc
/// @notice Plans the calls that configure a freshly deployed MercVault: the guardian adds HBARX
/// and xSAUCE, then the agent sends the first heartbeat and the first watchdog run.
/// @dev Forge only plans. `setTokenConfig` associates tokens through HTS (0x167),
/// `createShareToken` creates mHBAR through HTS, and `watchdog` and `heartbeat` use the schedule
/// service (0x16b).
/// Forge runs every call of a script on a local EVM first, where those addresses have no code, so
/// a broadcast would stop at the first such call (issue 73). The script prints one
/// `CALL <to> <valueInWei> <data>` line for each call, and `scripts/ops.sh configure` sends each
/// line with `cast send`, which estimates gas on the Hedera relay.
/// Run it through `ops.sh configure --role guardian|agent`.
/// xSAUCE is skipped while SAUCERSWAP_V2_POOL_XSAUCE_SAUCE is not set: no xSAUCE/SAUCE V2 pool
/// exists on mainnet. Two M6 steps are optional: the SAUCE price oracle runs when
/// SAUCERSWAP_V2_POOL_SAUCE_WHBAR is set, and `createShareToken` (mHBAR) runs when
/// GUARDIAN_KYC_PUBLIC_KEY is set and the vault has no share token yet. MHBAR_CREATE_FEE is the
/// value sent with the creation call, in the unit of the RPC (weibars on the Hedera relay).
contract Configure is MercScript {
    /// @notice One planned transaction.
    /// @param to The target, the vault proxy.
    /// @param value Value in the unit of the RPC (weibars on the Hedera relay).
    /// @param data Call data.
    struct Call {
        address to;
        uint256 value;
        bytes data;
    }

    /// @notice Env name of the xSAUCE/SAUCE V2 pool. Empty skips xSAUCE.
    string internal constant XSAUCE_POOL = "SAUCERSWAP_V2_POOL_XSAUCE_SAUCE";
    /// @notice Env name of the SAUCE/WHBAR V2 pool for the SAUCE price. Empty skips the oracle.
    string internal constant SAUCE_POOL = "SAUCERSWAP_V2_POOL_SAUCE_WHBAR";
    /// @notice Env name of the guardian's compressed public key (hex, 33 bytes), the mHBAR KYC key.
    string internal constant KYC_KEY = "GUARDIAN_KYC_PUBLIC_KEY";
    /// @notice Env name of the value sent with `createShareToken`.
    string internal constant MHBAR_FEE = "MHBAR_CREATE_FEE";

    /// @notice Prints the guardian calls. Sends nothing.
    function printGuardianCalls() external view {
        _print(planGuardian());
    }

    /// @notice Prints the agent calls. Sends nothing.
    function printAgentCalls() external view {
        _print(planAgent());
    }

    /// @notice Guardian calls: `setTokenConfig` for HBARX, and for xSAUCE when its pool is set.
    /// Then the SAUCE price oracle and the mHBAR share token, each when its env name is set.
    /// @dev Reads `shareToken` from the vault, a plain storage read. No call reaches HTS or HSS.
    /// @return calls The calls, in the order to send them.
    function planGuardian() public view returns (Call[] memory calls) {
        MercVault vault = MercVault(payable(_envHederaAddress("VAULT_ADDRESS")));
        // The xSAUCE names are read only when its pool is set.
        bool withXsauce = _envOptionalHederaAddress(XSAUCE_POOL) != address(0);
        calls = new Call[](4);
        uint256 n;
        calls[n++] = Call(
            address(vault),
            0,
            abi.encodeCall(MercVault.setTokenConfig, (hbarxToken(), hbarxConfig()))
        );
        if (withXsauce) {
            calls[n++] = Call(
                address(vault),
                0,
                abi.encodeCall(MercVault.setTokenConfig, (xsauceToken(), xsauceConfig()))
            );
        } else {
            console.log("xSAUCE skipped: SAUCERSWAP_V2_POOL_XSAUCE_SAUCE is not set");
        }
        address saucePool = _envOptionalHederaAddress(SAUCE_POOL);
        if (saucePool != address(0)) {
            calls[n++] = Call(
                address(vault),
                0,
                abi.encodeCall(
                    MercVault.setSauceOracle, (_envHederaAddress("SAUCE_TOKEN_ID"), saucePool)
                )
            );
        } else {
            console.log("SAUCE oracle skipped: pool is not set");
        }
        bytes memory kycKey = vm.envOr(KYC_KEY, bytes(""));
        if (kycKey.length != 0 && vault.shareToken() == address(0)) {
            calls[n++] = Call(
                address(vault),
                vm.envUint(MHBAR_FEE),
                abi.encodeCall(MercVault.createShareToken, (kycKey))
            );
        }
        // Cut the array to the calls that were planned.
        // solhint-disable-next-line no-inline-assembly
        assembly {
            mstore(calls, n)
        }
    }

    /// @notice Agent calls: the first `heartbeat` starts the dead man's switch, then `watchdog`
    /// records the baselines and schedules its next run.
    /// @return calls The calls, in the order to send them.
    function planAgent() public view returns (Call[] memory calls) {
        address vault = _envHederaAddress("VAULT_ADDRESS");
        calls = new Call[](2);
        calls[0] = Call(vault, 0, abi.encodeCall(MercVault.heartbeat, ()));
        calls[1] = Call(vault, 0, abi.encodeCall(MercVault.watchdog, ()));
    }

    /// @notice Logs one `CALL <to> <value> <data>` line for each call.
    /// @param calls The calls.
    function _print(
        Call[] memory calls
    ) private pure {
        for (uint256 i = 0; i < calls.length; ++i) {
            console.log(
                string.concat(
                    "CALL ",
                    vm.toString(calls[i].to),
                    " ",
                    vm.toString(calls[i].value),
                    " ",
                    vm.toString(calls[i].data)
                )
            );
        }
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
