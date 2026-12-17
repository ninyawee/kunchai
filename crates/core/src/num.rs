//! The four float functions the core needs. Without the standard library `f32` has no `ln`,
//! `exp`, `round` or `ceil`, so they are written here, in plain arithmetic that gives the same
//! bits on every target.

use core::f64::consts::{LN_2, SQRT_2};

/// Natural logarithm. Worked in `f64`, so the `f32` result is the nearest one or its neighbour.
pub fn ln(x: f32) -> f32 {
    if x.is_nan() || x < 0.0 {
        return f32::NAN;
    }
    if x == 0.0 {
        return f32::NEG_INFINITY;
    }
    if x.is_infinite() {
        return x;
    }
    // Every finite positive f32 is a normal f64: split it into 2^exponent * mantissa.
    let bits = f64::from(x).to_bits();
    let mut exponent = ((bits >> 52) & 0x7ff) as i32 - 1023;
    let mut mantissa = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if mantissa > SQRT_2 {
        mantissa *= 0.5;
        exponent += 1;
    }
    // ln(m) = 2 (s + s^3/3 + s^5/5 + ...) with s = (m - 1) / (m + 1), |s| < 0.172.
    let s = (mantissa - 1.0) / (mantissa + 1.0);
    let square = s * s;
    let mut sum = 0.0;
    let mut power = s;
    let mut odd = 1.0;
    for _ in 0..12 {
        sum += power / odd;
        power *= square;
        odd += 2.0;
    }
    (2.0 * sum + f64::from(exponent) * LN_2) as f32
}

/// e to the power `x`.
pub fn exp(x: f32) -> f32 {
    if x.is_nan() {
        return x;
    }
    if x > 89.0 {
        return f32::INFINITY;
    }
    if x < -104.0 {
        return 0.0;
    }
    // e^x = 2^k * e^r with |r| <= ln(2) / 2.
    let x = f64::from(x);
    let quotient = x / LN_2;
    let k = if quotient >= 0.0 {
        (quotient + 0.5) as i64
    } else {
        (quotient - 0.5) as i64
    };
    let r = x - k as f64 * LN_2;
    let mut sum = 1.0;
    let mut term = 1.0;
    for n in 1..18 {
        term *= r / f64::from(n);
        sum += term;
    }
    // k is within -151..=129 here, so 2^k is a normal f64.
    let scale = f64::from_bits(((k + 1023) as u64) << 52);
    (sum * scale) as f32
}

/// The whole number at or above `x`.
pub fn ceil(x: f32) -> f32 {
    // At 2^23 and beyond every f32 is already whole.
    if x.is_nan() || x.abs() >= 8_388_608.0 {
        return x;
    }
    let whole = x as i32 as f32;
    if x > whole { whole + 1.0 } else { whole }
}

/// The nearest whole number, halves away from zero.
pub fn round(x: f32) -> f32 {
    if x.is_nan() || x.abs() >= 8_388_608.0 {
        return x;
    }
    let whole = x as i32 as f32;
    let rest = x - whole;
    if rest >= 0.5 {
        whole + 1.0
    } else if rest <= -0.5 {
        whole - 1.0
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Positive floats across the whole range, with the small counts and shares the decoder
    /// really takes logarithms of.
    fn samples() -> impl Iterator<Item = f32> {
        let spread = (0..200_000u32).map(|i| f32::from_bits(i.wrapping_mul(10_737) + 1));
        let shares = (1..20_000u32).map(|i| i as f32 / 20_000.0);
        let counts = (1..20_000u32).map(|i| i as f32);
        spread.chain(shares).chain(counts).filter(|x| x.is_finite())
    }

    fn ulps_apart(a: f32, b: f32) -> u32 {
        if a == b {
            return 0;
        }
        (a.to_bits() as i64 - b.to_bits() as i64).unsigned_abs() as u32
    }

    #[test]
    fn ln_is_the_standard_one_to_the_last_bit_or_its_neighbour() {
        for x in samples() {
            let (ours, theirs) = (ln(x), x.ln());
            assert!(
                ulps_apart(ours, theirs) <= 1,
                "ln({x}) {ours} against {theirs}"
            );
        }
        assert!(ln(-1.0).is_nan() && ln(f32::NAN).is_nan());
        assert_eq!(ln(0.0), f32::NEG_INFINITY);
        assert_eq!(ln(f32::INFINITY), f32::INFINITY);
        assert_eq!(ln(1.0), 0.0);
        assert!(ln(f32::MIN_POSITIVE).is_finite());
    }

    #[test]
    fn exp_is_the_standard_one_to_the_last_bit_or_its_neighbour() {
        for i in -104_000..89_000 {
            let x = i as f32 / 1000.0;
            let (ours, theirs) = (exp(x), x.exp());
            assert!(
                ulps_apart(ours, theirs) <= 1,
                "exp({x}) {ours} against {theirs}"
            );
        }
        assert_eq!(exp(0.0), 1.0);
        assert_eq!(exp(1000.0), f32::INFINITY);
        assert_eq!(exp(-1000.0), 0.0);
        assert!(exp(f32::NAN).is_nan());
    }

    #[test]
    fn round_and_ceil_are_the_standard_ones() {
        let odd = [
            0.0,
            -0.0,
            0.5,
            -0.5,
            1.5,
            -1.5,
            2.5,
            0.49999997,
            8_388_607.5,
            1e30,
            -1e30,
        ];
        let fine = (-40_000..40_000).map(|i| i as f32 / 16.0);
        let wide = (0..100_000u32).map(|i| f32::from_bits(i.wrapping_mul(42_949)));
        for x in odd
            .into_iter()
            .chain(fine)
            .chain(wide)
            .filter(|x| !x.is_nan())
        {
            assert_eq!(round(x), x.round(), "round({x})");
            assert_eq!(ceil(x), x.ceil(), "ceil({x})");
        }
        assert!(round(f32::NAN).is_nan() && ceil(f32::NAN).is_nan());
    }
}
