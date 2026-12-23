use crate::height::anchor::FACE_FRAME;
use bevy::math::{DAffine3, DMat3, DVec3};
use jayzee_world::place::{Place, Shape, Spot};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

const MM_PER_M: f64 = 1000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chart {
    pub centre: DVec3,
    pub radius_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fine {
    pub face: u8,
    pub u: f64,
    pub v: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tangents {
    pub along_u: DVec3,
    pub up: DVec3,
    pub along_v: DVec3,
}

impl Fine {
    pub fn of(spot: Spot) -> Fine {
        Fine { face: spot.place.face, u: f64::from(spot.place.u), v: f64::from(spot.place.v), height: f64::from(spot.height_mm) }
    }

    pub fn spot(&self) -> Spot {
        Spot { place: Place { face: self.face, u: libm::floor(self.u + 0.5) as i32, v: libm::floor(self.v + 0.5) as i32 }, height_mm: libm::floor(self.height + 0.5) as i32 }
    }

    pub fn raised(self, by_mm: f64) -> Fine {
        Fine { height: self.height + by_mm, ..self }
    }

    pub fn moved(self, du: f64, dv: f64) -> Fine {
        Fine { u: self.u + du, v: self.v + dv, ..self }
    }

    pub fn toward(self, other: Fine, share: f64) -> Fine {
        if self.face != other.face {
            return if share < 0.5 { self } else { other };
        }
        let mix = |a: f64, b: f64| a + (b - a) * share;
        Fine { face: self.face, u: mix(self.u, other.u), v: mix(self.v, other.v), height: mix(self.height, other.height) }
    }
}

fn face_axes(face: u8) -> [DVec3; 3] {
    let (centre, u, v) = FACE_FRAME[usize::from(face) % FACE_FRAME.len()];
    [centre, u, v].map(DVec3::from_array)
}

pub fn face_of(dir: DVec3) -> u8 {
    crate::height::placement::cube_face_of(dir.x, dir.y, dir.z) as u8
}

pub fn left_handed_body_offset(yaw_q16: i32, [x, y, z]: [f64; 3]) -> [f64; 3] {
    let turn = f64::from(yaw_q16) * TAU / 65_536.0;
    let (s, c) = (libm::sin(turn), libm::cos(turn));
    [x * c + z * s, y, z * c - x * s]
}

pub fn winding_for_right_handed_drawing([a, b, c]: [[i32; 3]; 3]) -> [[i32; 3]; 3] {
    [a, c, b]
}

impl Chart {
    pub fn left_handed_body_point_to_world(&self, shape: &Shape, local_mm: [f64; 3]) -> DVec3 {
        let [du, rise, dv] = left_handed_body_offset(shape.yaw_q16, local_mm);
        self.world(Fine::of(shape.root).moved(du, dv).raised(rise))
    }

    pub fn left_handed_body_to_world(&self, shape: &Shape) -> DAffine3 {
        let root = Fine::of(shape.root);
        let column = |axis: [f64; 3]| self.world_offset(root, left_handed_body_offset(shape.yaw_q16, axis));
        let matrix3 = DMat3::from_cols(column([1.0, 0.0, 0.0]), column([0.0, 1.0, 0.0]), column([0.0, 0.0, 1.0]));
        DAffine3 { matrix3, translation: self.world(root) }
    }

    pub fn face_span_mm(&self) -> i32 {
        (FRAC_PI_2 * self.radius_m * MM_PER_M) as i32
    }

    pub fn contains(&self, place: Place) -> bool {
        let span = self.face_span_mm();
        usize::from(place.face) < FACE_FRAME.len() && (0..=span).contains(&place.u) && (0..=span).contains(&place.v)
    }

    pub fn at_home(&self, at: Fine) -> Fine {
        let span = f64::from(self.face_span_mm());
        let home = if (0.0..=span).contains(&at.u) && (0.0..=span).contains(&at.v) { at } else { self.locate(self.world(at)) };
        Fine { u: home.u.clamp(0.0, span), v: home.v.clamp(0.0, span), ..home }
    }

    fn angle(&self, mm: f64) -> f64 {
        mm / (self.radius_m * MM_PER_M) - FRAC_PI_4
    }

    fn arc_mm(&self, angle: f64) -> f64 {
        (angle + FRAC_PI_4) * self.radius_m * MM_PER_M
    }

    pub fn dir(&self, face: u8, u: f64, v: f64) -> DVec3 {
        let [centre, along_u, along_v] = face_axes(face);
        (centre + along_u * libm::tan(self.angle(u)) + along_v * libm::tan(self.angle(v))).normalize()
    }

    pub fn world(&self, at: Fine) -> DVec3 {
        self.centre + self.dir(at.face, at.u, at.v) * (self.radius_m + at.height / MM_PER_M)
    }

    pub fn locate(&self, world: DVec3) -> Fine {
        self.locate_on(face_of(world - self.centre), world)
    }

    pub fn locate_on(&self, face: u8, world: DVec3) -> Fine {
        let offset = world - self.centre;
        let [centre, along_u, along_v] = face_axes(face);
        let depth = offset.dot(centre);
        Fine {
            face,
            u: self.arc_mm(libm::atan2(offset.dot(along_u), depth)),
            v: self.arc_mm(libm::atan2(offset.dot(along_v), depth)),
            height: (offset.length() - self.radius_m) * MM_PER_M,
        }
    }

    pub fn tangents(&self, at: Fine) -> Tangents {
        let [centre, axis_u, axis_v] = face_axes(at.face);
        let (tu, tv) = (libm::tan(self.angle(at.u)), libm::tan(self.angle(at.v)));
        let spoke = centre + axis_u * tu + axis_v * tv;
        let length = spoke.length();
        let up = spoke / length;
        let lift = (self.radius_m + at.height / MM_PER_M) / (length * self.radius_m * MM_PER_M);
        let slide = |axis: DVec3, t: f64| (axis - up * axis.dot(up)) * ((1.0 + t * t) * lift);
        Tangents { along_u: slide(axis_u, tu), up, along_v: slide(axis_v, tv) }
    }

    pub fn chart_offset(&self, at: Fine, metres: DVec3) -> [f64; 3] {
        let frame = self.tangents(at);
        let (uu, uv, vv) = (frame.along_u.dot(frame.along_u), frame.along_u.dot(frame.along_v), frame.along_v.dot(frame.along_v));
        let (du, dv) = (metres.dot(frame.along_u), metres.dot(frame.along_v));
        let determinant = uu * vv - uv * uv;
        [(du * vv - dv * uv) / determinant, metres.dot(frame.up) * MM_PER_M, (dv * uu - du * uv) / determinant]
    }

    pub fn world_offset(&self, at: Fine, chart_mm: [f64; 3]) -> DVec3 {
        let frame = self.tangents(at);
        frame.along_u * chart_mm[0] + frame.up * (chart_mm[1] / MM_PER_M) + frame.along_v * chart_mm[2]
    }

    pub fn gaze(&self, at: Fine, yaw: f64, pitch: f64) -> DVec3 {
        let frame = self.tangents(at);
        let level = (frame.along_u * libm::sin(yaw) + frame.along_v * libm::cos(yaw)).normalize();
        level * libm::cos(pitch) + frame.up * libm::sin(pitch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_lod::quadtree::NodeKey;

    const CHART: Chart = Chart { centre: DVec3::new(12.0, -7.0, 3.0), radius_m: 63_600.0 };

    fn samples() -> Vec<Place> {
        let span = CHART.face_span_mm();
        let steps = [1, span / 7, span / 2, span / 5 * 4, span - 1];
        (0..6u8).flat_map(|face| steps.into_iter().flat_map(move |u| steps.into_iter().map(move |v| Place { face, u, v }))).collect()
    }

    #[test]
    fn every_face_round_trips_to_the_millimetre() {
        for place in samples() {
            for height_mm in [-43_000, 0, 1_700, 378_000] {
                let spot = Spot { place, height_mm };
                assert_eq!(CHART.locate(CHART.world(Fine::of(spot))).spot(), spot);
            }
        }
    }

    #[test]
    fn a_place_is_the_same_point_as_the_quadtree_corner_with_its_indices() {
        let span = std::f64::consts::FRAC_PI_2 * CHART.radius_m * 1000.0;
        for face in 0..6u8 {
            for (level, x, y) in [(1u8, 0u32, 1u32), (3, 5, 2), (6, 17, 60)] {
                let cells = f64::from(1u32 << level);
                let corner = NodeKey { face, level, x, y }.dir(0.0, 0.0);
                let ours = CHART.dir(face, span * f64::from(x) / cells, span * f64::from(y) / cells);
                assert!((ours - DVec3::from(corner)).length() < 1e-12, "face {face} level {level}");
            }
        }
    }

    #[test]
    fn the_tangents_are_the_slope_of_the_chart() {
        for place in samples().into_iter().filter(|place| place.u > 10 && place.u < CHART.face_span_mm() - 10) {
            let at = Fine::of(Spot { place, height_mm: 5_000 });
            let frame = CHART.tangents(at);
            let step = 1000.0;
            let numeric = |a: Fine, b: Fine| (CHART.world(b) - CHART.world(a)) / (2.0 * step);
            assert!((frame.along_u - numeric(at.moved(-step, 0.0), at.moved(step, 0.0))).length() < 1e-9);
            assert!((frame.along_v - numeric(at.moved(0.0, -step), at.moved(0.0, step))).length() < 1e-9);
        }
    }

    #[test]
    fn a_world_offset_survives_the_skewed_axes() {
        for place in samples() {
            let at = Fine::of(Spot { place, height_mm: 0 });
            let metres = DVec3::new(0.8, -1.3, 2.1);
            assert!((CHART.world_offset(at, CHART.chart_offset(at, metres)) - metres).length() < 1e-9);
        }
    }

    #[test]
    fn looking_along_a_heading_and_walking_along_it_agree() {
        let at = Fine { face: 1, u: 9_000_000.0, v: 80_000_000.0, height: 0.0 };
        for eighth in 0..8 {
            let yaw = f64::from(eighth) * FRAC_PI_4;
            let ahead = CHART.world(at.moved(libm::sin(yaw) * 2000.0, libm::cos(yaw) * 2000.0)) - CHART.world(at);
            assert!(ahead.normalize().dot(CHART.gaze(at, yaw, 0.0)) > 0.999_999);
        }
    }

    fn body(place: Place, yaw_q16: i32) -> Shape {
        Shape { material: 0, root: Spot { place, height_mm: 3_000 }, yaw_q16, triangles: Vec::new().into() }
    }

    #[test]
    fn u_up_v_is_left_handed_on_every_face_so_a_body_matrix_mirrors() {
        for place in samples() {
            let frame = CHART.tangents(Fine::of(Spot { place, height_mm: 0 }));
            assert!(frame.along_u.cross(frame.up).dot(frame.along_v) < 0.0, "{place:?}");
            for yaw_q16 in [0, 9_000, 16_384, 50_000] {
                assert!(CHART.left_handed_body_to_world(&body(place, yaw_q16)).matrix3.determinant() < 0.0, "{place:?}");
            }
        }
    }

    #[test]
    fn a_body_point_is_drawn_where_the_world_says_it_is_at_every_yaw_on_every_face() {
        let local = [700, 1_900, -400];
        for place in samples().into_iter().filter(|place| place.u > 10_000 && place.v > 10_000) {
            for yaw_q16 in [0, 9_000, 16_384, 50_000] {
                let shape = body(place, yaw_q16);
                let truth = CHART.world(Fine::of(jayzee_world::breakage::PieceQ::STILL.spot(&shape, local)));
                let exact = CHART.left_handed_body_point_to_world(&shape, local.map(f64::from));
                let linear = CHART.left_handed_body_to_world(&shape).transform_point3(DVec3::from_array(local.map(f64::from)));
                assert!((exact - truth).length() < 0.002 && (linear - truth).length() < 0.003, "{place:?} {yaw_q16}");
            }
        }
    }

    #[test]
    fn a_face_wound_outward_in_body_coordinates_is_outward_in_the_world_once_rewound() {
        let top = [[0, 1_000, 0], [0, 1_000, 500], [500, 1_000, 0]];
        let normal = |corners: [DVec3; 3]| (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize();
        assert!(normal(top.map(|corner| DVec3::from_array(corner.map(f64::from)))).y > 0.99);
        for place in samples() {
            let shape = body(place, 9_000);
            let drawn = winding_for_right_handed_drawing(top).map(|corner| CHART.left_handed_body_point_to_world(&shape, corner.map(f64::from)));
            assert!(normal(drawn).dot(CHART.tangents(Fine::of(shape.root)).up) > 0.99, "{place:?}");
        }
    }

    #[test]
    fn a_place_past_the_face_edge_is_outside() {
        let span = CHART.face_span_mm();
        assert!(CHART.contains(Place { face: 5, u: span, v: 0 }));
        assert!(!CHART.contains(Place { face: 5, u: span + 1, v: 0 }));
        assert!(!CHART.contains(Place { face: 6, u: 1, v: 1 }));
    }
}
