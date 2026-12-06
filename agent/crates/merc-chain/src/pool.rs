//! The `SaucerSwap` V2 pool reader: pool state over JSON-RPC and swaps from the mirror node.
//!
//! A V2 pool is a concentrated-liquidity pool. Its price comes from `slot0().sqrtPriceX96`, and
//! its constant-product view comes from the virtual reserves `L / sqrtP` and `L * sqrtP`. The
//! quoted token (HBARX) is one side of the pool; the other side is its underlying (WHBAR, which
//! is HBAR to a trader). Both have 8 decimals, so raw prices are real prices. All math is integer.
//!
//! Imports: `alloy` (`sol!`, provider, 512-bit integers), `merc-domain` (units, pool types),
//! `chrono`, the crate's retry and timeout helpers.
//! Exports: [`SaucerPool`], [`SWAP_TOPIC`], [`state_from`], [`swap_from_log`].

use std::str::FromStr;

use alloy::primitives::{Address, I256, U256, U512};
use alloy::providers::Provider;
use alloy::sol;
use merc_domain::{Amount, Bps, EvmAddress, PoolState, Price, Side, SwapEvent};

use crate::net::{retry_read, within};
use crate::{ChainError, ContractLog, RetryPolicy, Timeouts};

sol! {
    /// The read calls of a `SaucerSwap` V2 pool (the Uniswap V3 pool interface).
    #[sol(rpc)]
    interface IV2Pool {
        function token0() external view returns (address);
        function fee() external view returns (uint24);
        function liquidity() external view returns (uint128);
        function slot0() external view returns (uint160 sqrtPriceX96, int24 tick, uint16 observationIndex, uint16 observationCardinality, uint16 observationCardinalityNext, uint8 feeProtocol, bool unlocked);
    }
}

/// `keccak256("Swap(address,address,int256,int256,uint160,uint128,int24)")`, topic 0 of a swap log.
pub const SWAP_TOPIC: &str = "0xc42079f94a6350d7e6235f29174924f928cc2ac818eb64fed8004e115fbcca67";

/// Price scale, 1e8.
const SCALE: u64 = 100_000_000;

/// Reads `SaucerSwap` V2 pools of the quoted tokens.
#[derive(Debug, Clone)]
pub struct SaucerPool<P> {
    provider: P,
    tokens: Vec<Address>,
    timeouts: Timeouts,
    retry: RetryPolicy,
}

impl<P: Provider + Clone> SaucerPool<P> {
    /// A reader for pools that pair one of `tokens` with its underlying.
    ///
    /// # Errors
    /// Returns [`ChainError::InvalidInput`] for a bad token address.
    pub fn new(provider: P, tokens: &[EvmAddress]) -> Result<Self, ChainError> {
        let tokens = tokens
            .iter()
            .map(|t| {
                Address::from_str(t.as_str()).map_err(|_| ChainError::InvalidInput("token address"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            provider,
            tokens,
            timeouts: Timeouts::default(),
            retry: RetryPolicy::default(),
        })
    }

    /// True when the quoted token is `token0` of `pool`.
    ///
    /// # Errors
    /// [`ChainError::InvalidInput`] for a bad address or a pool without a quoted token, else the
    /// read error.
    pub async fn token_is_0(&self, pool: &str) -> Result<bool, ChainError> {
        let pool = pool_address(pool)?;
        let p = IV2Pool::new(pool, self.provider.clone());
        let t0 = retry_read(&self.retry, || {
            within(self.timeouts.read, async {
                p.token0().call().await.map_err(|e| rpc(&e))
            })
        })
        .await?;
        if self.tokens.contains(&t0) {
            return Ok(true);
        }
        Ok(false)
    }

    /// Price, fee and virtual reserves of `pool` now.
    ///
    /// # Errors
    /// The read error, or [`ChainError::Decode`] for an empty pool or a value out of range.
    pub async fn state(&self, pool: &str) -> Result<PoolState, ChainError> {
        let token_is_0 = self.token_is_0(pool).await?;
        let p = IV2Pool::new(pool_address(pool)?, self.provider.clone());
        let (slot0, liquidity, fee) = retry_read(&self.retry, || {
            within(self.timeouts.read, async {
                let s = p.slot0().call().await.map_err(|e| rpc(&e))?;
                let l = p.liquidity().call().await.map_err(|e| rpc(&e))?;
                let f = p.fee().call().await.map_err(|e| rpc(&e))?;
                Ok((s, l, f))
            })
        })
        .await?;
        state_from(
            pool,
            U256::from(slot0.sqrtPriceX96),
            liquidity,
            u32::try_from(fee).map_err(|_| ChainError::Decode("fee".to_owned()))?,
            token_is_0,
        )
    }
}

/// Builds the pool state from the raw pool reads.
///
/// `sqrt_x96` is `sqrtPriceX96` (token1 per token0, Q64.96), `fee` is in hundredths of a
/// basis point (1500 is 0.15%), `token_is_0` says which side is the quoted token.
///
/// # Errors
/// [`ChainError::Decode`] for a zero price, a zero liquidity or a value that does not fit.
pub fn state_from(
    pool: &str,
    sqrt_x96: U256,
    liquidity: u128,
    fee: u32,
    token_is_0: bool,
) -> Result<PoolState, ChainError> {
    if sqrt_x96.is_zero() || liquidity == 0 {
        return Err(ChainError::Decode(
            "pool has no price or no liquidity".to_owned(),
        ));
    }
    let bad = || ChainError::Decode("pool price out of range".to_owned());
    let sq: U512 = sqrt_x96.widening_mul(sqrt_x96);
    let scale = U512::from(SCALE);
    // Underlying per token, 1e8.
    let price = if token_is_0 {
        sq.checked_mul(scale).ok_or_else(bad)?.wrapping_shr(192)
    } else {
        scale.wrapping_shl(192).checked_div(sq).ok_or_else(bad)?
    };
    let l = U256::from(liquidity);
    let reserve0 = l.wrapping_shl(96).checked_div(sqrt_x96).ok_or_else(bad)?;
    let r1: U512 = l.widening_mul(sqrt_x96);
    let reserve1 = r1.wrapping_shr(96);
    let (token, underlying) = if token_is_0 {
        (U512::from(reserve0), reserve1)
    } else {
        (reserve1, U512::from(reserve0))
    };
    Ok(PoolState {
        address: pool.to_owned(),
        price: Price::new(fit(price, "pool price")?),
        fee_bps: Bps::new(
            u16::try_from(fee / 100).map_err(|_| ChainError::Decode("fee".to_owned()))?,
        )
        .map_err(|_| ChainError::Decode("fee".to_owned()))?,
        reserve_token: Amount::new(fit(token, "token reserve")?),
        reserve_underlying: Amount::new(fit(underlying, "underlying reserve")?),
    })
}

/// Reads one `Swap` log. `None` for another event or a log that does not decode.
///
/// `side` is the trader's side: a positive token amount went into the pool, so the trader sold
/// the token. The price is underlying per token, 1e8. The account is the swap recipient.
#[must_use]
pub fn swap_from_log(log: &ContractLog, token_is_0: bool) -> Option<SwapEvent> {
    if !log.topics.first()?.eq_ignore_ascii_case(SWAP_TOPIC) || log.topics.len() < 3 {
        return None;
    }
    let data = hex_bytes(&log.data)?;
    if data.len() < 64 {
        return None;
    }
    let a0 = I256::from_raw(U256::from_be_slice(data.get(0..32)?));
    let a1 = I256::from_raw(U256::from_be_slice(data.get(32..64)?));
    let (tok, und) = if token_is_0 { (a0, a1) } else { (a1, a0) };
    if tok.is_zero() {
        return None;
    }
    let side = if tok.is_positive() {
        Side::Sell
    } else {
        Side::Buy
    };
    let amount = u128::try_from(tok.unsigned_abs()).ok()?;
    let wide: U512 = und.unsigned_abs().widening_mul(U256::from(SCALE));
    let price = wide.checked_div(U512::from(tok.unsigned_abs()))?;
    let recipient = log.topics.get(2)?;
    let account = format!("0x{}", recipient.trim_start_matches("0x").get(24..)?);
    Some(SwapEvent {
        tx_id: log.tx_hash.clone(),
        account,
        side,
        amount: Amount::new(amount),
        price: Price::new(fit(price, "swap price").ok()?),
        at: log.at,
    })
}

/// A pool address from text.
fn pool_address(pool: &str) -> Result<Address, ChainError> {
    Address::from_str(pool).map_err(|_| ChainError::InvalidInput("pool address"))
}

/// A 512-bit value that must fit in `u128`.
fn fit(v: U512, what: &str) -> Result<u128, ChainError> {
    u128::try_from(v).map_err(|_| ChainError::Decode(format!("{what} does not fit in u128")))
}

/// `0x` hex to bytes.
fn hex_bytes(s: &str) -> Option<Vec<u8>> {
    alloy::primitives::hex::decode(s.trim_start_matches("0x")).ok()
}

/// A failed pool read: a revert or a bad answer is final ([`ChainError::Decode`]), the rest is
/// transport ([`ChainError::Rpc`]), which reads may retry.
fn rpc(e: &alloy::contract::Error) -> ChainError {
    match e {
        alloy::contract::Error::ZeroData(..) | alloy::contract::Error::AbiError(_) => {
            ChainError::Decode(e.to_string())
        }
        _ if e.as_revert_data().is_some() => ChainError::Decode(e.to_string()),
        _ => ChainError::Rpc(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The testnet HBARX pool after the setup: WHBAR is token0, R = 1.30.
    const SQRT_TESTNET: u128 = 69_487_695_288_096_099_692_606_992_491;

    #[test]
    fn the_price_is_underlying_per_token_on_either_side() {
        // HBARX is token1: the raw price is HBARX per WHBAR (1 / 1.3).
        let s = state_from(
            "0xp",
            U256::from(SQRT_TESTNET),
            1_000_000_000_000,
            1500,
            false,
        )
        .unwrap();
        let p = s.price.get();
        assert!((129_990_000..=130_010_000).contains(&p), "{p}");
        assert_eq!(s.fee_bps.get(), 15);
        // The constant-product view keeps the same price: underlying / token = R.
        let r = s.reserve_underlying.get() * 100_000_000 / s.reserve_token.get();
        assert!((129_990_000..=130_010_000).contains(&r), "{r}");
        // HBARX as token0 at sqrt = 2^96 * sqrt(1.3) reads 1.3 too.
        let s0 = state_from("0xp", U256::from(SQRT_TESTNET), 1_000, 3000, true).unwrap();
        assert!(
            (76_910_000..=76_940_000).contains(&s0.price.get()),
            "{}",
            s0.price.get()
        );
    }

    #[test]
    fn an_empty_pool_is_a_decode_error() {
        assert!(matches!(
            state_from("0xp", U256::ZERO, 1, 1500, true),
            Err(ChainError::Decode(_))
        ));
        assert!(matches!(
            state_from("0xp", U256::from(1u8), 0, 1500, true),
            Err(ChainError::Decode(_))
        ));
    }

    fn word(v: i128) -> String {
        format!("{:064x}", I256::try_from(v).unwrap().into_raw())
    }

    fn log(a0: i128, a1: i128) -> ContractLog {
        ContractLog {
            tx_hash: "0xabc".to_owned(),
            at: chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            topics: vec![
                SWAP_TOPIC.to_owned(),
                format!("0x{:064x}", 1),
                format!(
                    "0x{}{}",
                    "0".repeat(24),
                    "cd2509cf0a7ff41012a1bf949561860099e7a7b9"
                ),
            ],
            data: format!(
                "0x{}{}{}{}{}",
                word(a0),
                word(a1),
                word(1),
                word(1),
                word(0)
            ),
        }
    }

    #[test]
    fn a_swap_log_gives_side_amount_price_and_recipient() {
        // HBARX is token1. The trader sends 10 HBARX in and takes 12.5 WHBAR out: a sell at 1.25.
        let s = swap_from_log(&log(-1_250_000_000, 1_000_000_000), false).unwrap();
        assert_eq!(s.side, Side::Sell);
        assert_eq!(s.amount.get(), 1_000_000_000);
        assert_eq!(s.price.get(), 125_000_000);
        assert_eq!(s.account, "0xcd2509cf0a7ff41012a1bf949561860099e7a7b9");
        assert_eq!(s.tx_id, "0xabc");
        // The reverse is a buy.
        assert_eq!(
            swap_from_log(&log(1_300_000_000, -1_000_000_000), false)
                .unwrap()
                .side,
            Side::Buy
        );
        // HBARX as token0.
        assert_eq!(
            swap_from_log(&log(500, -650), true).unwrap().price.get(),
            130_000_000
        );
    }

    #[test]
    fn other_logs_are_skipped() {
        let mut l = log(1, -1);
        l.topics[0] = format!("0x{:064x}", 7);
        assert!(swap_from_log(&l, true).is_none());
        let mut z = log(0, 5);
        z.topics[0] = SWAP_TOPIC.to_owned();
        assert!(swap_from_log(&z, true).is_none());
    }
}
