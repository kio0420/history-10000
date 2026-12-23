//! 定點數，見 docs/DECISIONS.md 的 D01。

pub const FRAC_BITS: u32 = 20;
const FAST_LIMIT: u64 = 1 << 31;

/// 真值為 `raw / 2^20`。所有運算向負無限大取整，溢位時飽和。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Fx(i64);

const fn saturate(v: i128) -> i64 {
    if v > i64::MAX as i128 {
        i64::MAX
    } else if v < i64::MIN as i128 {
        i64::MIN
    } else {
        v as i64
    }
}

const fn mul_shift(a: i64, b: i64) -> i64 {
    if a.unsigned_abs() < FAST_LIMIT && b.unsigned_abs() < FAST_LIMIT {
        (a * b) >> FRAC_BITS
    } else {
        saturate((a as i128 * b as i128) >> FRAC_BITS)
    }
}

impl Fx {
    pub const ZERO: Fx = Fx(0);
    pub const ONE: Fx = Fx(1 << FRAC_BITS);
    pub const MAX: Fx = Fx(i64::MAX);

    pub const fn from_raw(raw: i64) -> Fx {
        Fx(raw)
    }

    pub const fn raw(self) -> i64 {
        self.0
    }

    pub const fn from_int(v: i64) -> Fx {
        Fx(saturate((v as i128) << FRAC_BITS))
    }

    /// `num / den`。分母小於等於 0 時回傳最大值，由呼叫端限制範圍。
    pub const fn ratio(num: i64, den: i64) -> Fx {
        if den <= 0 {
            return Fx::MAX;
        }
        if num.unsigned_abs() < 1 << (62 - FRAC_BITS) {
            Fx((num << FRAC_BITS).div_euclid(den))
        } else {
            Fx(saturate(
                ((num as i128) << FRAC_BITS).div_euclid(den as i128),
            ))
        }
    }

    /// 整數量（例如人口）乘上比例。
    pub const fn scale(self, amount: i64) -> i64 {
        mul_shift(self.0, amount)
    }
}

impl core::ops::Add for Fx {
    type Output = Fx;
    fn add(self, o: Fx) -> Fx {
        Fx(self.0.saturating_add(o.0))
    }
}

impl core::ops::Sub for Fx {
    type Output = Fx;
    fn sub(self, o: Fx) -> Fx {
        Fx(self.0.saturating_sub(o.0))
    }
}

impl core::ops::Mul for Fx {
    type Output = Fx;
    fn mul(self, o: Fx) -> Fx {
        Fx(mul_shift(self.0, o.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_toward_negative_infinity() {
        let tiny = Fx::from_raw(1);
        let half = Fx::ratio(1, 2);
        assert_eq!((tiny * half).raw(), 0);
        assert_eq!((Fx::from_raw(-1) * half).raw(), -1);
        assert_eq!(Fx::ratio(-1, 3).raw(), -349_526);
        assert_eq!(half.scale(-3), -2);
    }

    #[test]
    fn saturates_instead_of_wrapping() {
        assert_eq!(Fx::MAX * Fx::MAX, Fx::MAX);
        assert_eq!((Fx::MAX * Fx::from_int(-9)).raw(), i64::MIN);
        assert_eq!(Fx::MAX + Fx::ONE, Fx::MAX);
        assert_eq!(Fx::ratio(5, 0), Fx::MAX);
        assert_eq!(Fx::ratio(i64::MAX, 1), Fx::MAX);
        assert_eq!(Fx::from_raw(i64::MIN).scale(i64::MIN), i64::MAX);
    }

    #[test]
    fn fast_and_wide_paths_agree() {
        let edge = FAST_LIMIT as i64;
        let near = [0, 1, 7, edge - 1, edge, edge + 1, 1 << 40];
        for a in near.into_iter().chain(near.map(|v| -v)) {
            for b in near.into_iter().chain(near.map(|v| -v)) {
                let wide = saturate((a as i128 * b as i128) >> FRAC_BITS);
                assert_eq!(mul_shift(a, b), wide, "{a} * {b}");
            }
        }
        for n in [(1 << 42) - 1, 1 << 42, -(1 << 42), -(1 << 42) + 1] {
            let wide = saturate(((n as i128) << FRAC_BITS).div_euclid(7));
            assert_eq!(Fx::ratio(n, 7).raw(), wide);
        }
    }
}
