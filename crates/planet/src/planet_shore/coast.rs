use super::bed::{FaceSpot, face_axes};
use super::chart::Anchor;
use bevy::math::{DVec2, DVec3, IVec2, Vec2, Vec4};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

pub const COAST_SIDE: usize = 10;
pub const COAST_STEP_M: f64 = 18.0;
const FINE_PER_STEP: usize = 2;
const MARGIN: usize = 6;
const FINE_SIDE: usize = (COAST_SIDE - 1) * FINE_PER_STEP + 1 + 2 * MARGIN;
const LAND_CLIP_M: f64 = 12.0;
const LAND_BLUR: [f64; 5] = [1.0 / 16.0, 4.0 / 16.0, 6.0 / 16.0, 4.0 / 16.0, 1.0 / 16.0];
const SLOPE_BLUR: [f64; 3] = [0.25, 0.5, 0.25];

pub type CoastNodes = [[Vec2; COAST_SIDE]; COAST_SIDE];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Coast {
    pub face: u8,
    pub low: IVec2,
    pub nodes: CoastNodes,
}

fn chart_m(face: u8, dir: DVec3, radius: f64) -> DVec2 {
    let [centre, along_u, along_v] = face_axes(face);
    let depth = dir.dot(centre);
    DVec2::new(((dir.dot(along_u) / depth).atan() + FRAC_PI_4) * radius, ((dir.dot(along_v) / depth).atan() + FRAC_PI_4) * radius)
}

fn dir_at(face: u8, at_m: DVec2, radius: f64) -> DVec3 {
    let span = FRAC_PI_2 * radius;
    FaceSpot { face, share: [at_m.x / span, at_m.y / span] }.dir()
}

fn fine_m(low: IVec2, x: f64, y: f64) -> DVec2 {
    (low.as_dvec2() + (DVec2::new(x, y) - MARGIN as f64) / FINE_PER_STEP as f64) * COAST_STEP_M
}

impl Coast {
    pub fn seat(centre: DVec3, radius: f64) -> (u8, IVec2) {
        let face = FaceSpot::of(centre).face;
        let low = (chart_m(face, centre, radius) / COAST_STEP_M).floor().as_ivec2() - IVec2::splat(COAST_SIDE as i32 / 2 - 1);
        (face, low)
    }

    pub fn spots(face: u8, low: IVec2, radius: f64) -> Vec<FaceSpot> {
        (0..FINE_SIDE * FINE_SIDE).map(|n| FaceSpot::of(dir_at(face, fine_m(low, (n % FINE_SIDE) as f64, (n / FINE_SIDE) as f64), radius))).collect()
    }

    pub fn laid(face: u8, low: IVec2, radius: f64, land: &[f64]) -> Coast {
        let raw = |x: usize, y: usize| land[y * FINE_SIDE + x].clamp(-LAND_CLIP_M, LAND_CLIP_M);
        let level = |x: usize, y: usize| -> f64 { LAND_BLUR.iter().enumerate().flat_map(|(j, b)| LAND_BLUR.iter().enumerate().map(move |(i, a)| a * b * raw(x + i - 2, y + j - 2))).sum() };
        let steepness = |x: usize, y: usize| {
            let place = |dx: f64, dy: f64| dir_at(face, fine_m(low, x as f64 + dx, y as f64 + dy), radius) * radius;
            let (along_u, along_v) = (place(1.0, 0.0) - place(-1.0, 0.0), place(0.0, 1.0) - place(0.0, -1.0));
            let (rise_u, rise_v) = (0.5 * (level(x + 2, y) - level(x - 2, y)), 0.5 * (level(x, y + 2) - level(x, y - 2)));
            let (uu, uv, vv) = (along_u.length_squared(), along_u.dot(along_v), along_v.length_squared());
            ((rise_u * rise_u * vv - 2.0 * rise_u * rise_v * uv + rise_v * rise_v * uu) / (uu * vv - uv * uv)).max(0.0).sqrt()
        };
        let nodes = std::array::from_fn(|row| {
            std::array::from_fn(|column| {
                let (x, y) = (column * FINE_PER_STEP + MARGIN, row * FINE_PER_STEP + MARGIN);
                let slope: f64 = SLOPE_BLUR.iter().enumerate().flat_map(|(j, b)| SLOPE_BLUR.iter().enumerate().map(move |(i, a)| a * b * steepness(x + 2 * i - 2, y + 2 * j - 2))).sum();
                Vec2::new(level(x, y) as f32, slope as f32)
            })
        });
        Coast { face, low, nodes }
    }

    pub fn slope_at_the_middle(&self) -> f64 {
        let middle = COAST_SIDE / 2;
        let around = [(middle - 1, middle - 1), (middle - 1, middle), (middle, middle - 1), (middle, middle)];
        around.iter().map(|(row, column)| f64::from(self.nodes[*row][*column].y)).sum::<f64>() / around.len() as f64
    }

    pub fn placed(&self, frame: &Anchor, radius: f64) -> (Vec2, Vec4) {
        let at = |across: DVec2| chart_m(self.face, frame.dir(across, radius), radius) / COAST_STEP_M;
        let (centre, along_east, along_north) = (at(DVec2::ZERO), at(DVec2::X) - at(DVec2::NEG_X), at(DVec2::Y) - at(DVec2::NEG_Y));
        let turn = DVec2::new(along_east.x, along_north.x).extend(along_east.y).extend(along_north.y) * 0.5;
        ((centre - self.low.as_dvec2()).as_vec2(), turn.as_vec4())
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use jayzee_world::surf;

    pub const RADIUS: f64 = 63_600.0;

    #[derive(Clone, Copy, Debug)]
    pub struct Spot {
        pub depth: f64,
        pub slope: f64,
        pub arrival: f64,
        pub toward: DVec2,
        pub pace: f64,
    }

    pub fn read(nodes: &CoastNodes, at: Vec2, turn: Vec4, tide: f64, across: DVec2) -> Spot {
        let (at, turn) = (at.as_dvec2(), turn.as_dvec4());
        let node = (at + DVec2::new(turn.x * across.x + turn.y * across.y, turn.z * across.x + turn.w * across.y)).clamp(DVec2::ONE, DVec2::splat(COAST_SIDE as f64 - 2.001));
        let low = node.floor();
        let part = node - low;
        let weights = |t: f64| {
            let s = 1.0 - t;
            ([s * s * s / 6.0, (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0, (3.0 * s * s * s - 6.0 * s * s + 4.0) / 6.0, t * t * t / 6.0], [-0.5 * s * s, 1.5 * t * t - 2.0 * t, 2.0 * s - 1.5 * s * s, 0.5 * t * t])
        };
        let ((wx, dx), (wy, dy)) = (weights(part.x), weights(part.y));
        let (mut value, mut along_u, mut along_v) = (DVec2::ZERO, DVec2::ZERO, DVec2::ZERO);
        for j in 0..4 {
            for i in 0..4 {
                let node = nodes[low.y as usize + j - 1][low.x as usize + i - 1].as_dvec2();
                value += node * wx[i] * wy[j];
                along_u += node * dx[i] * wy[j];
                along_v += node * wx[i] * dy[j];
            }
        }
        let gradient = |u: f64, v: f64| DVec2::new(turn.x * u + turn.z * v, turn.y * u + turn.w * v);
        let slope = value.y.clamp(surf::LEAST_SLOPE, surf::MOST_SLOPE);
        let depth = tide - value.x;
        let deep = (depth + surf::SWASH_M).max(0.02);
        let arrival = surf::arrival(depth, slope);
        let bending = if slope == value.y { gradient(along_u.y, along_v.y) / slope } else { DVec2::ZERO };
        let climb = (gradient(along_u.x, along_v.x) * (-0.5 / deep) - bending) * arrival;
        let plain = 1.0 / surf::pace(depth);
        let length = climb.length();
        Spot { depth, slope, arrival, toward: -climb / length.max(1e-6), pace: length.clamp(0.5 * plain, 2.0 * plain) }
    }

    pub fn beach(centre: DVec3, slope: f64, heading: DVec2, bumps_m: f64) -> (Coast, Anchor) {
        let frame = Anchor::at(centre);
        let (face, low) = Coast::seat(centre, RADIUS);
        let land: Vec<f64> = Coast::spots(face, low, RADIUS)
            .iter()
            .map(|spot| {
                let at = frame.metres(spot.dir(), RADIUS).unwrap();
                slope * (at.dot(heading) - 8.0) + bumps_m * (at.x * 0.9).sin() * (at.y * 0.7).cos()
            })
            .collect();
        (Coast::laid(face, low, RADIUS, &land), frame)
    }

    #[test]
    fn a_plain_beach_is_read_back_with_its_own_slope_and_heading() {
        for (centre, heading) in [(DVec3::new(0.2, 0.9, 0.3), DVec2::new(0.8, 0.6)), (DVec3::new(-0.7, 0.2, 0.55), DVec2::new(-0.28, 0.96)), (DVec3::new(0.1, -0.3, 0.9), DVec2::NEG_X)] {
            for slope in [0.06, 0.12] {
                let (coast, frame) = beach(centre, slope, heading, 0.0);
                let (at, turn) = coast.placed(&frame, RADIUS);
                for across in [DVec2::ZERO, DVec2::new(20.0, -14.0), DVec2::new(-25.0, 9.0)] {
                    let spot = read(&coast.nodes, at, turn, 0.0, across);
                    assert!((spot.slope - slope).abs() < 0.006, "slope {} for {slope}", spot.slope);
                    assert!((spot.depth + slope * (across.dot(heading) - 8.0)).abs() < 0.05, "depth {} at {across}", spot.depth);
                    assert!(spot.toward.dot(heading) > 0.995, "{} for {heading}", spot.toward);
                }
            }
        }
    }

    #[test]
    fn the_coast_of_one_place_is_the_same_from_wherever_a_peer_looks_at_it() {
        let centre = DVec3::new(0.2, 0.9, 0.3).normalize();
        let world = |dir: DVec3| 40.0 * (dir.dot(DVec3::new(300.0, 90.0, -410.0))).sin() * 0.2;
        let seen = |from: DVec3, place: DVec3| {
            let frame = Anchor::at(from);
            let (face, low) = Coast::seat(from, RADIUS);
            let land: Vec<f64> = Coast::spots(face, low, RADIUS).iter().map(|spot| world(spot.dir())).collect();
            let coast = Coast::laid(face, low, RADIUS, &land);
            let (at, turn) = coast.placed(&frame, RADIUS);
            let spot = read(&coast.nodes, at, turn, 0.1, frame.metres(place, RADIUS).unwrap());
            (spot, frame.east * spot.toward.x + frame.north * spot.toward.y)
        };
        let here = Anchor::at(centre);
        for (x, y) in [(23.0, 4.0), (-17.0, 21.0), (3.0, -29.0)] {
            for place in [DVec2::new(4.0, 6.0), DVec2::new(-9.0, 2.0)] {
                let place = here.dir(place, RADIUS);
                let ((mine, mine_way), (theirs, their_way)) = (seen(centre, place), seen(here.dir(DVec2::new(x, y), RADIUS), place));
                assert!((mine.arrival - theirs.arrival).abs() < 0.003, "{} s against {} s", mine.arrival, theirs.arrival);
                assert!((mine.depth - theirs.depth).abs() < 1e-3 && (mine_way - their_way).length() < 2e-3);
            }
        }
    }
}
