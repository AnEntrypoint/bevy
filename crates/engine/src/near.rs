use super::combat::strike::dist2;
use super::world::EngineWorld;

const BATCH: usize = 16;
const WIDEST: i32 = 1 << 28;

fn any_inside(xs: &[i32], ys: &[i32], (x, y): (i32, i32), side: i32) -> bool {
    let (left, top, width) = (x.wrapping_sub(side), y.wrapping_sub(side), 2 * side as u32);
    xs.iter().zip(ys).fold(0, |found, (px, py)| found | (u32::from(px.wrapping_sub(left) as u32 <= width) & u32::from(py.wrapping_sub(top) as u32 <= width))) != 0
}

pub fn each_within(w: &EngineWorld, x: i32, y: i32, radius: i32, mut each: impl FnMut(usize, i64)) {
    let reach2 = i64::from(radius) * i64::from(radius);
    let side = radius.checked_abs().filter(|&side| side <= WIDEST);
    for (batch, (xs, ys)) in w.pos_x[..w.n].chunks(BATCH).zip(w.pos_y[..w.n].chunks(BATCH)).enumerate() {
        if side.is_some_and(|side| !any_inside(xs, ys, (x, y), side)) {
            continue;
        }
        for (at, (&px, &py)) in xs.iter().zip(ys).enumerate() {
            let d2 = dist2(px, py, x, y);
            if d2 <= reach2 {
                each(batch * BATCH + at, d2);
            }
        }
    }
}

pub fn living_within(w: &EngineWorld, x: i32, y: i32, radius: i32) -> Vec<usize> {
    let mut found = Vec::new();
    each_within(w, x, y, radius, |unit, _| {
        if w.alive[unit] != 0 {
            found.push(unit);
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::load_native;

    #[test]
    fn a_search_finds_exactly_the_units_a_look_at_each_one_finds() {
        let w = load_native(include_bytes!("../../../testdata/moba/moba.osdt"), include_str!("../../../testdata/moba/attr_rules.txt"), 1024).expect("moba loads");
        assert!(w.n > BATCH);
        for unit in 0..w.n {
            let (x, y) = (w.pos_x[unit], w.pos_y[unit]);
            for radius in [0, 1, 65_536, 700_000, -700_000, 5_000_000, WIDEST, i32::MAX, i32::MIN] {
                let looked: Vec<(usize, i64)> = (0..w.n).map(|other| (other, dist2(w.pos_x[other], w.pos_y[other], x, y))).filter(|&(_, d2)| d2 <= i64::from(radius) * i64::from(radius)).collect();
                let mut found = Vec::new();
                each_within(&w, x, y, radius, |other, d2| found.push((other, d2)));
                assert_eq!(found, looked, "unit {unit} at radius {radius}");
                assert!(found.contains(&(unit, 0)));
            }
        }
    }
}
