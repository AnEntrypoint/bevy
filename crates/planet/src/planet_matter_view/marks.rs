use super::pose::Posed;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_veg::gpu::buffers::Packer;
use bevy::math::{DAffine3, DVec3, Vec3};
use jayzee_world::breakage::{Piece, PieceQ};

pub const MARKS_MAX: usize = 24;
pub const MARK_SIDE: usize = 9;
const POSTS: usize = MARK_SIDE * MARK_SIDE;
pub const MARK_BYTES: usize = (5 + POSTS.div_ceil(4)) * 16;
pub const MARK_VERTICES: u32 = ((MARK_SIDE - 1) * (MARK_SIDE - 1) * 6) as u32;
pub const MARK_SEEN_M: f64 = 60.0;
pub const POSTS_PER_FRAME: usize = 27;
pub const SCORCH_LEAST: f32 = 0.05;
const SHADE_LEAST: f32 = 0.02;
const FOOT_HALF_M: f32 = 2.1;
const STEM_MARGIN_M: f32 = 0.9;
const STEM_SCORCH: f32 = 0.7;
const HIGH_M: f32 = 1.1;
const TURN_LEAST_Q16: i32 = 200;
const END_SHARE: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub ends: [DVec3; 2],
    pub radius: f64,
}

impl Stem {
    pub fn of(points: &[DVec3], grain: DVec3, radius_most: f64) -> Option<Stem> {
        let (low, high) = points.iter().map(|p| p.dot(grain)).fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), at| (low.min(at), high.max(at)));
        if low > high {
            return None;
        }
        let band = ((high - low) * END_SHARE).max(1.0);
        let middle = |within: &dyn Fn(f64) -> bool| {
            let (sum, count) = points.iter().filter(|p| within(p.dot(grain))).fold((DVec3::ZERO, 0.0f64), |(sum, count), p| (sum + *p, count + 1.0));
            sum / count.max(1.0)
        };
        let ends = [middle(&|at| at <= low + band), middle(&|at| at >= high - band)];
        let axis = (ends[1] - ends[0]).normalize_or(grain);
        let squares: f64 = points.iter().map(|p| (*p - ends[0]).reject_from_normalized(axis).length_squared()).sum();
        Some(Stem { ends, radius: ((squares / points.len() as f64).sqrt() * 1.15).min(radius_most) })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    piece: Option<usize>,
    at: DVec3,
    up: Vec3,
    along: Vec3,
    half: [f32; 2],
    radius: f32,
    reach: f32,
    ends: [DVec3; 2],
    shades: [f32; 2],
    seed: f32,
    posts: Vec<f32>,
}

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn landed(piece: &Piece, tick: u64) -> f32 {
    let (now, rest) = (piece.pose_at(tick), piece.pose_at(u64::MAX));
    if rest.angle_q16 == 0 && rest.shift == [0; 3] {
        return 0.0;
    }
    if !now.moving {
        return 1.0;
    }
    let length = |pose: &PieceQ| pose.shift.iter().map(|v| f64::from(*v) * f64::from(*v)).sum::<f64>().sqrt();
    let share = if rest.angle_q16.abs() > TURN_LEAST_Q16 { f64::from(now.angle_q16) / f64::from(rest.angle_q16) } else { length(&now) / length(&rest).max(1.0) };
    (share.clamp(0.0, 1.0) as f32).powi(4)
}

pub fn marks_of(body_to_world: &DAffine3, pieces: &[Piece], stems: &[(usize, Stem)], foot_radius_mm: f64) -> Vec<Mark> {
    let root = body_to_world.translation;
    let up = body_to_world.matrix3.y_axis.normalize_or(DVec3::Y);
    let seed = root.dot(DVec3::new(0.731, 0.317, 0.529)).rem_euclid(64.0).floor() as f32;
    let foot = Mark {
        piece: None,
        at: root,
        up: up.as_vec3(),
        along: up.any_orthonormal_vector().as_vec3(),
        half: [FOOT_HALF_M; 2],
        radius: (foot_radius_mm / 1000.0).clamp(0.05, 1.2) as f32,
        reach: 0.0,
        ends: [root; 2],
        shades: [1.0; 2],
        seed,
        posts: Vec::new(),
    };
    let fallen = stems.iter().filter_map(|(at, stem)| {
        let rest = pieces.get(*at)?.pose_at(u64::MAX);
        let posed = Posed::between(&rest, &rest, 0.0);
        if posed.is_still() {
            return None;
        }
        let ends = stem.ends.map(|end| body_to_world.transform_point3(posed.matrix().transform_point3(end)));
        let level = (ends[1] - ends[0]).reject_from_normalized(up);
        let radius = (stem.radius / 1000.0).clamp(0.03, 1.5) as f32;
        let reach = (level.length() * 0.5).max(0.01) as f32;
        Some(Mark {
            piece: Some(*at),
            at: (ends[0] + ends[1]) * 0.5,
            along: level.normalize_or(up.any_orthonormal_vector()).as_vec3(),
            half: [reach + radius * 1.4 + STEM_MARGIN_M, radius * 1.4 + STEM_MARGIN_M],
            radius,
            reach,
            ends,
            shades: [0.0; 2],
            seed: seed + *at as f32 * 7.0,
            ..foot.clone()
        })
    });
    let fallen: Vec<Mark> = fallen.collect();
    std::iter::once(foot).chain(fallen).collect()
}

impl Mark {
    pub fn away(&self, eye: DVec3) -> f64 {
        (self.at - eye).length() - f64::from(self.reach)
    }

    pub fn is_ready(&self) -> bool {
        self.posts.len() == POSTS
    }

    fn across(&self) -> Vec3 {
        self.along.cross(self.up)
    }

    pub fn survey(&mut self, ground_above: &dyn Fn(DVec3) -> Option<f32>, budget: &mut usize) {
        while *budget > 0 && !self.is_ready() {
            *budget -= 1;
            if self.posts.is_empty() && self.piece.is_some() {
                self.shades = self.ends.map(|end| ground_above(end).map_or(0.0, |rise| 1.0 - smooth((-rise - self.radius) / HIGH_M)));
            }
            let share = |n: usize| (n as f32 / (MARK_SIDE - 1) as f32 * 2.0 - 1.0) as f64;
            let (x, z) = (share(self.posts.len() % MARK_SIDE), share(self.posts.len() / MARK_SIDE));
            let post = self.at + self.along.as_dvec3() * (x * f64::from(self.half[0])) + self.across().as_dvec3() * (z * f64::from(self.half[1]));
            let held = self.posts.last().copied().unwrap_or(0.0);
            self.posts.push(ground_above(post).unwrap_or(held));
        }
    }

    pub fn pack(&self, origin: &FloatingOrigin, pieces: &[Piece], scorch: f32, tick: u64, out: &mut Vec<u8>) -> bool {
        let down = match self.piece {
            Some(at) => pieces.get(at).map_or(0.0, |piece| landed(piece, tick)),
            None => pieces.iter().map(|piece| landed(piece, tick)).fold(0.0, f32::max),
        };
        let shades = self.shades.map(|shade| shade * down);
        let scorch = if self.piece.is_some() { scorch * STEM_SCORCH * down } else { scorch };
        let scorch = if scorch < SCORCH_LEAST { 0.0 } else { scorch.min(1.0) };
        if !self.is_ready() || (scorch == 0.0 && shades.iter().all(|shade| *shade < SHADE_LEAST)) {
            return false;
        }
        let start = out.len();
        Packer(out)
            .f32s(&origin.to_local(self.at).to_array())
            .f32s(&[self.seed])
            .f32s(&self.along.to_array())
            .f32s(&[self.half[0]])
            .f32s(&self.across().to_array())
            .f32s(&[self.half[1]])
            .f32s(&self.up.to_array())
            .f32s(&[scorch, shades[0], shades[1], self.radius, self.reach])
            .f32s(&self.posts);
        out.resize(start + MARK_BYTES, 0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_world::breakage::Fall;

    fn to_world() -> DAffine3 {
        DAffine3::from_translation(DVec3::new(3.0, 100.0, -2.0)) * DAffine3::from_scale(DVec3::new(0.001, 0.001, -0.001))
    }

    fn felled() -> Vec<Piece> {
        let stump = Piece { clips: Vec::new(), anchored: true, fell_tick: None, towards: [0; 3], fall: None };
        let trunk = Piece { anchored: false, fell_tick: Some(100), fall: Some(Fall::hinge([0, 900, 0], [1024, 0], 150, 7000)), ..stump.clone() };
        vec![stump, trunk]
    }

    fn trunk() -> Vec<DVec3> {
        (0..=60).flat_map(|row| (0..12).map(move |step| {
            let (sin, cos) = (f64::from(step) / 12.0 * std::f64::consts::TAU).sin_cos();
            DVec3::new(cos * 150.0, 900.0 + f64::from(row) * 100.0, sin * 150.0)
        })).collect()
    }

    fn surveyed(mut marks: Vec<Mark>) -> Vec<Mark> {
        let ground = |at: DVec3| Some((100.0 - at.y) as f32);
        for mark in &mut marks {
            let mut frames = 0;
            while !mark.is_ready() {
                let mut budget = POSTS_PER_FRAME;
                mark.survey(&ground, &mut budget);
                frames += 1;
                assert!(frames <= POSTS.div_ceil(POSTS_PER_FRAME), "the survey takes too many frames");
            }
        }
        marks
    }

    #[test]
    fn a_stem_runs_along_the_wood_it_was_measured_from() {
        let stem = Stem::of(&trunk(), DVec3::Y, 400.0).unwrap();
        assert!((stem.ends[1].y - stem.ends[0].y) > 5000.0);
        assert!((140.0..190.0).contains(&stem.radius), "{}", stem.radius);
        assert_eq!(Stem::of(&[], DVec3::Y, 400.0), None);
    }

    #[test]
    fn a_felled_trunk_shades_the_ground_only_once_it_lies_there() {
        let pieces = felled();
        let stems = [(1, Stem::of(&trunk(), DVec3::Y, 400.0).unwrap())];
        let marks = surveyed(marks_of(&to_world(), &pieces, &stems, 150.0));
        assert_eq!(marks.len(), 2, "the stump and the trunk");
        assert!(marks[1].along.x > 0.95 && marks[1].shades.iter().all(|shade| *shade > 0.8), "{:?}", marks[1]);
        let origin = FloatingOrigin::default();
        let packed = |scorch: f32, tick: u64| {
            let mut bytes = Vec::new();
            let shown = marks.iter().filter(|mark| mark.pack(&origin, &pieces, scorch, tick, &mut bytes)).count();
            assert_eq!(bytes.len(), shown * MARK_BYTES);
            shown
        };
        assert_eq!([packed(0.0, 100), packed(0.0, 100 + 16 * 60)], [0, 2]);
        assert_eq!(packed(0.6, 100), 1, "scorched ground needs no fall");
        let shares: Vec<f32> = (100..100 + 16 * 60).map(|tick| landed(&pieces[1], tick)).collect();
        assert!(shares.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 0.5) && shares.last() == Some(&1.0));
    }

    #[test]
    fn an_unbroken_unburnt_body_marks_nothing() {
        let marks = surveyed(marks_of(&to_world(), &[], &[], 150.0));
        assert!(!marks[0].pack(&FloatingOrigin::default(), &[], 0.0, 7, &mut Vec::new()));
    }
}
