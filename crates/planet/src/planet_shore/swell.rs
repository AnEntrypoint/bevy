use crate::planet_water::surface::{SeaFace, SeaPhase};
use jayzee_world::sea;
use std::f64::consts::PI;

fn travelled(seconds: f64) -> [[f64; 2]; sea::PHASES] {
    let [then, start] = [seconds, 0.0].map(|at| sea::phases(at, [0.0; 2]));
    let whole = |phase: &sea::Phase| [0, 1].map(|axis| f64::from(phase.cell[axis]) + f64::from(phase.part[axis]));
    std::array::from_fn(|index| {
        let (then, start) = (whole(&then[index]), whole(&start[index]));
        [then[0] - start[0], then[1] - start[1]]
    })
}

fn moved_back(phase: &SeaPhase, way: [f64; 2]) -> SeaPhase {
    let mut moved = *phase;
    for (axis, way) in way.into_iter().enumerate() {
        let part = f64::from(phase.part[axis]) - way;
        let crossed = part.floor();
        moved.angle[axis] = (f64::from(phase.angle[axis]) - way).rem_euclid(PI) as f32;
        moved.part[axis] = (part - crossed) as f32;
        moved.cell[axis] = phase.cell[axis].wrapping_add(crossed as i32);
    }
    moved
}

pub fn held_back<const N: usize>(faces: &[SeaFace; N], behind_s: f64) -> [SeaFace; N] {
    if behind_s == 0.0 {
        return *faces;
    }
    let ways = travelled(behind_s);
    faces.map(|face| SeaFace { phases: std::array::from_fn(|index| moved_back(&face.phases[index], ways[index])), ..face })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_water::surface::sea_phases;
    use bevy::math::Vec3;

    fn face(seconds: f64, at_m: [f64; 2]) -> [SeaFace; 1] {
        [SeaFace { phases: sea_phases(seconds, at_m), axis_u: Vec3::X, axis_v: Vec3::Y, axis_n: Vec3::Z, camera: Vec3::splat(0.5) }]
    }

    fn round_gap(a: f32, b: f32, period: f64) -> f64 {
        let gap = (f64::from(a) - f64::from(b)).rem_euclid(period);
        gap.min(period - gap)
    }

    #[test]
    fn a_sea_held_back_is_the_sea_of_that_earlier_moment() {
        for (seconds, at_m) in [(40.0, [12.5, -7.25]), (91_234.5, [51_000.0, 38_123.0])] {
            for behind_s in [0.004, 0.7, 33.0, -0.01] {
                let [held] = held_back(&face(seconds, at_m), behind_s);
                let [earlier] = face(seconds - behind_s, at_m);
                for (index, (held, earlier)) in held.phases.iter().zip(&earlier.phases).enumerate() {
                    for axis in 0..2 {
                        assert!(round_gap(held.angle[axis], earlier.angle[axis], PI) < 1e-3, "phase {index} axis {axis} {behind_s} s back");
                        let place = |phase: &SeaPhase| f64::from(phase.cell[axis]) + f64::from(phase.part[axis]);
                        assert!((place(held) - place(earlier)).abs() < 1e-3, "phase {index} axis {axis} {behind_s} s back");
                        assert!((0.0..=1.0).contains(&held.part[axis]));
                    }
                }
            }
        }
    }

    #[test]
    fn a_sea_that_is_not_late_is_untouched() {
        let now = face(512.25, [3.0, 4.0]);
        assert_eq!(held_back(&now, 0.0), now);
        assert_ne!(held_back(&now, 0.2), now);
    }
}
