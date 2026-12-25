//! Checked Int arithmetic shared by constant preparation and execution.

use crate::syntax::node::BinaryOp;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum IntArithmeticError {
    DivisionByZero,
    Overflow,
}

impl IntArithmeticError {
    pub(crate) fn diagnostic(self) -> (&'static str, &'static str) {
        match self {
            Self::DivisionByZero => ("division-by-zero", "division by zero"),
            Self::Overflow => ("integer-overflow", "integer overflow"),
        }
    }
}

/// Division and remainder truncate toward zero; a remainder exists only when its quotient fits.
pub(crate) fn checked_int_binary(op: BinaryOp, left: i64, right: i64) -> Option<Result<i64, IntArithmeticError>> {
    let result = match op {
        BinaryOp::Add => left.checked_add(right),
        BinaryOp::Sub => left.checked_sub(right),
        BinaryOp::Mul => left.checked_mul(right),
        BinaryOp::Div | BinaryOp::Rem if right == 0 => return Some(Err(IntArithmeticError::DivisionByZero)),
        BinaryOp::Div => left.checked_div(right),
        BinaryOp::Rem => left.checked_rem(right),
        _ => return None,
    };
    Some(result.ok_or(IntArithmeticError::Overflow))
}

/// Bitmask `2^k - 1` when `divisor` is a positive signed 64-bit power of two
/// (`2^k` for `1 <= k <= 62`, so `2 <= divisor <= 2^62`).
///
/// Kernel-checked arithmetic equivalence (`RemPow2BitAnd.lean`, Lean v4.35.0):
/// for all `x: i64` (including `i64::MIN` and negative values) and `1 <= k <= 62`,
/// `(x % 2^k) == 0` iff `(x & (2^k - 1)) == 0`, and `x % 2^k` never fails.
#[inline]
pub(crate) fn pow2_rem_zero_mask(divisor: i64) -> Option<i64> {
    if divisor >= 2 && (divisor as u64).is_power_of_two() {
        Some(divisor - 1)
    } else {
        None
    }
}

/// Returns `Some(false)` for `==` and `Some(true)` for `!=`.
#[inline]
pub(crate) fn rem_pow2_zero_negate(op: BinaryOp) -> Option<bool> {
    match op {
        BinaryOp::Eq => Some(false),
        BinaryOp::Ne => Some(true),
        _ => None,
    }
}

/// Evaluates `((value % (mask + 1)) == 0) ^ negate` using a single bitmask test.
#[inline]
pub(crate) fn eval_rem_pow2_zero(value: i64, mask: i64, negate: bool) -> bool {
    ((value & mask) == 0) ^ negate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pow2_rem_zero_matches_checked_rem_for_all_admitted_exponents() {
        let samples = [
            i64::MIN,
            i64::MIN + 1,
            -(1i64 << 62),
            -(1i64 << 62) + 1,
            -(1i64 << 62) - 1,
            -1025,
            -1024,
            -9,
            -8,
            -7,
            -4,
            -3,
            -2,
            -1,
            0,
            1,
            2,
            3,
            4,
            7,
            8,
            9,
            1024,
            1025,
            (1i64 << 62) - 1,
            1i64 << 62,
            (1i64 << 62) + 1,
            i64::MAX - 1,
            i64::MAX,
        ];
        for k in 1..=62u32 {
            let divisor = 1i64 << k;
            let mask = pow2_rem_zero_mask(divisor).expect("2^k for 1<=k<=62 is admitted");
            assert_eq!(mask, divisor - 1);
            for &x in &samples {
                let rem = checked_int_binary(BinaryOp::Rem, x, divisor)
                    .expect("rem is an int binary op")
                    .expect("rem by 2^k never overflows or divides by zero");
                assert_eq!(eval_rem_pow2_zero(x, mask, false), rem == 0, "x={x}, k={k}");
                assert_eq!(eval_rem_pow2_zero(x, mask, true), rem != 0, "x={x}, k={k}");
            }
        }
        // Negative controls: rejected divisors
        for bad in [i64::MIN, -(1i64 << 62), -4, -2, -1, 0, 1, 3, 5, 6, 7, 9, i64::MAX] {
            assert_eq!(pow2_rem_zero_mask(bad), None, "bad divisor {bad} must be rejected");
        }
        // Negative control: signed (-1 % 2) == 1 is false, whereas (-1 & 1) == 1 is true.
        assert_ne!(checked_int_binary(BinaryOp::Rem, -1, 2).unwrap().unwrap() == 1, (-1i64 & 1) == 1);
    }
}
