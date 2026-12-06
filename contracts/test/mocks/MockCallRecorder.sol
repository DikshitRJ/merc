// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.30;

/// @title MockCallRecorder
/// @notice Stand-in for a SaucerSwap, WHBAR or Stader contract in the script tests. It records
/// every call that reaches its fallback, and answers the few reads the testnet scripts make.
/// Etch its code at the address to stand in for, then set the answers.
contract MockCallRecorder {
    /// @notice One recorded call.
    /// @param from The caller.
    /// @param value Value sent with the call.
    /// @param data Call data.
    struct Call {
        address from;
        uint256 value;
        bytes data;
    }

    Call[] internal _calls;
    address public token;
    address public pool;
    uint256 public rate;

    /// @notice Sets the answers of `token()`, `getPool` and `getExchangeRate()`.
    /// @param token_ HBARX token.
    /// @param pool_ Pool address.
    /// @param rate_ R.
    function set(
        address token_,
        address pool_,
        uint256 rate_
    ) external {
        (token, pool, rate) = (token_, pool_, rate_);
    }

    /// @notice Answer of the stand-in Stader.
    /// @return R, 1e8.
    function getExchangeRate() external view returns (uint256) {
        return rate;
    }

    /// @notice Answer of the V2 factory.
    /// @return The pool.
    function getPool(
        address,
        address,
        uint24
    ) external view returns (address) {
        return pool;
    }

    /// @notice How many calls were recorded.
    /// @return The count.
    function count() external view returns (uint256) {
        return _calls.length;
    }

    /// @notice One recorded call.
    /// @param i Position, from 0.
    /// @return The call.
    function callAt(
        uint256 i
    ) external view returns (Call memory) {
        return _calls[i];
    }

    fallback() external payable {
        _calls.push(Call(msg.sender, msg.value, msg.data));
    }

    receive() external payable {
        _calls.push(Call(msg.sender, msg.value, ""));
    }
}
