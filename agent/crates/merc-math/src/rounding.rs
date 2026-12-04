//! Checked arithmetic with a named rounding direction.
//!
//! Every division and square root in the crate goes through this module, so the rounding
//! direction is visible at each call. Overflow returns [`MathError::Overflow`].
//!
//! Imports: [`crate::MathError`].
//! Exports: [`div_down`], [`div_up`], [`mul_div_down`], [`mul_div_up`], [`isqrt`],
//! [`isqrt_up`]. Crate-internal checked helpers for `u128` and `i128`.

use crate::MathError;

/// Divides and rounds down (floor).
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if `d` is zero.
pub const fn div_down(n: u128, d: u128) -> Result<u128, MathError> {
    match n.checked_div(d) {
        Some(q) => Ok(q),
        None => Err(MathError::DivisionByZero),
    }
}

/// Divides and rounds up (ceiling).
///
/// # Errors
/// Returns [`MathError::DivisionByZero`] if `d` is zero.
pub const fn div_up(n: u128, d: u128) -> Result<u128, MathError> {
    if d == 0 {
        Err(MathError::DivisionByZero)
    } else {
        Ok(n.div_ceil(d))
    }
}

/// Computes `a * b / d`, rounded down.
///
/// # Errors
/// Returns [`MathError::Overflow`] if `a * b` does not fit in `u128`, and
/// [`MathError::DivisionByZero`] if `d` is zero.
pub fn mul_div_down(a: u128, b: u128, d: u128) -> Result<u128, MathError> {
    div_down(mul(a, b)?, d)
}

/// Computes `a * b / d`, rounded up.
///
/// # Errors
/// Returns [`MathError::Overflow`] if `a * b` does not fit in `u128`, and
/// [`MathError::DivisionByZero`] if `d` is zero.
pub fn mul_div_up(a: u128, b: u128, d: u128) -> Result<u128, MathError> {
    div_up(mul(a, b)?, d)
}

/// Integer square root, rounded down: the largest `r` with `r * r <= n`.
#[must_use]
pub const fn isqrt(n: u128) -> u128 {
    n.isqrt()
}

/// Integer square root, rounded up: [`isqrt`] plus 1 when `n` is not a perfect square.
#[must_use]
pub const fn isqrt_up(n: u128) -> u128 {
    let root = n.isqrt();
    match root.checked_mul(root) {
        Some(sq) if sq == n => root,
        // root <= 2^64 - 1, so root + 1 never saturates.
        _ => root.saturating_add(1),
    }
}

/// Checked `u128` product.
pub(crate) fn mul(a: u128, b: u128) -> Result<u128, MathError> {
    a.checked_mul(b).ok_or(MathError::Overflow)
}

/// Checked `u128` difference.
pub(crate) fn sub(a: u128, b: u128) -> Result<u128, MathError> {
    a.checked_sub(b).ok_or(MathError::Underflow)
}

/// Converts `u128` to `i128`.
pub(crate) fn signed(v: u128) -> Result<i128, MathError> {
    i128::try_from(v).map_err(|_| MathError::Overflow)
}

/// Checked `i128` product.
pub(crate) fn imul(a: i128, b: i128) -> Result<i128, MathError> {
    a.checked_mul(b).ok_or(MathError::Overflow)
}

/// Checked `i128` difference.
pub(crate) fn isub(a: i128, b: i128) -> Result<i128, MathError> {
    a.checked_sub(b).ok_or(MathError::Overflow)
}

/// Signed division rounded toward negative infinity (floor), so a loss is never understated.
pub(crate) fn idiv_floor(n: i128, d: i128) -> Result<i128, MathError> {
    if d == 0 {
        return Err(MathError::DivisionByZero);
    }
    let q = n.checked_div(d).ok_or(MathError::Overflow)?;
    let r = n.checked_rem(d).ok_or(MathError::Overflow)?;
    if r != 0 && ((r < 0) != (d < 0)) {
        isub(q, 1)
    } else {
        Ok(q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn division_names_its_direction() {
        assert_eq!(div_down(7, 2), Ok(3));
        assert_eq!(div_up(7, 2), Ok(4));
        assert_eq!(div_up(6, 2), Ok(3));
        assert_eq!(div_down(1, 0), Err(MathError::DivisionByZero));
        assert_eq!(div_up(1, 0), Err(MathError::DivisionByZero));
    }

    // Spec fixed-point-math / Scaled integer units / Overflow.
    #[test]
    fn overflow_returns_an_error() {
        assert_eq!(mul_div_down(u128::MAX, 2, 1), Err(MathError::Overflow));
        assert_eq!(
            mul_div_up(u128::MAX, u128::MAX, u128::MAX),
            Err(MathError::Overflow)
        );
    }

    #[test]
    fn isqrt_rounds_down_and_isqrt_up_rounds_up() {
        assert_eq!((isqrt(15), isqrt_up(15)), (3, 4));
        assert_eq!((isqrt(16), isqrt_up(16)), (4, 4));
        assert_eq!((isqrt(0), isqrt_up(0)), (0, 0));
        assert_eq!(isqrt(u128::MAX), u128::from(u64::MAX));
        assert_eq!(isqrt_up(u128::MAX), 1_u128 << 64);
    }

    #[test]
    fn signed_floor_division_goes_toward_negative_infinity() {
        assert_eq!(idiv_floor(7, 2), Ok(3));
        assert_eq!(idiv_floor(-7, 2), Ok(-4));
        assert_eq!(idiv_floor(7, -2), Ok(-4));
        assert_eq!(idiv_floor(-8, 2), Ok(-4));
        assert_eq!(idiv_floor(i128::MIN, -1), Err(MathError::Overflow));
    }
}
