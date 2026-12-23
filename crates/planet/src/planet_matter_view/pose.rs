use bevy::math::{DAffine3, DMat3, DVec3, Vec3};
use jayzee_world::breakage::PieceQ;
use jayzee_world::clock::TICKS_PER_SECOND;
use std::f64::consts::TAU;

const TOWARDS_ONE: f64 = 16_384.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posed {
    pivot: DVec3,
    towards: [f64; 2],
    angle: f64,
    shift: DVec3,
}

fn real(v: [i32; 3]) -> DVec3 {
    DVec3::from_array(v.map(f64::from))
}

impl Posed {
    pub fn between(from: &PieceQ, to: &PieceQ, fraction: f64) -> Posed {
        let angle = |pose: &PieceQ| f64::from(pose.angle_q16) * TAU / 65_536.0;
        Posed {
            pivot: real(from.pivot),
            towards: from.towards.map(|d| f64::from(d) / TOWARDS_ONE),
            angle: angle(from) + (angle(to) - angle(from)) * fraction,
            shift: real(from.shift).lerp(real(to.shift), fraction),
        }
    }

    pub fn is_still(&self) -> bool {
        self.angle == 0.0 && self.shift == DVec3::ZERO
    }

    pub fn matrix(&self) -> DAffine3 {
        let [dx, dz] = self.towards;
        let (sin, cos) = (libm::sin(self.angle), libm::cos(self.angle));
        let swung = |v: DVec3| {
            let ahead = v.x * dx + v.z * dz;
            let reach = ahead * (cos - 1.0) + v.y * sin;
            DVec3::new(v.x + reach * dx, v.y * cos - ahead * sin, v.z + reach * dz)
        };
        let matrix3 = DMat3::from_cols(swung(DVec3::X), swung(DVec3::Y), swung(DVec3::Z));
        DAffine3 { matrix3, translation: self.pivot + self.shift - matrix3 * self.pivot }
    }
}

pub fn in_world(body_to_world: &DAffine3, pose: &DAffine3) -> DAffine3 {
    *body_to_world * *pose * body_to_world.inverse()
}

pub fn turn_rate(now: &DAffine3, next: &DAffine3) -> Vec3 {
    let step = next.matrix3 * now.matrix3.inverse();
    let twist = DVec3::new(step.y_axis.z - step.z_axis.y, step.z_axis.x - step.x_axis.z, step.x_axis.y - step.y_axis.x) * 0.5;
    (twist * f64::from(TICKS_PER_SECOND)).as_vec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_matrix_moves_points_where_the_world_rules_put_them() {
        for (angle_q16, towards) in [(0, [16_384, 0]), (4_000, [11_585, 11_585]), (15_800, [0, -16_384]), (-900, [-9_830, 13_107])] {
            let pose = PieceQ { pivot: [120, 640, -80], towards, angle_q16, shift: [30, -210, 12], moving: true };
            let matrix = Posed::between(&pose, &pose, 0.7).matrix();
            for point in [[0, 0, 0], [140, 5_200, -60], [-900, 7_000, 1_400]] {
                let gap = matrix.transform_point3(real(point)) - real(pose.apply(point));
                assert!(gap.length() < 4.0, "{angle_q16} {point:?} {gap:?}");
            }
        }
        assert!(Posed::between(&PieceQ::STILL, &PieceQ::STILL, 0.5).is_still());
    }

    #[test]
    fn a_fall_drawn_between_two_ticks_lies_between_them() {
        let at = |angle_q16: i32| PieceQ { pivot: [0; 3], towards: [16_384, 0], angle_q16, shift: [0, -angle_q16 / 40, 0], moving: true };
        let tip = |fraction: f64| Posed::between(&at(2_000), &at(2_600), fraction).matrix().transform_point3(DVec3::new(0.0, 8_000.0, 0.0));
        let steps: Vec<f64> = (0..8).map(|n| (tip(f64::from(n + 1) / 8.0) - tip(f64::from(n) / 8.0)).length()).collect();
        let (least, most) = steps.iter().fold((f64::MAX, 0.0f64), |(least, most), step| (least.min(*step), most.max(*step)));
        assert!(least > 0.0 && most / least < 1.05, "{steps:?}");
    }

    #[test]
    fn the_turn_rate_is_the_angle_a_piece_turns_in_a_second() {
        let turned = |angle: f64| DAffine3 { matrix3: DMat3::from_axis_angle(DVec3::Z, angle), translation: DVec3::ZERO };
        let rate = turn_rate(&turned(0.4), &turned(0.45));
        assert!((rate - Vec3::new(0.0, 0.0, 0.8)).length() < 0.01, "{rate:?}");
    }
}
