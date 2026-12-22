use super::ops_jsgen::V3;
use crate::vec3::dot;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plot {
    pub up: V3,
    pub right: V3,
    pub back: V3,
    pub half_m: [f64; 2],
}

impl Plot {
    pub fn outside_m(&self, dir: V3, radius: f64) -> f64 {
        let rise = dot(dir, self.up);
        if rise <= 0.0 {
            return f64::INFINITY;
        }
        let past = |axis: V3, half: f64| (dot(dir, axis) / rise * radius).abs().max(half) - half;
        past(self.right, self.half_m[0]).hypot(past(self.back, self.half_m[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::Plot;
    use crate::vec3::normalise;

    const RADIUS: f64 = 63_600.0;

    fn plot() -> Plot {
        Plot { up: [0.0, 1.0, 0.0], right: [1.0, 0.0, 0.0], back: [0.0, 0.0, 1.0], half_m: [100.0, 50.0] }
    }

    fn at(x: f64, z: f64) -> [f64; 3] {
        normalise([x, RADIUS, z])
    }

    #[test]
    fn the_distance_is_zero_inside_and_grows_from_the_nearest_edge_or_corner() {
        let outside = |x: f64, z: f64| plot().outside_m(at(x, z), RADIUS);
        assert_eq!(outside(0.0, 0.0), 0.0);
        assert_eq!(outside(-99.9, 49.9), 0.0);
        assert!((outside(110.0, 0.0) - 10.0).abs() < 1e-6);
        assert!((outside(0.0, -57.0) - 7.0).abs() < 1e-6);
        assert!((outside(103.0, 54.0) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn the_far_side_of_the_globe_is_outside() {
        assert_eq!(plot().outside_m([0.0, -1.0, 0.0], RADIUS), f64::INFINITY);
        assert_eq!(plot().outside_m([1.0, 0.0, 0.0], RADIUS), f64::INFINITY);
    }
}
