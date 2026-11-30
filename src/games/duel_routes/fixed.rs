pub const FRAC_BITS: u32 = 16;
pub const ONE: i32 = 1 << FRAC_BITS;
pub const TICK_HZ: f64 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Fix(pub i32);

impl Fix {
    pub const fn from_int(value: i32) -> Self {
        Fix(value << FRAC_BITS)
    }

    pub fn mul(self, other: Fix) -> Fix {
        Fix(((i64::from(self.0) * i64::from(other.0)) >> FRAC_BITS) as i32)
    }

    pub fn div(self, other: Fix) -> Fix {
        Fix((((i64::from(self.0)) << FRAC_BITS) / i64::from(other.0)) as i32)
    }

    pub fn to_int_floor(self) -> i32 {
        self.0 >> FRAC_BITS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn q16_16_round_trips_and_multiplies_exactly() {
        assert_eq!(Fix::from_int(3).to_int_floor(), 3);
        assert_eq!(Fix::from_int(3).mul(Fix::from_int(4)), Fix::from_int(12));
        assert_eq!(Fix::from_int(3).div(Fix::from_int(2)).0, ONE + ONE / 2);
        assert_eq!(Fix(-ONE / 2).to_int_floor(), -1);
    }
}
