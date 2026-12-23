use super::figure::{ANKLE_M, Cloth, HIP_SIDE_M, Joint, NECK_M, PELVIS_RISE_M, SHIN_M, SHOULDER_M, THIGH_M, UPPER_ARM_M, side_of};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::skinning::SkinnedMeshInverseBindposes;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

type Station = [f32; 5];
type Hold = [(usize, f32); 2];

const TALL_M: f32 = 1.85;
const HOLD: f32 = 0.12;
const SHADOW_PX: f32 = 12.0;
const STRIPE_MEAN: f32 = 0.96;
const HIP_M: f32 = THIGH_M + SHIN_M + ANKLE_M;
const PELVIS_M: f32 = HIP_M + PELVIS_RISE_M;
const HEAD_M: f32 = PELVIS_M + NECK_M.y;
const KNEE_M: f32 = HIP_M - THIGH_M;
const SHOULDER_HEIGHT_M: f32 = PELVIS_M + SHOULDER_M.y;
const ELBOW_M: f32 = SHOULDER_HEIGHT_M - UPPER_ARM_M;
const STRIPES_PER_M: f32 = 95.0;

pub const BONES: [Joint; 12] = [
    Joint::Trunk,
    Joint::Head,
    Joint::Thigh(0),
    Joint::Thigh(1),
    Joint::Shin(0),
    Joint::Shin(1),
    Joint::Foot(0),
    Joint::Foot(1),
    Joint::UpperArm(0),
    Joint::UpperArm(1),
    Joint::Forearm(0),
    Joint::Forearm(1),
];
const TRUNK: usize = 0;
const HEAD_BONE: usize = 1;
const THIGH: usize = 2;
const SHIN: usize = 4;
const FOOT_BONE: usize = 6;
const UPPER_ARM: usize = 8;
const FOREARM: usize = 10;

#[derive(Clone, Copy)]
struct Detail {
    stretch: f32,
    round: f32,
    sides: (usize, usize),
    cap_rings: usize,
    striped: bool,
}

pub const LEVELS: usize = 3;
const DETAILS: [Detail; LEVELS] = [
    Detail { stretch: 1.0, round: 1.0, sides: (4, 64), cap_rings: 5, striped: true },
    Detail { stretch: 2.1, round: 0.5, sides: (6, 32), cap_rings: 3, striped: true },
    Detail { stretch: 99.0, round: 0.25, sides: (4, 8), cap_rings: 2, striped: false },
];
const COARSER_BELOW_PX: [f32; LEVELS - 1] = [180.0, 60.0];

pub const CLOTHS: [Cloth; 4] = [Cloth::Skin, Cloth::Shirt, Cloth::Shorts, Cloth::Hair];

const TORSO: [Station; 10] = [
    [0.0, -0.005, 0.0, 0.176, 0.124],
    [0.0, 0.03, 0.0, 0.174, 0.122],
    [0.0, 0.09, 0.0, 0.162, 0.112],
    [0.0, 0.18, 0.0, 0.146, 0.099],
    [0.0, 0.29, -0.002, 0.164, 0.108],
    [0.0, 0.37, -0.003, 0.181, 0.114],
    [0.0, 0.425, 0.0, 0.178, 0.104],
    [0.0, 0.465, 0.004, 0.145, 0.088],
    [0.0, 0.495, 0.006, 0.098, 0.07],
    [0.0, 0.515, 0.006, 0.07, 0.06],
];
const SLEEVE: [Station; 6] = [
    [0.07, 0.418, 0.0, 0.05, 0.076],
    [0.125, 0.418, 0.0, 0.053, 0.072],
    [0.172, 0.398, 0.0, 0.054, 0.067],
    [0.202, 0.352, 0.0, 0.055, 0.063],
    [0.212, 0.29, 0.0, 0.056, 0.06],
    [0.214, 0.235, 0.0, 0.058, 0.062],
];
const SEAT: [Station; 4] = [
    [0.0, -0.085, 0.0, 0.12, 0.088],
    [0.0, -0.04, 0.0, 0.158, 0.109],
    [0.0, 0.02, 0.0, 0.158, 0.106],
    [0.0, 0.06, 0.0, 0.146, 0.098],
];
const SHORT_LEG: [Station; 5] = [
    [0.068, 0.01, 0.0, 0.078, 0.092],
    [0.084, -0.07, 0.0, 0.091, 0.099],
    [0.092, -0.16, 0.0, 0.089, 0.096],
    [0.094, -0.25, 0.0, 0.086, 0.092],
    [0.095, -0.3, 0.0, 0.088, 0.094],
];
const LEG: [Station; 11] = [
    [0.092, -0.12, 0.0, 0.078, 0.084],
    [0.092, -0.2, 0.0, 0.077, 0.083],
    [0.092, -0.3, 0.0, 0.066, 0.071],
    [0.092, -0.385, -0.003, 0.054, 0.06],
    [0.092, -0.43, -0.005, 0.052, 0.059],
    [0.092, -0.49, 0.0, 0.049, 0.054],
    [0.092, -0.56, 0.009, 0.052, 0.058],
    [0.092, -0.64, 0.01, 0.046, 0.053],
    [0.092, -0.74, 0.004, 0.035, 0.041],
    [0.092, -0.81, 0.002, 0.031, 0.037],
    [0.092, -0.845, 0.0, 0.033, 0.039],
];
const FOOT: [Station; 5] = [
    [0.092, 0.034, 0.05, 0.029, 0.027],
    [0.092, 0.041, 0.018, 0.035, 0.037],
    [0.093, 0.038, -0.045, 0.039, 0.032],
    [0.095, 0.026, -0.105, 0.046, 0.022],
    [0.096, 0.018, -0.155, 0.041, 0.015],
];
const ARM: [Station; 11] = [
    [0.212, -0.13, 0.0, 0.043, 0.047],
    [0.21, -0.22, 0.0, 0.039, 0.042],
    [0.21, -0.285, 0.002, 0.0365, 0.039],
    [0.21, -0.335, 0.0, 0.038, 0.041],
    [0.21, -0.42, 0.0, 0.034, 0.036],
    [0.21, -0.5, -0.002, 0.025, 0.029],
    [0.21, -0.545, -0.003, 0.021, 0.027],
    [0.209, -0.585, -0.006, 0.021, 0.037],
    [0.207, -0.625, -0.01, 0.021, 0.04],
    [0.204, -0.665, -0.014, 0.018, 0.035],
    [0.2, -0.7, -0.017, 0.014, 0.026],
];
const THUMB: [Station; 3] = [
    [0.206, -0.565, -0.028, 0.012, 0.013],
    [0.203, -0.6, -0.046, 0.0115, 0.012],
    [0.2, -0.635, -0.054, 0.0095, 0.01],
];
const NECK: [Station; 4] = [
    [0.0, -0.05, 0.006, 0.064, 0.062],
    [0.0, 0.0, 0.004, 0.053, 0.053],
    [0.0, 0.05, -0.002, 0.049, 0.051],
    [0.0, 0.1, -0.008, 0.05, 0.056],
];
const HEAD: [Station; 6] = [
    [0.0, 0.075, -0.026, 0.044, 0.056],
    [0.0, 0.11, -0.018, 0.061, 0.08],
    [0.0, 0.16, -0.007, 0.074, 0.095],
    [0.0, 0.21, -0.001, 0.079, 0.098],
    [0.0, 0.255, 0.002, 0.074, 0.091],
    [0.0, 0.282, 0.004, 0.052, 0.066],
];
const HAIR: [Station; 8] = [
    [0.0, 0.13, 0.052, 0.06, 0.048],
    [0.0, 0.17, 0.036, 0.079, 0.071],
    [0.0, 0.215, 0.017, 0.087, 0.091],
    [0.0, 0.255, 0.005, 0.085, 0.1],
    [0.0, 0.29, 0.004, 0.075, 0.09],
    [0.0, 0.315, 0.004, 0.061, 0.073],
    [0.0, 0.332, 0.004, 0.043, 0.052],
    [0.0, 0.341, 0.004, 0.026, 0.031],
];
const EAR: [Station; 3] = [
    [0.078, 0.166, 0.008, 0.008, 0.009],
    [0.083, 0.19, 0.013, 0.009, 0.016],
    [0.083, 0.213, 0.015, 0.007, 0.012],
];
const EYE: [Station; 3] = [
    [0.022, 0.2, -0.0885, 0.004, 0.004],
    [0.031, 0.2, -0.088, 0.0065, 0.0062],
    [0.04, 0.2, -0.083, 0.004, 0.004],
];
const BROW: [Station; 3] = [
    [0.014, 0.2185, -0.095, 0.003, 0.004],
    [0.031, 0.2225, -0.092, 0.0036, 0.004],
    [0.047, 0.2185, -0.081, 0.0022, 0.003],
];

#[derive(Clone, Copy)]
enum Hang {
    Bone(usize),
    Neck,
    Arm(usize),
    Leg(usize),
}

#[derive(Clone, Copy)]
enum Paint {
    Even(f32),
    Stripes,
    Face,
    ShadedAbove(f32),
}

struct Tube {
    cloth: Cloth,
    stations: Vec<Station>,
    step_m: f32,
    sides: usize,
    cap: f32,
    cap_rings: usize,
    front: Vec3,
    hang: Hang,
    paint: Paint,
}

#[derive(Default)]
struct Sheet {
    points: Vec<Vec3>,
    normals: Vec<Vec3>,
    colours: Vec<[f32; 4]>,
    holds: Vec<Hold>,
    indices: Vec<u32>,
}

pub fn rest(joint: Joint) -> Vec3 {
    match joint {
        Joint::Head => Vec3::new(0.0, HEAD_M, 0.0),
        Joint::Thigh(k) => Vec3::new(HIP_SIDE_M * side_of(k), HIP_M, 0.0),
        Joint::Shin(k) => Vec3::new(HIP_SIDE_M * side_of(k), KNEE_M, 0.0),
        Joint::Foot(k) => Vec3::new(HIP_SIDE_M * side_of(k), ANKLE_M, 0.0),
        Joint::UpperArm(k) => Vec3::new(SHOULDER_M.x * side_of(k), SHOULDER_HEIGHT_M, 0.0),
        Joint::Forearm(k) => Vec3::new(SHOULDER_M.x * side_of(k), ELBOW_M, 0.0),
        Joint::Trunk | Joint::Held(_) => Vec3::new(0.0, PELVIS_M, 0.0),
    }
}

pub fn bind() -> SkinnedMeshInverseBindposes {
    BONES.iter().map(|joint| Mat4::from_translation(-rest(*joint))).collect::<Vec<_>>().into()
}

fn ease(from: f32, to: f32, x: f32) -> f32 {
    let share = ((x - from) / (to - from)).clamp(0.0, 1.0);
    share * share * (3.0 - 2.0 * share)
}

fn between(first: usize, second: usize, share: f32) -> Hold {
    [(first, 1.0 - share), (second, share)]
}

impl Hang {
    fn at(self, p: Vec3) -> Hold {
        match self {
            Hang::Bone(bone) => [(bone, 1.0), (bone, 0.0)],
            Hang::Neck => between(TRUNK, HEAD_BONE, ease(HEAD_M - 0.03, HEAD_M + 0.06, p.y)),
            Hang::Arm(k) if p.y < ELBOW_M + 0.06 => between(UPPER_ARM + k, FOREARM + k, ease(ELBOW_M + 0.05, ELBOW_M - 0.05, p.y)),
            Hang::Arm(k) => {
                let (out, rise) = (p.x * side_of(k) - SHOULDER_M.x, p.y - SHOULDER_HEIGHT_M);
                between(TRUNK, UPPER_ARM + k, ease(-0.07, 0.07, out * 0.6 - rise * 0.8))
            }
            Hang::Leg(k) if p.y > HIP_M - 0.2 => between(TRUNK, THIGH + k, ease(HIP_M + 0.03, HIP_M - 0.1, p.y)),
            Hang::Leg(k) if p.y > KNEE_M - 0.2 => between(THIGH + k, SHIN + k, ease(KNEE_M + 0.06, KNEE_M - 0.06, p.y)),
            Hang::Leg(k) => between(SHIN + k, FOOT_BONE + k, ease(0.075, 0.03, p.y)),
        }
    }
}

fn bump(p: Vec3, x: f32, y: f32, wide: f32, high: f32) -> f32 {
    let (across, up) = ((p.x - x) / wide, (p.y - HEAD_M - y) / high);
    (-across * across - up * up).exp()
}

fn face_relief(p: Vec3) -> Vec3 {
    if p.z > -0.03 {
        return p;
    }
    let nose = 0.019 * bump(p, 0.0, 0.172, 0.011, 0.017) + 0.009 * bump(p, 0.0, 0.195, 0.009, 0.02);
    let mouth = 0.005 * bump(p, 0.0, 0.139, 0.024, 0.009);
    let brow = 0.004 * bump(p, 0.0, 0.222, 0.045, 0.009);
    let chin = 0.006 * bump(p, 0.0, 0.105, 0.022, 0.014);
    let sockets = 0.007 * (bump(p, 0.031, 0.2, 0.014, 0.011) + bump(p, -0.031, 0.2, 0.014, 0.011));
    p - Vec3::Z * (nose + mouth + brow + chin - sockets)
}

impl Paint {
    fn at(self, p: Vec3) -> [f32; 4] {
        let grey = |shade: f32| [shade, shade, shade, 1.0];
        match self {
            Paint::Even(shade) => grey(shade),
            Paint::Stripes => grey(0.92 + 0.08 * ease(-0.2, 0.2, (p.y * STRIPES_PER_M).sin())),
            Paint::Face => {
                let lips = if p.z < -0.06 { bump(p, 0.0, 0.139, 0.024, 0.0075) } else { 0.0 };
                [1.0 - 0.12 * lips, 1.0 - 0.42 * lips, 1.0 - 0.4 * lips, 1.0]
            }
            Paint::ShadedAbove(hem) => grey(0.66 + 0.34 * ease(0.0, 0.09, hem - p.y)),
        }
    }
}

fn smoothed(stations: &[Station], step_m: f32) -> Vec<Station> {
    let place = |station: &Station| Vec3::new(station[0], station[1], station[2]);
    let mut along = vec![0.0f32];
    for pair in stations.windows(2) {
        along.push(along[along.len() - 1] + place(&pair[0]).distance(place(&pair[1])));
    }
    let last = stations.len() - 1;
    let slope = |index: usize, part: usize| {
        let (before, after) = (index.saturating_sub(1), (index + 1).min(last));
        (stations[after][part] - stations[before][part]) / (along[after] - along[before])
    };
    let mut out = vec![stations[0]];
    for index in 0..last {
        let long = along[index + 1] - along[index];
        let steps = (long / step_m).ceil().max(1.0) as usize;
        for step in 1..=steps {
            let t = step as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(std::array::from_fn(|part| {
                (2.0 * t3 - 3.0 * t2 + 1.0) * stations[index][part]
                    + (t3 - 2.0 * t2 + t) * long * slope(index, part)
                    + (3.0 * t2 - 2.0 * t3) * stations[index + 1][part]
                    + (t3 - t2) * long * slope(index + 1, part)
            }));
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Hoop {
    centre: Vec3,
    axis: Vec3,
    wide: f32,
    deep: f32,
}

impl Tube {
    fn hoops(&self) -> Vec<Hoop> {
        let stations = smoothed(&self.stations, self.step_m);
        let centre = |index: usize| Vec3::new(stations[index][0], stations[index][1], stations[index][2]);
        let last = stations.len() - 1;
        let middle: Vec<Hoop> = (0..=last)
            .map(|index| Hoop { centre: centre(index), axis: (centre((index + 1).min(last)) - centre(index.saturating_sub(1))).normalize(), wide: stations[index][3], deep: stations[index][4] })
            .collect();
        let rings = self.cap_rings;
        let end = |edge: Hoop, side: f32| {
            let bulge = edge.wide.min(edge.deep) * self.cap;
            (1..=rings).map(move |step| {
                let turn = FRAC_PI_2 * step as f32 / rings as f32;
                let share = turn.cos().max(0.0);
                Hoop { centre: edge.centre + edge.axis * (side * bulge * turn.sin()), wide: edge.wide * share, deep: edge.deep * share, ..edge }
            })
        };
        let mut hoops: Vec<Hoop> = end(middle[0], -1.0).collect();
        hoops.reverse();
        hoops.extend_from_slice(&middle);
        hoops.extend(end(middle[last], 1.0));
        hoops
    }

    fn sew(&self, sheet: &mut Sheet) {
        let hoops = self.hoops();
        let (sides, last) = (self.sides, hoops.len() - 1);
        let corner = PI / sides as f32;
        let as_wide_as_round = corner / corner.sin();
        let rows: Vec<Vec<Vec3>> = hoops
            .iter()
            .map(|hoop| {
                let right = hoop.axis.cross(self.front).normalize();
                let front = right.cross(hoop.axis);
                (0..sides)
                    .map(|side| {
                        let turn = TAU * side as f32 / sides as f32;
                        let point = hoop.centre + (right * (hoop.wide * turn.cos()) + front * (hoop.deep * turn.sin())) * as_wide_as_round;
                        if matches!(self.paint, Paint::Face) { face_relief(point) } else { point }
                    })
                    .collect()
            })
            .collect();
        let first = sheet.points.len();
        for (row, points) in rows.iter().enumerate() {
            let pole = if row == 0 { -hoops[row].axis } else { hoops[row].axis };
            let round = &rows[row.clamp(1, last - 1)];
            for (side, point) in points.iter().enumerate() {
                let rise = rows[(row + 1).min(last)][side] - rows[row.saturating_sub(1)][side];
                let across = round[(side + 1) % sides] - round[(side + sides - 1) % sides];
                let normal = if row == 0 || row == last { pole } else { rise.cross(across).normalize_or(pole) };
                sheet.points.push(*point);
                sheet.normals.push(normal);
                sheet.colours.push(self.paint.at(*point));
                sheet.holds.push(self.hang.at(*point));
            }
        }
        for row in 0..last {
            for side in 0..sides {
                let next = (side + 1) % sides;
                let [a, b, c, d] = [(row, side), (row + 1, side), (row, next), (row + 1, next)].map(|(row, side)| (first + row * sides + side) as u32);
                sheet.indices.extend([a, b, c, b, d, c]);
            }
        }
    }
}

fn placed(stations: &[Station], side: f32, rise: f32) -> Vec<Station> {
    stations.iter().map(|[x, y, z, wide, deep]| [x * side, y + rise, *z, *wide, *deep]).collect()
}

impl Detail {
    fn sides(&self, finest: usize) -> usize {
        if self.round == 1.0 {
            return finest;
        }
        let pairs = (finest as f32 * self.round * 0.5).ceil() as usize;
        (pairs * 2).clamp(self.sides.0, self.sides.1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub level: usize,
    pub casts_shadow: bool,
}

impl Default for Look {
    fn default() -> Look {
        Look { level: 0, casts_shadow: true }
    }
}

pub fn tall_px(metres: f32, px_per_radian: f32) -> f32 {
    TALL_M * px_per_radian / metres.max(0.1)
}

impl Look {
    pub fn seen_at(self, tall_px: f32) -> Look {
        let edge = |px: f32, is_past: bool| if is_past { px * (1.0 + HOLD) } else { px * (1.0 - HOLD) };
        let level = COARSER_BELOW_PX.iter().enumerate().filter(|(finer, px)| tall_px < edge(**px, self.level > *finer)).count();
        Look { level, casts_shadow: tall_px >= edge(SHADOW_PX, !self.casts_shadow) }
    }
}

fn tubes(detail: Detail) -> Vec<Tube> {
    let tube = |cloth, stations, step_m: f32, sides, hang, paint| Tube {
        cloth,
        stations,
        step_m: step_m * detail.stretch,
        sides: detail.sides(sides),
        cap: 0.8,
        cap_rings: detail.cap_rings,
        front: Vec3::Z,
        hang,
        paint,
    };
    let plain = Paint::Even(1.0);
    let striped = if detail.striped { Paint::Stripes } else { Paint::Even(STRIPE_MEAN) };
    let mut tubes = vec![
        tube(Cloth::Shirt, placed(&TORSO, 1.0, PELVIS_M), 0.008, 36, Hang::Bone(TRUNK), striped),
        tube(Cloth::Shorts, placed(&SEAT, 1.0, PELVIS_M), 0.02, 28, Hang::Bone(TRUNK), plain),
        tube(Cloth::Skin, placed(&NECK, 1.0, HEAD_M), 0.014, 28, Hang::Neck, plain),
        tube(Cloth::Skin, placed(&HEAD, 1.0, HEAD_M), 0.005, 56, Hang::Bone(HEAD_BONE), Paint::Face),
        Tube { cap: 0.2, ..tube(Cloth::Hair, placed(&HAIR, 1.0, HEAD_M), 0.012, 32, Hang::Bone(HEAD_BONE), plain) },
    ];
    for k in 0..2 {
        let side = side_of(k);
        tubes.extend([
            tube(Cloth::Shirt, placed(&SLEEVE, side, PELVIS_M), 0.009, 24, Hang::Arm(k), striped),
            tube(Cloth::Shorts, placed(&SHORT_LEG, side, HIP_M), 0.018, 28, Hang::Leg(k), plain),
            tube(Cloth::Skin, placed(&LEG, side, HIP_M), 0.016, 24, Hang::Leg(k), Paint::ShadedAbove(HIP_M - 0.3)),
            Tube { front: Vec3::Y, ..tube(Cloth::Skin, placed(&FOOT, side, 0.0), 0.012, 22, Hang::Bone(FOOT_BONE + k), plain) },
            tube(Cloth::Skin, placed(&ARM, side, SHOULDER_HEIGHT_M), 0.012, 20, Hang::Arm(k), Paint::ShadedAbove(PELVIS_M + 0.235)),
            tube(Cloth::Skin, placed(&THUMB, side, SHOULDER_HEIGHT_M), 0.009, 12, Hang::Bone(FOREARM + k), plain),
            tube(Cloth::Skin, placed(&EAR, side, HEAD_M), 0.008, 12, Hang::Bone(HEAD_BONE), plain),
            tube(Cloth::Hair, placed(&EYE, side, HEAD_M), 0.004, 12, Hang::Bone(HEAD_BONE), plain),
            tube(Cloth::Hair, placed(&BROW, side, HEAD_M), 0.006, 8, Hang::Bone(HEAD_BONE), plain),
        ]);
    }
    tubes
}

fn sheet(cloth: Cloth, level: usize) -> Sheet {
    let mut sheet = Sheet::default();
    tubes(DETAILS[level]).iter().filter(|tube| tube.cloth == cloth).for_each(|tube| tube.sew(&mut sheet));
    sheet
}

pub fn mesh(cloth: Cloth, level: usize) -> Mesh {
    let sheet = sheet(cloth, level);
    let joints: Vec<[u16; 4]> = sheet.holds.iter().map(|[a, b]| [a.0 as u16, b.0 as u16, 0, 0]).collect();
    let weights: Vec<[f32; 4]> = sheet.holds.iter().map(|[a, b]| [a.1, b.1, 0.0, 0.0]).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, sheet.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, sheet.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, sheet.colours)
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_INDEX, VertexAttributeValues::Uint16x4(joints))
        .with_inserted_attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT, weights)
        .with_inserted_indices(Indices::U32(sheet.indices))
}

#[cfg(test)]
mod tests {
    use super::super::figure::{Gait, pose};
    use super::super::tools::Tool;
    use super::*;

    fn worn(sheet: &Sheet, gait: &Gait) -> Vec<Vec3> {
        let bones = BONES.map(|joint| pose(joint, gait, Tool::Dig).unwrap().to_matrix() * Mat4::from_translation(-rest(joint)));
        sheet.points.iter().zip(&sheet.holds).map(|(point, hold)| hold.iter().map(|(bone, share)| bones[*bone].transform_point3(*point) * *share).sum()).collect()
    }

    fn walks() -> impl Iterator<Item = Gait> {
        [0.0, 0.15, 0.6, 1.0].into_iter().flat_map(|stride| (0..24).map(move |step| Gait { phase: TAU * step as f32 / 24.0, stride, ..Gait::default() }))
    }

    #[test]
    fn every_part_faces_outward_and_its_normals_agree_with_its_triangles() {
        for (index, tube) in DETAILS.into_iter().flat_map(tubes).enumerate() {
            let mut sheet = Sheet::default();
            tube.sew(&mut sheet);
            let mut volume = 0.0;
            for corners in sheet.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| sheet.points[corners[k] as usize]);
                volume += a.dot(b.cross(c)) / 6.0;
                let face = (b - a).cross(c - a);
                let shade: Vec3 = corners.iter().map(|corner| sheet.normals[*corner as usize]).sum();
                assert!(face.length() < 1e-6 || face.dot(shade) > 0.0, "part {index} folds at {a}");
            }
            assert!(volume > 0.0, "part {index} is inside out");
            assert!(sheet.normals.iter().all(|normal| (normal.length() - 1.0).abs() < 1e-3));
        }
    }

    #[test]
    fn every_point_is_held_by_its_bones_in_full() {
        for (cloth, level) in CLOTHS.into_iter().flat_map(|cloth| (0..LEVELS).map(move |level| (cloth, level))) {
            let sheet = sheet(cloth, level);
            assert!(!sheet.points.is_empty());
            for hold in &sheet.holds {
                assert!(hold.iter().all(|(bone, share)| *bone < BONES.len() && (0.0..=1.0).contains(share)));
                assert!((hold[0].1 + hold[1].1 - 1.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn at_rest_every_bone_leaves_the_body_as_it_was_sewn() {
        for (joint, back) in BONES.iter().zip(bind().iter()) {
            assert!(back.transform_point3(rest(*joint)).length() < 1e-6, "{joint:?}");
        }
    }

    #[test]
    fn a_walkers_soles_meet_the_ground_at_every_step() {
        let skins: Vec<Sheet> = (0..LEVELS).map(|level| sheet(Cloth::Skin, level)).collect();
        for (gait, skin) in walks().flat_map(|gait| skins.iter().map(move |skin| (gait, skin))) {
            let points = worn(skin, &gait);
            let sole = |bone: usize| points.iter().zip(&skin.holds).filter(|(_, hold)| hold.iter().any(|(held, share)| *held == bone && *share > 0.5)).map(|(point, _)| point.y).fold(f32::MAX, f32::min);
            let (left, right) = (sole(FOOT_BONE), sole(FOOT_BONE + 1));
            assert!((-0.005..0.02).contains(&left.min(right)) && left.max(right) < 0.45, "{left} {right} at {gait:?}");
        }
    }

    #[test]
    fn no_seam_opens_or_tears_at_a_bent_joint() {
        for (cloth, level) in CLOTHS.into_iter().flat_map(|cloth| (0..LEVELS).map(move |level| (cloth, level))) {
            let sheet = sheet(cloth, level);
            for gait in walks() {
                let points = worn(&sheet, &gait);
                for corners in sheet.indices.chunks_exact(3) {
                    let [a, b] = [corners[0] as usize, corners[1] as usize];
                    let grown = points[a].distance(points[b]) - sheet.points[a].distance(sheet.points[b]);
                    assert!(grown < [0.035, 0.035, 0.06][level], "{cloth:?} at level {level} stretches by {grown} m at {}", sheet.points[a]);
                }
            }
        }
    }

    fn picture(level: usize, yaw: f32, samples_per_m: f32) -> (usize, Vec<u8>) {
        let (wide, tall) = ((2.4 * samples_per_m) as usize, (2.1 * samples_per_m) as usize);
        let (mut near, mut seen) = (vec![f32::MIN; wide * tall], vec![0; wide * tall]);
        for (index, cloth) in CLOTHS.into_iter().enumerate() {
            let sheet = sheet(cloth, level);
            let turned: Vec<Vec3> = sheet.points.iter().map(|point| (Quat::from_rotation_y(yaw) * *point + Vec3::new(1.2, 0.1, 0.0)) * samples_per_m).collect();
            for corners in sheet.indices.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|k| turned[corners[k] as usize]);
                let whole = (b - a).truncate().perp_dot((c - a).truncate());
                if whole <= 0.0 {
                    continue;
                }
                let (low, high) = (a.min(b).min(c).max(Vec3::ZERO), a.max(b).max(c));
                for row in low.y as usize..=(high.y as usize).min(tall - 1) {
                    for column in low.x as usize..=(high.x as usize).min(wide - 1) {
                        let at = Vec2::new(column as f32 + 0.5, row as f32 + 0.5);
                        let share = |from: Vec3, to: Vec3| (to - from).truncate().perp_dot(at - from.truncate()) / whole;
                        let (of_a, of_b, of_c) = (share(b, c), share(c, a), share(a, b));
                        let depth = a.z * of_a + b.z * of_b + c.z * of_c;
                        let cell = row * wide + column;
                        if of_a >= 0.0 && of_b >= 0.0 && of_c >= 0.0 && depth > near[cell] {
                            (near[cell], seen[cell]) = (depth, index as u8 + 1);
                        }
                    }
                }
            }
        }
        (wide, seen)
    }

    #[test]
    fn a_switch_of_level_changes_less_than_a_quarter_pixel_of_movement() {
        for (level, edge) in COARSER_BELOW_PX.into_iter().enumerate() {
            let samples_per_m = 4.0 * edge * (1.0 + HOLD) / TALL_M;
            for yaw in [0.0, 0.8, 1.6, 3.1] {
                let (wide, fine) = picture(level, yaw, samples_per_m);
                let (_, coarse) = picture(level + 1, yaw, samples_per_m);
                let switched = fine.iter().zip(&coarse).filter(|(a, b)| a != b).count();
                let moved = fine.chunks_exact(wide).flat_map(|row| row.windows(2)).filter(|pair| pair[0] != pair[1]).count();
                assert!(moved > 500 && switched < moved, "level {level} at {yaw}: {switched} against {moved}");
            }
        }
    }

    #[test]
    fn coarser_levels_cost_far_fewer_points() {
        let counts: Vec<usize> = (0..LEVELS).map(|level| CLOTHS.into_iter().map(|cloth| sheet(cloth, level).points.len()).sum()).collect();
        assert!((19_000..22_000).contains(&counts[0]) && (4_500..6_500).contains(&counts[1]) && counts[2] <= 1_500, "{counts:?}");
    }

    #[test]
    fn a_figure_at_an_edge_of_two_levels_keeps_the_one_it_has() {
        let near = Look::default().seen_at(400.0);
        assert_eq!(near, Look::default());
        assert_eq!(near.seen_at(170.0), near);
        let middle = near.seen_at(150.0);
        assert_eq!((middle.level, middle.seen_at(190.0).level, middle.seen_at(210.0).level), (1, 1, 0));
        let far = middle.seen_at(30.0);
        assert_eq!((far.level, far.casts_shadow), (2, true));
        let speck = far.seen_at(9.0);
        assert!(!speck.casts_shadow && !speck.seen_at(12.5).casts_shadow && speck.seen_at(14.0).casts_shadow);
        assert_eq!(tall_px(10.0, 1_000.0), 185.0);
    }
}
