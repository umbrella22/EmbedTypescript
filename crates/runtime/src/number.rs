extern crate alloc;

use alloc::string::String;
use core::num::NonZeroU32;

const SIGN: u64 = 1 << 63;
const FRACTION_BITS: u32 = 52;
const IMPLICIT_BIT: u64 = 1 << FRACTION_BITS;

// Decode exact integer magnitudes without the soft-float casts and
// comparison that RV32 otherwise needs to validate a draw coordinate.
#[inline]
fn integer_magnitude(bits: u64) -> Option<u64> {
    let exponent = ((bits >> FRACTION_BITS) as u32 & 0x7ff).wrapping_sub(1023);
    if exponent > FRACTION_BITS {
        return (bits & !SIGN == 0).then_some(0);
    }
    let significand = (bits & (IMPLICIT_BIT - 1)) | IMPLICIT_BIT;
    let shift = FRACTION_BITS - exponent;
    let integer = significand >> shift;
    (integer << shift == significand).then_some(integer)
}

fn u32_magnitude(bits: u64) -> Option<u32> {
    // Keep the leading bit and 31 fraction bits. All lower bits must be
    // zero for any uint32 magnitude. Both variable shifts now fit in a
    // single machine word even on RV32.
    let exponent = ((bits >> FRACTION_BITS) as u32 & 0x7ff).wrapping_sub(1023);
    if exponent >= 32 {
        return (bits & !SIGN == 0).then_some(0);
    }
    const DROP: u32 = FRACTION_BITS - 31;
    if bits & ((1 << DROP) - 1) != 0 {
        return None;
    }
    let significand = (bits >> DROP) as u32 | (1 << 31);
    let shift = 31 - exponent;
    let integer = significand >> shift;
    (integer << shift == significand).then_some(integer)
}

pub fn i32_value(value: f64) -> Result<i32, String> {
    let bits = value.to_bits();
    let limit = i32::MAX as u32 + u32::from(bits & SIGN != 0);
    let Some(magnitude) = u32_magnitude(bits).filter(|&magnitude| magnitude <= limit) else {
        return Err("expected int32".into());
    };
    Ok(if bits & SIGN == 0 {
        magnitude as i32
    } else {
        (magnitude as i32).wrapping_neg()
    })
}

pub fn u32_value(value: f64) -> Result<u32, String> {
    u32_magnitude(value.to_bits())
        .filter(|&magnitude| magnitude == 0 || !value.is_sign_negative())
        .ok_or_else(|| "expected uint32".into())
}

#[inline]
pub fn remainder(value: f64, divisor: f64) -> f64 {
    let bits = value.to_bits();
    if let Some(denominator) = u32_magnitude(divisor.to_bits()).filter(|&n| n != 0)
        && let Some(magnitude) = integer_magnitude(bits)
    {
        let remainder = match u32::try_from(magnitude) {
            Ok(small) => small % denominator,
            Err(_) => (magnitude % u64::from(denominator)) as u32,
        };
        return f64::from_bits(f64::from(remainder).to_bits() | (bits & SIGN));
    }
    // On Linux, '%' can pull compiler_builtins' fmod and its unwinder
    // into a no_std C archive. Use the existing pure Rust math dependency.
    libm::fmod(value, divisor)
}

#[inline]
pub fn integer_floor_div(value: f64, divisor: NonZeroU32) -> Option<f64> {
    let bits = value.to_bits();
    let magnitude = u32_magnitude(bits)?;
    let divisor = divisor.get();
    // With uint32 operands the distance to the next integer exceeds
    // binary64 rounding for nonintegral quotients.
    Some(if bits & SIGN == 0 {
        f64::from(magnitude / divisor)
    } else {
        -f64::from(magnitude.div_ceil(divisor))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_integers_match_the_original_number_boundary() {
        fn check(value: f64) {
            let signed = value as i32;
            let unsigned = value as u32;
            assert_eq!(
                i32_value(value).ok(),
                (f64::from(signed) == value).then_some(signed),
                "{value:?}"
            );
            assert_eq!(
                u32_value(value).ok(),
                (f64::from(unsigned) == value).then_some(unsigned),
                "{value:?}"
            );
        }

        for value in [
            -0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::from_bits(1),
            f64::from(i32::MIN),
            f64::from(i32::MAX),
            f64::from(u32::MAX),
        ] {
            for delta in [0.0, -1.0, 1.0, -0.5, 0.5] {
                check(value + delta);
            }
            check(value);
        }

        // Check the low bits discarded by both stages of the uint32 path.
        for shift in 0..32 {
            let n = f64::from(1u32 << shift);
            for bits in [n.to_bits() - 1, n.to_bits(), n.to_bits() + 1] {
                check(f64::from_bits(bits));
                check(-f64::from_bits(bits));
            }
            check(n + 0.5);
            check(-n - 0.5);
        }

        let mut bits = 0x6a09_e667_f3bc_c909_u64;
        for _ in 0..20_000 {
            bits ^= bits << 13;
            bits ^= bits >> 7;
            bits ^= bits << 17;
            check(f64::from_bits(bits));
            check(f64::from(bits as u32));
            check(f64::from(bits as i32));
        }
    }

    #[test]
    fn remainder_preserves_signed_zero_and_float_fallback() {
        for value in [
            -0.0,
            0.0,
            -12.0,
            17.0,
            f64::from(u32::MAX),
            -f64::from(u32::MAX),
            17.25,
            -17.25,
            4_294_967_297.0,
            -4_294_967_304.0,
            103_661_183_075_826.0,
            9_007_199_254_740_991.0,
            9_007_199_254_740_992.0,
            f64::INFINITY,
            f64::NAN,
        ] {
            for divisor in [
                1.0,
                12.0,
                -12.0,
                0.0,
                3.5,
                2_147_483_647.0,
                4_294_967_297.0,
                f64::INFINITY,
            ] {
                let expected = value % divisor;
                let actual = remainder(value, divisor);
                if expected.is_nan() {
                    assert!(actual.is_nan());
                } else {
                    assert_eq!(
                        expected.to_bits(),
                        actual.to_bits(),
                        "{value:?} % {divisor}"
                    );
                }
            }
        }
    }

    #[test]
    fn floor_division_matches_number_arithmetic() {
        for value in [
            -0.0,
            -1.0,
            -12.0,
            -13.0,
            17.0,
            17.25,
            -17.25,
            f64::from(u32::MAX),
            -f64::from(u32::MAX),
            4_294_967_297.0,
            f64::NAN,
            f64::INFINITY,
        ] {
            for divisor in [1, 12, u32::MAX - 1, u32::MAX] {
                let expected = (value / f64::from(divisor)).floor();
                let actual = integer_floor_div(value, NonZeroU32::new(divisor).unwrap());
                if value.abs() <= f64::from(u32::MAX) && value.fract() == 0.0 {
                    assert_eq!(expected.to_bits(), actual.unwrap().to_bits());
                } else {
                    assert_eq!(actual, None);
                }
            }
        }
    }
}
