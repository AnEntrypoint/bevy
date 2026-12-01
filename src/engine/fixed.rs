pub const SHIFT: u32 = 16;
pub const ONE: i32 = 1 << SHIFT;
pub const HALF: i32 = ONE >> 1;

pub fn from_int(v: i32) -> i32 {
    v << SHIFT
}

pub fn to_int(v: i32) -> i32 {
    v >> SHIFT
}

pub fn round(v: i32) -> i32 {
    v.wrapping_add(HALF) >> SHIFT
}

pub fn from_milli(m: i32) -> i32 {
    ((m as i64 * ONE as i64) / 1000) as i32
}

pub fn isqrt(n: i32) -> i32 {
    if n <= 1 {
        return n;
    }
    let mut r = n;
    loop {
        let q = n / r;
        if q >= r {
            break;
        }
        r = (r + q) >> 1;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isqrt_is_the_floor_root() {
        for n in 0..1000 {
            let r = isqrt(n);
            assert!(r * r <= n && (r + 1) * (r + 1) > n, "n = {n}");
        }
    }

    #[test]
    fn cells_round_trip_through_fixed_point() {
        assert_eq!(to_int(from_int(7)), 7);
        assert_eq!(round(from_int(7) + HALF), 8);
    }
}
