use super::fixed::{div_round, unit, unit_of};
use super::pack::{put_ints, take_ints};
use super::woody;
use crate::place::Triangle;

const ONE: i32 = 1 << 14;
const STEEPEST: i32 = ONE / 2;
const SLENDER: i128 = 6;
const SQUARINGS: usize = 6;
const WHOLE: i128 = 1 << 30;

type Spread = [[i128; 3]; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lay {
    rows: [[i32; 3]; 3],
    lying: bool,
}

pub(super) fn area(corners: [[i32; 3]; 3]) -> i128 {
    let [u, v] = [1, 2].map(|n| [0, 1, 2].map(|k| i128::from(corners[n][k]) - i128::from(corners[0][k])));
    let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    n.iter().map(|c| c * c).sum::<i128>().isqrt()
}

fn shares(spread: Spread) -> Option<Spread> {
    let all = spread[0][0] + spread[1][1] + spread[2][2];
    (all > 0).then(|| spread.map(|row| row.map(|v| v * WHOLE / all)))
}

fn squared(m: Spread) -> Spread {
    [0, 1, 2].map(|a| [0, 1, 2].map(|b| (0..3).map(|k| m[a][k] * m[k][b]).sum()))
}

fn grain(triangles: &[Triangle]) -> Option<[i32; 3]> {
    let (mut whole, mut sum) = (0_i128, [0_i128; 3]);
    for t in woody(triangles) {
        let weight = area(t.corners);
        whole += weight;
        for (k, total) in sum.iter_mut().enumerate() {
            *total += weight * t.corners.iter().map(|p| i128::from(p[k])).sum::<i128>();
        }
    }
    if whole == 0 {
        return None;
    }
    let middle = sum.map(|s| s.div_euclid(whole));
    let mut spread: Spread = [[0; 3]; 3];
    for t in woody(triangles) {
        let weight = area(t.corners);
        let away = t.corners.map(|p| [0, 1, 2].map(|k| 3 * i128::from(p[k]) - middle[k]));
        let all = [0, 1, 2].map(|k| away[0][k] + away[1][k] + away[2][k]);
        for (a, row) in spread.iter_mut().enumerate() {
            for (b, total) in row.iter_mut().enumerate() {
                *total += weight * (away.iter().map(|d| d[a] * d[b]).sum::<i128>() + all[a] * all[b]);
            }
        }
    }
    let spread = shares(spread)?;
    let mut sharp = spread;
    for _ in 0..SQUARINGS {
        sharp = shares(squared(sharp))?;
    }
    let longest = (0..3).rev().max_by_key(|&k| sharp[k][k])?;
    let axis = unit_of(sharp[longest].map(|v| v as i64), i64::from(ONE));
    let held: i128 = (0..3)
        .map(|a| (0..3).map(|b| i128::from(axis[a]) * spread[a][b] * i128::from(axis[b])).sum::<i128>())
        .sum::<i128>()
        / (i128::from(ONE) * i128::from(ONE));
    ((WHOLE - held) * SLENDER <= held).then_some(axis)
}

impl Lay {
    pub const UPRIGHT: Lay = Lay { rows: [[ONE, 0, 0], [0, ONE, 0], [0, 0, ONE]], lying: false };

    pub fn of(triangles: &[Triangle]) -> Lay {
        grain(triangles).and_then(Lay::on).unwrap_or(Lay::UPRIGHT)
    }

    fn on(grain: [i32; 3]) -> Option<Lay> {
        let g = grain.map(i64::from);
        let one = i64::from(ONE);
        let length = g.iter().map(|c| c * c).sum::<i64>();
        if grain[1].abs() > STEEPEST || (length - one * one).abs() > 4 * one {
            return None;
        }
        let side = unit_of([-g[2], 0, g[0]], one);
        let s = side.map(i64::from);
        let rise = unit_of([s[1] * g[2] - s[2] * g[1], s[2] * g[0] - s[0] * g[2], s[0] * g[1] - s[1] * g[0]], one);
        Some(Lay { rows: [side, grain, rise], lying: true })
    }

    pub fn is_lying(&self) -> bool {
        self.lying
    }

    pub fn rows(&self) -> Option<[[i32; 3]; 3]> {
        self.lying.then_some(self.rows)
    }

    pub fn inward(&self, p: [i32; 3]) -> [i32; 3] {
        if !self.lying {
            return p;
        }
        self.rows.map(|row| div_round((0..3).map(|k| i64::from(row[k]) * i64::from(p[k])).sum(), i64::from(ONE)) as i32)
    }

    pub fn outward(&self, p: [i32; 3]) -> [i32; 3] {
        if !self.lying {
            return p;
        }
        [0, 1, 2].map(|k| div_round((0..3).map(|n| i64::from(self.rows[n][k]) * i64::from(p[n])).sum(), i64::from(ONE)) as i32)
    }

    pub(crate) fn facing_inward(&self, direction: [i32; 3]) -> [i32; 3] {
        if self.lying { unit(self.inward(direction)) } else { direction }
    }

    pub(crate) fn facing_outward(&self, direction: [i32; 3]) -> [i32; 3] {
        if self.lying { unit(self.outward(direction)) } else { direction }
    }

    pub(crate) fn along(&self) -> [i32; 3] {
        unit(self.rows[1])
    }

    pub(crate) fn turned(&self, triangles: &[Triangle]) -> Vec<Triangle> {
        triangles.iter().map(|t| Triangle { corners: t.corners.map(|p| self.inward(p)), leaf: t.leaf }).collect()
    }

    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        put_ints(out, &self.rows[1]);
    }

    pub(crate) fn decode(input: &mut &[u8]) -> Option<Lay> {
        Lay::on(take_ints(input, -ONE..=ONE)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breakage::tests::{laid, tube};

    #[test]
    fn the_grain_of_a_log_is_found_whatever_way_it_lies() {
        for (turn, pitch) in [(0.0, 0.0), (0.7, 0.1), (2.4, -0.3), (4.0, 0.45), (5.5, 0.0)] {
            let lay = Lay::of(&laid(&tube(120, 2400, 16, 12), turn, pitch));
            let truth = [libm::cos(turn) * libm::cos(pitch), libm::sin(pitch), libm::sin(turn) * libm::cos(pitch)];
            let grain = lay.rows().expect("a log on the ground lies")[1].map(|v| f64::from(v) / f64::from(ONE));
            let held: f64 = (0..3).map(|k| grain[k] * truth[k]).sum();
            assert!(held.abs() > 0.9995, "{grain:?} against {truth:?}");
        }
    }

    #[test]
    fn a_standing_a_leaning_and_a_round_body_stay_upright() {
        assert!(!Lay::of(&tube(150, 6000, 24, 20)).is_lying());
        assert!(!Lay::of(&laid(&tube(150, 6000, 24, 20), 1.0, 0.8)).is_lying());
        assert!(!Lay::of(&tube(700, 900, 24, 6)).is_lying());
        assert!(!Lay::of(&laid(&tube(700, 900, 24, 6), 1.0, 0.0)).is_lying());
        assert!(!Lay::of(&[]).is_lying());
    }

    #[test]
    fn a_point_survives_the_way_in_and_out() {
        let lay = Lay::of(&laid(&tube(120, 2400, 16, 12), 0.7, 0.2));
        for p in [[900, 40, -700], [-1200, 300, 15], [2600, -90, 2600]] {
            let back = lay.outward(lay.inward(p));
            assert!((0..3).all(|k| (back[k] - p[k]).abs() <= 2), "{p:?} came back as {back:?}");
        }
        let mut bytes = Vec::new();
        lay.encode(&mut bytes);
        assert_eq!(Lay::decode(&mut bytes.as_slice()), Some(lay));
    }
}
