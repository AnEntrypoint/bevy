use crate::place::{Place, Shape, Spot};

pub const TURN: i32 = 1 << 16;
pub const QUARTER: i32 = TURN / 4;
const TAU_Q28: i64 = 1_686_629_713;
const FAR_MM: i64 = 1 << 28;

pub fn div_round(a: i64, b: i64) -> i64 {
    (2 * a + b).div_euclid(2 * b)
}

pub fn div_ceil(a: i64, b: i64) -> i64 {
    -(-a).div_euclid(b)
}

pub fn unit_of(from: [i64; 3], one: i64) -> [i32; 3] {
    let mut v = from;
    while v.iter().any(|c| c.abs() >= 1 << 20) {
        v = v.map(|c| c / 2);
    }
    let length = (v.iter().map(|c| c * c).sum::<i64>() << 20).isqrt();
    if length == 0 {
        return [0; 3];
    }
    v.map(|c| div_round(c * one * 1024, length) as i32)
}

pub fn unit(v: [i32; 3]) -> [i32; 3] {
    unit_of(v.map(i64::from), 1024)
}

pub fn cross(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    let (a, b) = (a.map(i64::from), b.map(i64::from));
    unit_of([a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]], 1024)
}

pub fn along(d: [i32; 3], p: [i32; 3]) -> i32 {
    ((0..3).map(|k| i64::from(d[k]) * i64::from(p[k])).sum::<i64>() / 1024) as i32
}

pub fn stepped(p: [i32; 3], dir: [i32; 3], length: i32) -> [i32; 3] {
    [0, 1, 2].map(|k| p[k] + dir[k] * length / 1024)
}

pub fn sine(turn: i32) -> i32 {
    let whole = i64::from(turn.rem_euclid(TURN));
    let (sign, half) = if whole >= 32_768 { (-1, whole - 32_768) } else { (1, whole) };
    let t = if half > 16_384 { 32_768 - half } else { half };
    let x = (t * TAU_Q28) >> 16;
    let square = (x * x) >> 28;
    let (mut term, mut sum) = (x, x);
    for k in 1..7_i64 {
        term = -((term * square) >> 28) / (2 * k * (2 * k + 1));
        sum += term;
    }
    (sign * div_round(sum, 1 << 12)) as i32
}

pub fn cosine(turn: i32) -> i32 {
    sine(turn.wrapping_add(QUARTER))
}

pub fn turned(yaw_q16: i32, [x, z]: [i32; 2]) -> [i32; 2] {
    let (c, s) = (i64::from(cosine(yaw_q16)), i64::from(sine(yaw_q16)));
    let (x, z) = (i64::from(x), i64::from(z));
    [div_round(x * c + z * s, 1 << 16) as i32, div_round(z * c - x * s, 1 << 16) as i32]
}

pub fn unturned(yaw_q16: i32, at: [i32; 2]) -> [i32; 2] {
    turned(yaw_q16.wrapping_neg(), at)
}

pub fn to_spot(shape: &Shape, local: [i32; 3]) -> Spot {
    let [u, v] = turned(shape.yaw_q16, [local[0], local[2]]);
    Spot { place: shape.root.place.moved(u, v), height_mm: shape.root.height_mm + local[1] }
}

pub fn to_local(shape: &Shape, spot: Spot) -> Option<[i32; 3]> {
    let root: Place = shape.root.place;
    if spot.place.face != root.face {
        return None;
    }
    let apart = |a: i32, b: i32| (i64::from(a) - i64::from(b)).clamp(-FAR_MM, FAR_MM) as i32;
    let [x, z] = unturned(shape.yaw_q16, [apart(spot.place.u, root.u), apart(spot.place.v, root.v)]);
    Some([x, apart(spot.height_mm, shape.root.height_mm), z])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_integer_sine_is_the_sine() {
        for turn in (-70_000..140_000).step_by(37) {
            let truth = libm::sin(f64::from(turn) * std::f64::consts::TAU / 65_536.0) * 65_536.0;
            assert!((f64::from(sine(turn)) - truth).abs() <= 1.0, "{turn}");
        }
        assert_eq!(sine(QUARTER), TURN);
        assert_eq!(cosine(0), TURN);
    }

    #[test]
    fn a_unit_vector_has_length_one_whatever_its_scale() {
        for v in [[127, 0, 90], [-90_000, 40, 7], [1, 1, 1], [0, -3, 0]] {
            let u = unit(v);
            let length = u.iter().map(|c| c * c).sum::<i32>().isqrt();
            assert!((1022..=1025).contains(&length), "{v:?} gives {u:?}");
        }
        assert_eq!(unit([0; 3]), [0; 3]);
    }

    #[test]
    fn turning_there_and_back_returns_the_point_within_a_millimetre() {
        for yaw in (0..TURN).step_by(1711) {
            let at = [18_250, -7_333];
            let back = unturned(yaw, turned(yaw, at));
            assert!((back[0] - at[0]).abs() <= 1 && (back[1] - at[1]).abs() <= 1, "{yaw}");
        }
        assert_eq!(turned(QUARTER, [0, 1000]), [1000, 0]);
    }
}
