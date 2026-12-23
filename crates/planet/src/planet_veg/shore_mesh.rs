use super::rock_render::{bounding_sphere, smooth_normals};
use bevy::math::Vec3;
use libm::{asin, atan2, cos, hypot, pow, sin, sqrt};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

pub const BARK: u32 = 0;
pub const FROND: u32 = 1;
pub const LEAF: u32 = 2;
pub const SCRUB: u32 = 3;
pub const BLADE: u32 = 4;
pub const BLOOM: u32 = 5;
pub const NUT: u32 = 6;
pub const DRY: u32 = 7;
pub const FIBRE: u32 = 8;
pub const MAT: u32 = 9;
pub const WEED: u32 = 10;
pub const SHELL: u32 = 11;
pub const DRIFT: u32 = 12;
pub const SPLIT: u32 = 13;
pub const CONTACT: u32 = 14;

const ROUND_KINDS: [u32; 7] = [BARK, NUT, MAT, WEED, SHELL, DRIFT, CONTACT];
const SPIRAL: f64 = 2.399_963_23;
const TONE_STEPS: f64 = 10.0;
const TONE_STRIDE: f64 = 64.0;
const ALONG_MAX: f64 = 60.0;
const SWAY_ROOM: f32 = 1.3;

type Point = [f64; 3];
type Mark = [f64; 5];

pub struct ShoreMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub triangle_kinds: Vec<u32>,
    pub bounds: [f32; 4],
}

struct Dice(u32);

impl Dice {
    fn new(seed: u32) -> Self {
        Self(361_771u32.wrapping_add(seed.wrapping_mul(1073)))
    }

    fn roll(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0) / 4_294_967_296.0
    }

    fn pick(&mut self, low: f64, high: f64) -> f64 {
        low + (high - low) * self.roll()
    }
}

#[derive(Default)]
struct Builder {
    corners: Vec<Mark>,
    looks: Vec<(u32, f64)>,
}

impl Builder {
    fn tri(&mut self, a: Mark, b: Mark, c: Mark, kind: u32, tone: f64) {
        self.corners.extend([a, b, c]);
        self.looks.push((kind, tone));
    }

    fn quad(&mut self, a: Mark, b: Mark, c: Mark, d: Mark, kind: u32, tone: f64) {
        self.tri(a, b, c, kind, tone);
        self.tri(a, c, d, kind, tone);
    }

    fn strip(&mut self, low: &[Mark], high: &[Mark], kind: u32, tone: f64) {
        for index in 1..low.len() {
            self.quad(low[index - 1], low[index], high[index], high[index - 1], kind, tone);
        }
    }

    fn extent(&self) -> (f64, f64) {
        self.corners.iter().fold((0.0, 0.0), |(high, wide), point| (f64::max(high, point[1]), f64::max(wide, hypot(point[0], point[2]))))
    }

    fn fit(&mut self, across: f64, up: f64) {
        self.corners.iter_mut().for_each(|point| {
            point[0] *= across;
            point[1] = f64::max(0.0, point[1] * up);
            point[2] *= across;
        });
    }

    fn finish(self, sways: bool) -> ShoreMesh {
        let mut mesh = ShoreMesh { positions: Vec::new(), normals: Vec::new(), uvs: Vec::new(), indices: Vec::new(), triangle_kinds: Vec::new(), bounds: [0.0; 4] };
        let mut shared: HashMap<[u32; 5], u32> = HashMap::new();
        for (corners, (kind, tone)) in self.corners.chunks_exact(3).zip(&self.looks) {
            let points = [0, 1, 2].map(|corner| Vec3::new(corners[corner][0] as f32, corners[corner][1] as f32, corners[corner][2] as f32));
            if (points[1] - points[0]).cross(points[2] - points[0]).length_squared() < 1.0e-16 {
                continue;
            }
            let flat = if ROUND_KINDS.contains(kind) { 0 } else { mesh.triangle_kinds.len() as u32 + 1 };
            let level = (tone.clamp(0.0, 1.5) * TONE_STEPS).round();
            for (point, corner) in points.iter().zip(corners) {
                let uv = [(f64::from(*kind) * 2.0 + corner[3].clamp(0.0, 1.0)) as f32, (level * TONE_STRIDE + corner[4].clamp(0.0, ALONG_MAX)) as f32];
                let key = [point.x.to_bits(), point.y.to_bits(), point.z.to_bits(), if flat == 0 { *kind } else { u32::MAX }, flat];
                let normal_group = shared.len() as u32;
                let group = *shared.entry(key).or_insert(normal_group);
                mesh.indices.push(group);
                mesh.positions.push(point.to_array());
                mesh.uvs.push(uv);
            }
            mesh.triangle_kinds.push(*kind);
        }
        mesh.normals = group_normals(&mesh.positions, &mesh.indices, shared.len());
        mesh.indices = (0..mesh.positions.len() as u32).collect();
        let points: Vec<Vec3> = mesh.positions.iter().copied().map(Vec3::from).collect();
        let [x, y, z, radius] = if points.is_empty() { [0.0; 4] } else { bounding_sphere(&points) };
        mesh.bounds = [x, y, z, radius * if sways { SWAY_ROOM } else { 1.0 }];
        mesh.welded()
    }
}

fn group_normals(positions: &[[f32; 3]], groups: &[u32], count: usize) -> Vec<[f32; 3]> {
    let mut places = vec![Vec3::ZERO; count];
    groups.iter().zip(positions).for_each(|(group, position)| places[*group as usize] = Vec3::from(*position));
    let normals = smooth_normals(&places, groups);
    groups.iter().map(|group| normals[*group as usize]).collect()
}

impl ShoreMesh {
    fn welded(self) -> Self {
        let mut seen: HashMap<[u32; 8], u32> = HashMap::new();
        let mut out = Self { positions: Vec::new(), normals: Vec::new(), uvs: Vec::new(), indices: Vec::with_capacity(self.indices.len()), triangle_kinds: self.triangle_kinds, bounds: self.bounds };
        for ((position, normal), uv) in self.positions.iter().zip(&self.normals).zip(&self.uvs) {
            let key = [position[0], position[1], position[2], normal[0], normal[1], normal[2], uv[0], uv[1]].map(f32::to_bits);
            let next = out.positions.len() as u32;
            let index = *seen.entry(key).or_insert(next);
            if index == next {
                out.positions.push(*position);
                out.normals.push(*normal);
                out.uvs.push(*uv);
            }
            out.indices.push(index);
        }
        out
    }
}

fn step(point: Point, turn: f64, away: f64, up: f64) -> Point {
    [point[0] + cos(turn) * away, point[1] + up, point[2] + sin(turn) * away]
}

fn mark(point: Point, across: f64, along: f64) -> Mark {
    [point[0], point[1], point[2], across, along]
}

fn blend(from: Point, to: Point, share: f64) -> Point {
    [0, 1, 2].map(|axis| from[axis] + (to[axis] - from[axis]) * share)
}

struct Stem {
    lean: [f64; 2],
    bow: f64,
    side: f64,
}

impl Stem {
    fn at(&self, y: f64) -> Point {
        let along = y + self.bow * y * (1.0 - y);
        let weave = self.side * sin(PI * y) * (1.1 - y);
        [self.lean[0] * along + weave, y, self.lean[1] * along + weave * 0.53]
    }
}

const PALMS: [(f64, f64, f64, f64, f64, f64); 3] = [(0.29, 0.06, 0.48, 0.057, 0.99, 0.33), (0.13, -0.05, 0.16, -0.024, 0.91, 0.94), (0.42, 0.09, 0.69, -0.053, 1.05, 1.31)];
const TRUNK: [(f64, f64); 19] = [
    (-0.03, 0.056),
    (0.0, 0.051),
    (0.018, 0.041),
    (0.043, 0.032),
    (0.08, 0.027),
    (0.145, 0.024),
    (0.23, 0.022),
    (0.32, 0.021),
    (0.42, 0.020),
    (0.515, 0.019),
    (0.61, 0.0184),
    (0.70, 0.018),
    (0.79, 0.0176),
    (0.87, 0.017),
    (0.93, 0.0168),
    (0.966, 0.019),
    (0.986, 0.028),
    (1.0, 0.024),
    (1.01, 0.012),
];

pub fn palm(variant: usize, far: bool) -> ShoreMesh {
    let mut dice = Dice::new(variant as u32);
    let mut out = Builder::default();
    let (lean_x, lean_z, bow, side, spread, phase) = PALMS[variant];
    let stem = Stem { lean: [lean_x, lean_z], bow, side };
    let size = dice.pick(0.93, 1.07);
    let base_turn = phase + dice.pick(-0.28, 0.28);
    let ribs: [f64; 10] = std::array::from_fn(|_| dice.pick(0.94, 1.07));
    palm_trunk(&mut out, &stem, size, &ribs, far);
    let heart = stem.at(1.0);
    if !far {
        palm_boots(&mut out, &stem, base_turn, &mut dice);
        palm_nuts(&mut out, heart, base_turn, &mut dice);
    }
    let count = 21 + (variant % 3) as i32;
    for index in -3..count {
        let mut own = Dice::new(1000 * (variant as u32 + 1) + (index + 3) as u32);
        frond(&mut out, heart, base_turn, spread, index, count, &mut own, far);
    }
    out.finish(true)
}

fn palm_trunk(out: &mut Builder, stem: &Stem, size: f64, ribs: &[f64; 10], far: bool) {
    let sides = if far { 5 } else { 10 };
    let mut before: Option<(Vec<Mark>, Point, f64)> = None;
    let mut bark = 0.0;
    for (row, (y, radius)) in TRUNK.into_iter().enumerate() {
        if far && row % 3 != 0 {
            continue;
        }
        let (centre, ahead, radius) = (stem.at(y), stem.at(y + 0.001), radius * size);
        let (slant_x, slant_z) = ((ahead[0] - centre[0]) * 1000.0, (ahead[2] - centre[2]) * 1000.0);
        let steep = sqrt(slant_x * slant_x + slant_z * slant_z + 1.0);
        let tilt = (y / 0.11).clamp(0.0, 1.0) / steep;
        if let Some((_, last, old)) = &before {
            bark += sqrt((0..3).map(|axis| (centre[axis] - last[axis]) * (centre[axis] - last[axis])).sum::<f64>()) / (old + radius);
        }
        let ring: Vec<Mark> = (0..=sides)
            .map(|corner| {
                let part = corner % sides;
                let turn = PI * 0.5 + part as f64 * TAU / sides as f64 + y * 0.24;
                let foot = f64::max(0.0, 1.0 - y.abs() * 16.0);
                let reach = radius * (ribs[part * 10 / sides] + if part % 2 == 1 { -0.066 } else { 0.14 } * foot);
                let (x, z) = (cos(turn) * reach, sin(turn) * reach);
                let climb = -(slant_x * x + slant_z * z) * tilt;
                let slide = climb / (1.0 + steep);
                [centre[0] + x + slide * slant_x, y + climb, centre[2] + z + slide * slant_z, corner as f64 / sides as f64, bark]
            })
            .collect();
        if let Some((last, _, _)) = &before {
            let light = if y > 0.965 {
                0.64
            } else if y < 0.05 {
                0.78
            } else if y > 0.92 {
                0.84
            } else {
                1.0
            };
            out.strip(last, &ring, BARK, light);
        }
        before = Some((ring, centre, radius));
    }
}

fn palm_boots(out: &mut Builder, stem: &Stem, base_turn: f64, dice: &mut Dice) {
    for index in 0..10 {
        let turn = base_turn + f64::from(index) * SPIRAL;
        let y = 0.936 + 0.0047 * f64::from(index);
        let (low, high, end) = (stem.at(y), stem.at(y + 0.021), dice.pick(0.032, 0.051));
        let bottom = [mark(step(low, turn - 0.31, 0.016, 0.0), 0.0, 0.0), mark(step(low, turn, 0.018, -0.004), 0.5, 0.0), mark(step(low, turn + 0.31, 0.016, 0.0), 1.0, 0.0)];
        let middle = [mark(step(high, turn - 0.47, 0.024, 0.0), 0.0, 0.55), mark(step(high, turn, 0.03, -0.005), 0.5, 0.55), mark(step(high, turn + 0.47, 0.024, 0.0), 1.0, 0.55)];
        let top = [mark(step(high, turn - 0.21, end, 0.012), 0.0, 1.0), mark(step(high, turn, end + 0.004, 0.009), 0.5, 1.0), mark(step(high, turn + 0.21, end, 0.017), 1.0, 1.0)];
        let light = dice.pick(0.65, 1.05);
        out.strip(&bottom, &middle, FIBRE, light);
        out.strip(&middle, &top, FIBRE, light);
    }
}

fn palm_nuts(out: &mut Builder, heart: Point, base_turn: f64, dice: &mut Dice) {
    for index in 0..6 {
        let turn = base_turn + 2.56 * f64::from(index % 2) + 0.49 * f64::from(index / 2);
        let sag = [-0.014, -0.035, -0.006][index as usize / 2];
        let (radius, light) = (dice.pick(0.012, 0.016), dice.pick(0.76, 1.14));
        let centre = step(heart, turn, 0.042, sag);
        let rows: Vec<Vec<Mark>> = (0..=4)
            .map(|row| {
                let pitch = PI * (f64::from(row) / 4.0 - 0.5);
                (0..=6)
                    .map(|side| {
                        let around = TAU * f64::from(side % 6) / 6.0;
                        let point = [centre[0] + cos(around) * cos(pitch) * radius, centre[1] + sin(pitch) * radius * 1.25, centre[2] + sin(around) * cos(pitch) * radius];
                        mark(point, f64::from(side) / 6.0, f64::from(row) / 4.0)
                    })
                    .collect()
            })
            .collect();
        rows.windows(2).for_each(|pair| out.strip(&pair[0], &pair[1], NUT, light));
    }
}

const DRY_STOPS: [f64; 6] = [0.0, 0.13, 0.31, 0.54, 0.79, 1.0];
const GREEN_STOPS: [f64; 8] = [0.0, 0.1, 0.23, 0.39, 0.56, 0.73, 0.88, 1.0];
const FAR_STOPS: [f64; 5] = [0.0, 0.25, 0.5, 0.78, 1.0];
const LEAFLETS: i32 = 5;
const FAR_FROND_SHARE: f64 = 0.66;

#[allow(clippy::too_many_arguments)]
fn frond(out: &mut Builder, heart: Point, base_turn: f64, spread: f64, index: i32, count: i32, dice: &mut Dice, far: bool) {
    let (dry, spear) = (index < 0, index >= count - 2);
    let age = f64::max(0.0, f64::from(index) / f64::from(count - 3));
    let turn = base_turn + f64::from(index) * SPIRAL + dice.pick(-0.15, 0.15);
    let old = pow(age, 6.0);
    let length = spread
        * if dry {
            dice.pick(0.23, 0.385)
        } else if spear {
            dice.pick(0.295, 0.428)
        } else {
            dice.pick(0.577, 0.638) * (0.91 + 0.09 * sin(PI * age) - 0.132 * old)
        };
    let (start, end) = if dry {
        (dice.pick(-0.72, -0.13), dice.pick(-2.04, -1.77))
    } else if spear {
        (dice.pick(1.37, 1.55), dice.pick(0.69, 1.26))
    } else {
        (0.25 + 1.17 * age + dice.pick(-0.115, 0.115), -1.95 + 1.29 * age + 0.82 * pow(age, 4.0) + dice.pick(-0.22, 0.2))
    };
    let bend = start - end;
    let width = length * if dry { 0.20 } else if spear { 0.094 } else { dice.pick(0.154, 0.199) };
    let (roll, twist) = (dice.pick(-0.39, 0.39), dice.pick(-0.55, 0.55));
    let (sweep, kink) = (dice.pick(-0.135, 0.135), dice.pick(-0.047, 0.047));
    let fold = if dry { 0.91 } else if spear { -0.94 } else { dice.pick(0.33, 0.61) - 0.5 * pow(age, 5.0) };
    let light = if dry { dice.pick(0.75, 1.12) } else if spear { 1.19 } else { dice.pick(0.83, 1.02) + 0.14 * age };
    let kind = if dry { DRY } else { FROND };
    let root = step(heart, turn, 0.012, if dry { -0.024 } else { -0.012 + 0.028 * age });
    let stops: &[f64] = if far {
        &FAR_STOPS
    } else if dry {
        &DRY_STOPS
    } else {
        &GREEN_STOPS
    };
    let mut before: Option<(Mark, [Mark; 2])> = None;
    for along in stops.iter().copied() {
        let theta = start - bend * along;
        let away = length * (sin(start) - sin(theta)) / bend;
        let climb = length * (cos(theta) - cos(start)) / bend;
        let drift = length * (sweep * along * along + kink * pow(along, 4.0));
        let spine = step(step(root, turn, away, climb), turn + PI * 0.5, drift, 0.0);
        let crease = fold * (0.78 + 0.32 * sin(along * PI)) + 0.23 * along;
        let reach = if far { width * FAR_FROND_SHARE * pow(sin(PI * (0.06 + 0.9 * along)), 0.43) } else { width };
        let wings = [-1.0, 1.0].map(|sign| {
            let bank = roll + twist * along - sign * crease;
            let lift = reach * sign * sin(bank);
            let raised = step(spine, turn, -sin(theta) * lift, cos(theta) * lift);
            mark(step(raised, turn + PI * 0.5, reach * sign * cos(bank), 0.0), (sign + 1.0) / 2.0, along)
        });
        let ridge = mark(spine, 0.5, along);
        if let Some((old_ridge, old_wings)) = before {
            let value = light * (0.76 + 0.24 * f64::min(1.0, along * 2.0));
            for (old_wing, wing) in old_wings.into_iter().zip(wings) {
                if far {
                    out.quad(old_ridge, old_wing, wing, ridge, kind, value * 0.9);
                    continue;
                }
                comb(out, Comb { ridge: old_ridge, next: ridge, wing: old_wing, next_wing: wing, turn, theta, length, width }, kind, value, dice);
            }
        }
        before = Some((ridge, wings));
    }
}

struct Comb {
    ridge: Mark,
    next: Mark,
    wing: Mark,
    next_wing: Mark,
    turn: f64,
    theta: f64,
    length: f64,
    width: f64,
}

fn between(from: Mark, to: Mark, share: f64) -> Mark {
    std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * share)
}

fn comb(out: &mut Builder, comb: Comb, kind: u32, value: f64, dice: &mut Dice) {
    out.quad(comb.ridge, between(comb.ridge, comb.wing, 0.046), between(comb.next, comb.next_wing, 0.035), comb.next, kind, value);
    for index in 0..LEAFLETS {
        let share = f64::from(index) / f64::from(LEAFLETS);
        let along = comb.ridge[4] + (comb.next[4] - comb.ridge[4]) * share;
        if along < 0.071 {
            continue;
        }
        let base = between(comb.ridge, comb.next, share);
        let edge = between(comb.wing, comb.next_wing, share);
        let taper = pow(f64::max(sin(PI * along), 0.0), 0.43);
        let mut middle = between(base, edge, (0.59 + 0.1 * dice.pick(-1.0, 1.0)) * taper);
        let mut tip = between(base, edge, dice.pick(0.81, 1.04) * taper);
        let slide = comb.length * 0.092 * (1.0 - along);
        for (point, weight) in [(&mut middle, 0.48), (&mut tip, 1.0)] {
            point[0] += slide * weight * cos(comb.theta) * cos(comb.turn);
            point[2] += slide * weight * cos(comb.theta) * sin(comb.turn);
            point[1] += slide * weight * sin(comb.theta) - comb.width * weight * weight * dice.pick(0.1, 0.37);
        }
        let wide = |point: Mark| -> Mark { std::array::from_fn(|axis| point[axis] + 0.173 * (comb.next[axis] - comb.ridge[axis])) };
        out.quad(base, wide(base), wide(middle), middle, kind, value);
        out.tri(middle, wide(middle), tip, kind, value * 0.91);
    }
}

pub fn thicket(variant: usize, far: bool) -> ShoreMesh {
    let near = thicket_shape(variant, false);
    let (high, wide) = near.0.extent();
    let (across, up) = (near.1 / (2.0 * wide), 1.0 / high);
    let mut shape = if far { thicket_shape(variant, true).0 } else { near.0 };
    shape.fit(across, up);
    shape.finish(true)
}

fn cane(out: &mut Builder, path: &[Point], widths: &[f64], sides: usize, tone: f64, phase: f64, kind: u32) {
    let mut along = 0.0;
    let mut before: Option<Vec<Mark>> = None;
    for (index, point) in path.iter().enumerate() {
        if index > 0 {
            let last = path[index - 1];
            along += sqrt((0..3).map(|axis| (point[axis] - last[axis]) * (point[axis] - last[axis])).sum::<f64>()) / (widths[index] + widths[index - 1]);
        }
        let ring: Vec<Mark> = (0..=sides).map(|side| mark(step(*point, phase + TAU * (side % sides) as f64 / sides as f64, widths[index], 0.0), side as f64 / sides as f64, along)).collect();
        if let Some(last) = &before {
            out.strip(last, &ring, kind, tone * (0.92 + 0.08 * index as f64));
        }
        before = Some(ring);
    }
}

struct Blade {
    base: Point,
    turn: f64,
    length: f64,
    width: f64,
    pitch: f64,
    bend: f64,
    tone: f64,
    fold: f64,
}

fn blade(out: &mut Builder, blade: Blade, dice: &mut Dice, far: bool) {
    let (twist, bank, sweep) = (dice.pick(-0.53, 0.53), dice.pick(-0.36, 0.36), dice.pick(-0.29, 0.29));
    let rows = if far { 2 } else { 4 };
    let part = 1.0 / f64::from(rows);
    let mut point = blade.base;
    let mut before: Option<Vec<Mark>> = None;
    for row in 0..=rows {
        let along = f64::from(row) * part;
        if row > 0 {
            let middle = along - part * 0.5;
            let pitch = blade.pitch - blade.bend * middle;
            point = step(point, blade.turn + sweep * middle, blade.length * part * cos(pitch), blade.length * part * sin(pitch));
        }
        let (pitch, heading) = (blade.pitch - blade.bend * along, blade.turn + sweep * along);
        let sides: &[f64] = if far { &[-1.0, 1.0] } else { &[-1.0, 0.0, 1.0] };
        let section: Vec<Mark> = sides
            .iter()
            .map(|side| {
                let roll = bank + twist * along + side * blade.fold * (0.65 + 0.55 * sin(along * PI));
                let wing = side * blade.width * 0.5 * (0.025 + 0.975 * pow(f64::max(sin(PI * along), 0.0), 0.58));
                let rise = wing * sin(roll);
                let raised = step(point, heading + PI * 0.5, wing * cos(roll), rise * cos(pitch));
                mark(step(raised, heading, -rise * sin(pitch), 0.0), 0.5 + 0.5 * side, along)
            })
            .collect();
        if let Some(last) = &before {
            out.strip(last, &section, LEAF, blade.tone * (0.81 + 0.21 * along));
        }
        before = Some(section);
    }
}

fn thicket_shape(variant: usize, far: bool) -> (Builder, f64) {
    let mut dice = Dice::new(50 + variant as u32);
    let mut out = Builder::default();
    let turn = dice.pick(0.0, TAU);
    let span = match variant {
        0 => broadleaf(&mut out, turn, &mut dice, far),
        1 => shrub(&mut out, turn, &mut dice, far),
        _ => rosette(&mut out, turn, &mut dice, far),
    };
    (out, span)
}

fn broadleaf(out: &mut Builder, turn: f64, dice: &mut Dice, far: bool) -> f64 {
    for (stalk, size) in [1.0, 0.81, 0.64].into_iter().enumerate() {
        let heading = turn + stalk as f64 * 2.51;
        let base = step([0.0; 3], heading, if stalk > 0 { 0.14 } else { 0.0 }, 0.0);
        let neck = step(base, heading, if stalk > 0 { 0.105 } else { 0.035 }, 0.3 * size);
        let waist = step(base, heading, if stalk > 0 { 0.035 } else { 0.012 }, neck[1] * 0.48);
        let phase = dice.pick(0.0, TAU);
        cane(out, &[base, waist, neck], &[0.058 * size, 0.048 * size, 0.024 * size], if far { 3 } else { 5 }, 0.82, phase, FIBRE);
        let count = 7 - stalk;
        for index in 0..count {
            let age = index as f64 / (count - 1) as f64;
            let away = heading + SPIRAL * index as f64 + dice.pick(-0.24, 0.24);
            let angle = 1.44 - age * 1.18 + dice.pick(-0.11, 0.11);
            let start = step(neck, away, 0.009, -age * neck[1] * 0.38);
            let stalk_m = size * 0.22 * dice.pick(0.85, 1.14);
            let joint = step(start, away, stalk_m * cos(angle), stalk_m * sin(angle));
            let phase = dice.pick(0.0, TAU);
            if !far {
                cane(out, &[start, joint], &[0.015 * size, 0.006 * size], 3, 0.98 - 0.23 * age, phase, FIBRE);
            }
            let length = size * 0.58 * dice.pick(0.89, 1.07) * (1.0 - 0.22 * age * age);
            let width = length * 0.51 * dice.pick(0.88, 1.1);
            let bend = 0.46 + age * dice.pick(0.84, 1.22);
            let tone = 1.19 - 0.35 * age + dice.pick(-0.1, 0.09);
            let fold = if index == 0 { 0.87 } else { dice.pick(-0.34, 0.27) };
            blade(out, Blade { base: joint, turn: away, length, width, pitch: angle + 0.12, bend, tone, fold }, dice, far);
        }
    }
    1.55
}

fn shrub(out: &mut Builder, turn: f64, dice: &mut Dice, far: bool) -> f64 {
    let sides = if far { 3 } else { 6 };
    let fork = step([0.0; 3], turn, 0.08, 0.31);
    let phase = dice.pick(0.0, TAU);
    cane(out, &[[0.0; 3], step([0.0; 3], turn + 0.72, 0.068, fork[1] * 0.55), fork], &[0.078, 0.06, 0.049], sides, 0.8, phase, BARK);
    for limb in 0..5 {
        let heading = turn + f64::from(limb) * SPIRAL + dice.pick(-0.26, 0.26);
        let reach = if limb == 0 { 0.13 } else { dice.pick(0.34, 0.46) };
        let height = 0.47 - f64::from(limb) * 0.066 + dice.pick(-0.035, 0.035);
        let crook = step(fork, heading + 0.49, reach * 0.57, height * 0.38);
        let bud = step(fork, heading, reach, height);
        let (phase, tone) = (dice.pick(0.0, TAU), dice.pick(0.67, 0.9));
        cane(out, &[fork, crook, bud], &[0.036, 0.024, 0.012], if far { 3 } else { 4 }, tone, phase, BARK);
        for sign in [-1.0, 1.0] {
            let away = heading + sign * dice.pick(0.81, 1.31);
            let tip = step(bud, away, dice.pick(0.102, 0.166), dice.pick(0.091, 0.175));
            let phase = dice.pick(0.0, TAU);
            if !far {
                cane(out, &[bud, tip], &[0.014, 0.006], 3, 0.91, phase, FIBRE);
            }
            for index in 0..7 {
                let along = f64::from(index) / 6.0;
                let point = blend(bud, tip, along);
                let leaf = SmallLeaf {
                    base: point,
                    turn: away + SPIRAL * f64::from(index) + dice.pick(-0.36, 0.36),
                    pitch: -0.4 + 1.38 * along + dice.pick(-0.34, 0.34),
                    length: dice.pick(0.175, 0.254) * (1.0 - 0.29 * along * along),
                    slim: dice.pick(0.78, 1.03),
                    tilt: dice.pick(-0.59, 0.59),
                    tone: dice.pick(0.79, 1.1) + 0.19 * along - 0.032 * f64::from(limb),
                    folds: [dice.pick(0.12, 0.4), dice.pick(0.12, 0.4)],
                };
                if far && index % 2 == 1 {
                    continue;
                }
                small_leaf(out, &leaf, if far { 1.35 } else { 1.0 }, far);
            }
        }
    }
    1.38
}

struct SmallLeaf {
    base: Point,
    turn: f64,
    pitch: f64,
    length: f64,
    slim: f64,
    tilt: f64,
    tone: f64,
    folds: [f64; 2],
}

fn small_leaf(out: &mut Builder, leaf: &SmallLeaf, grown: f64, far: bool) {
    let (length, width) = (leaf.length, leaf.length * leaf.slim * grown);
    let along = |share: f64, sag: f64| step(leaf.base, leaf.turn, length * cos(leaf.pitch) * share, length * sin(leaf.pitch) * share + sag);
    let edge = |point: Point, side: f64, fold: f64| {
        let roll = leaf.tilt + side * fold;
        let lift = side * width * 0.5 * sin(roll);
        step(step(point, leaf.turn + PI * 0.5, side * width * 0.5 * cos(roll), lift * cos(leaf.pitch)), leaf.turn, -lift * sin(leaf.pitch), 0.0)
    };
    let (root, end, middle) = (mark(leaf.base, 0.5, 0.0), mark(along(1.0, 0.0), 0.5, 1.0), along(0.54, 0.014));
    if far {
        out.quad(root, mark(edge(middle, -1.0, leaf.folds[0]), 0.0, 0.54), end, mark(edge(middle, 1.0, leaf.folds[1]), 1.0, 0.54), SCRUB, leaf.tone);
        return;
    }
    for (side, fold) in [-1.0, 1.0].into_iter().zip(leaf.folds) {
        let across = 0.5 + side * 0.5;
        let widest = mark(edge(middle, side, fold), across, 0.54);
        let low = mark(blend(along(0.28, 0.0), edge(along(0.28, 0.0), side, fold), 0.86), across, 0.28);
        let high = mark(blend(along(0.79, 0.0), edge(along(0.79, 0.0), side, fold), 0.72), across, 0.79);
        let spine = mark(middle, 0.5, 0.54);
        out.quad(root, low, widest, spine, SCRUB, leaf.tone);
        out.quad(spine, widest, high, end, SCRUB, leaf.tone);
    }
}

fn rosette(out: &mut Builder, turn: f64, dice: &mut Dice, far: bool) -> f64 {
    let head = step([0.0; 3], turn, 0.063, 0.55);
    let phase = dice.pick(0.0, TAU);
    let path = [[0.0; 3], step([0.0; 3], turn, 0.016, 0.25), step(head, turn, -0.018, -0.1), head];
    cane(out, &path, &[0.079, 0.054, 0.069, 0.091], if far { 4 } else { 8 }, 0.75, phase, BARK);
    for index in 0..26 {
        let age = f64::from(index) / 25.0;
        let away = turn + f64::from(index) * SPIRAL + dice.pick(-0.14, 0.14);
        let base = step(head, away, 0.058, -0.012 - 0.108 * age);
        let length = (0.49 + 0.25 * sin(PI * age) - 0.087 * age) * dice.pick(0.9, 1.06);
        let width = length * dice.pick(0.31, 0.43);
        let pitch = 1.49 - 1.59 * age + dice.pick(-0.087, 0.087);
        let tone = 1.24 - 0.42 * age + dice.pick(-0.082, 0.082);
        let fold = dice.pick(-0.52, -0.19);
        blade(out, Blade { base, turn: away, length, width, pitch, bend: 0.71 + 0.93 * age, tone, fold }, dice, far);
    }
    1.61
}

#[allow(clippy::too_many_arguments)]
fn bloom(out: &mut Builder, base: Point, turn: f64, height: f64, reach: f64, width: f64, tone: f64, far: bool) {
    let axis = |along: f64| step(base, turn, reach * along * (0.38 + 0.62 * along), height * along);
    let rows = if far { 2 } else { 5 };
    let mut before: Option<Vec<Mark>> = None;
    for row in 0..=rows {
        let along = f64::from(row) / f64::from(rows);
        let ring: Vec<Mark> = (0..4).map(|side| mark(step(axis(along), turn + f64::from(side) * TAU / 3.0, 0.0035 - 0.002 * along, 0.0), f64::from(side) / 3.0, along)).collect();
        if let Some(last) = &before {
            out.strip(last, &ring, BLOOM, tone);
        }
        before = Some(ring);
    }
    let grains = if far { 5 } else { 17 };
    for grain in 0..grains {
        let part = f64::from(grain) * 17.0 / f64::from(grains);
        let away = turn + 2.4 * part;
        let base = axis(0.59 + part * 0.021);
        let wide = width * (0.17 + 0.21 * sin(part * 0.19)) * if far { 2.2 } else { 1.0 };
        let middle = step(base, away, wide * 0.78, 0.021);
        let tip = mark(step(base, away, wide, 0.049), 0.5, 1.0);
        let (left, right) = (mark(step(middle, away + PI * 0.5, 0.006, 0.0), 0.0, 0.8), mark(step(middle, away - PI * 0.5, 0.006, 0.0), 1.0, 0.8));
        let base = mark(base, 0.5, 0.6);
        out.tri(base, left, tip, BLOOM, tone);
        out.tri(base, tip, right, BLOOM, tone * 0.86);
    }
}

pub fn tussock(variant: usize, far: bool) -> ShoreMesh {
    let mut dice = Dice::new(100 + variant as u32);
    let mut out = Builder::default();
    let offset = TAU * dice.roll();
    let blown = if variant == 1 { 0.122 } else { 0.049 };
    for clump in 0..10 {
        let turn = offset + f64::from(clump) * 2.4 + dice.roll() * 0.49;
        let skirt = clump < 6;
        let root = step([0.0; 3], turn, if skirt { 0.085 + dice.roll() * 0.068 } else { 0.056 * dice.roll() }, -0.014);
        let height = if skirt { 0.19 } else { 0.32 } + 0.105 * dice.roll();
        let reach = if skirt { 0.14 + 0.072 * dice.roll() } else { 0.035 + 0.058 * dice.roll() };
        let (twist, tone) = ((dice.roll() - 0.5) * 0.78, 0.69 + 0.32 * dice.roll() + if skirt { 0.12 } else { 0.0 });
        for index in 0..7 {
            let away = turn + f64::from(index - 3) * 0.28;
            let (tall, far_out) = (height * (0.56 + 0.46 * dice.roll()), reach * (0.61 + 0.98 * dice.roll()));
            if far && index % 3 != 0 {
                continue;
            }
            let wide = (0.008 + 0.012 * f64::from(index % 3)) * if far { 3.2 } else { 1.0 };
            let stops: &[f64] = if far { &[0.0, 0.55, 1.0] } else { &[0.0, 0.33, 0.67, 1.0] };
            let mut before: Option<Vec<Mark>> = None;
            for along in stops.iter().copied() {
                let mut point = step(root, away, far_out * along * along, tall * along - 0.12 * pow(along, 4.0));
                point[0] += blown * along * along;
                let row: Vec<Mark> = [0.0, 1.0].into_iter().map(|side| mark(step(point, away + PI * 0.5 + twist * along, (side - 0.5) * wide * (1.0 - along * along * 0.94), 0.0), side, along)).collect();
                if let Some(last) = &before {
                    out.strip(last, &row, BLADE, tone * (0.69 + 0.6 * along));
                }
                before = Some(row);
            }
        }
    }
    let top = if variant == 0 { 0.78 } else { 0.71 };
    for seed in 0..7 {
        let turn = offset + f64::from(seed) * 2.4 + dice.roll() * 0.46;
        let root = step([0.0; 3], turn, 0.018 + 0.082 * dice.roll(), -0.009);
        let tall = top * if seed == 0 { 1.0 } else { 0.68 + 0.3 * dice.roll() };
        let (reach, wide, tone) = (0.043 + 0.153 * dice.roll(), 0.055 + 0.05 * dice.roll(), 0.98 + 0.32 * dice.roll());
        bloom(&mut out, root, turn, tall, reach, wide, tone, far);
    }
    out.finish(true)
}

pub fn creeper() -> ShoreMesh {
    let mut dice = Dice::new(104);
    let mut out = Builder::default();
    let offset = TAU * dice.roll();
    for runner in 0..3 {
        let turn = offset + TAU * f64::from(runner) / 3.0 + 0.4 * dice.roll();
        let mut point: Point = [0.0, -0.008, 0.0];
        let ring = |point: Point, radius: f64, along: f64| -> Vec<Mark> {
            (0..4)
                .map(|side| {
                    let around = f64::from(side % 3) * TAU / 3.0;
                    mark(step(point, turn + PI * 0.5, radius * sin(around), radius * cos(around)), f64::from(side) / 3.0, along)
                })
                .collect()
        };
        let mut before = ring(point, 0.012, 0.0);
        for joint in 0..4 {
            let part = f64::from(joint);
            let heading = turn + (dice.roll() - 0.5) * 0.91;
            point = step(point, heading, 0.098 + 0.034 * dice.roll(), 0.0);
            point[1] = 0.026 + dice.roll() * 0.029 + 0.012 * part;
            let next = ring(point, 0.01 - 0.0018 * part, (part + 1.0) * 6.0);
            out.strip(&before, &next, FIBRE, 0.82);
            before = next;
            for side in [-1.0, 1.0] {
                let length = (0.104 + 0.064 * dice.roll()) * (1.0 - 0.09 * part);
                let leaf = SmallLeaf {
                    base: point,
                    turn: heading + side * (1.51 - 0.41 * part + 0.48 * (dice.roll() - 0.5)),
                    pitch: atan2(0.05 + 0.07 * dice.roll(), length),
                    length,
                    slim: 0.84 + 0.34 * dice.roll(),
                    tilt: (dice.roll() - 0.5) * 0.52,
                    tone: 0.73 + 0.26 * dice.roll() + 0.087 * part,
                    folds: [0.35, 0.35],
                };
                small_leaf(&mut out, &leaf, 1.0, false);
            }
            if joint == 0 {
                let height = 0.2 - f64::from(runner) * 0.03 + 0.045 * dice.roll();
                let (away, reach, wide, tone) = (turn + 0.56 * dice.roll(), 0.05 + 0.05 * dice.roll(), 0.126 + 0.04 * dice.roll(), 1.09 + 0.23 * dice.roll());
                bloom(&mut out, point, away, height, reach, wide, tone, true);
            }
        }
    }
    out.finish(true)
}

pub fn litter() -> ShoreMesh {
    let mut dice = Dice::new(120);
    let mut out = Builder::default();
    for index in 0..30 {
        let share = (f64::from(index) + dice.roll()) / 30.0;
        let point = step([0.0; 3], f64::from(index) * SPIRAL, sqrt(share), 0.006 + 0.028 * dice.roll());
        let leaf = SmallLeaf {
            base: point,
            turn: TAU * dice.roll(),
            pitch: dice.pick(-0.05, 0.28),
            length: dice.pick(0.09, 0.19),
            slim: dice.pick(0.34, 0.62),
            tilt: dice.pick(-0.5, 0.5),
            tone: dice.pick(0.35, 1.3),
            folds: [dice.pick(0.1, 0.55), dice.pick(0.1, 0.55)],
        };
        small_leaf(&mut out, &leaf, 1.0, false);
    }
    out.finish(false)
}

const MAT_ACROSS: [f64; 2] = [0.86, 0.38];
const MAT_HIGH: f64 = 0.055;
const MAT_SUNK: f64 = 0.02;
const KELP_FRONDS: u32 = 24;
const KELP_JOINTS: u32 = 7;
const KELP_LIES: f64 = 0.024;

fn mat_height(x: f64, z: f64) -> f64 {
    MAT_HIGH * sqrt(f64::max(0.0, 1.0 - hypot(x / MAT_ACROSS[0], z / MAT_ACROSS[1]) / 0.8))
}

pub fn seaweed() -> ShoreMesh {
    let mut dice = Dice::new(130);
    let mut out = Builder::default();
    let (sides, rows) = (12, 3);
    let mut before: Option<Vec<Mark>> = None;
    for row in 0..=rows {
        let along = f64::from(row) / f64::from(rows);
        let ring: Vec<Mark> = (0..=sides)
            .map(|side| {
                let around = TAU * f64::from(side % sides) / f64::from(sides);
                let ragged = 0.8 + 0.14 * sin(3.0 * around + 1.0) + 0.09 * sin(7.0 * around);
                let reach = (1.0 - along) * ragged;
                let swell = 1.0 + 0.3 * (1.0 - along) * sin(5.0 * around + 6.0 * along);
                let height = (MAT_HIGH + MAT_SUNK) * sqrt(along) * swell - MAT_SUNK;
                [cos(around) * reach * MAT_ACROSS[0], height, sin(around) * reach * MAT_ACROSS[1], f64::from(side) / f64::from(sides), along]
            })
            .collect();
        if let Some(last) = &before {
            out.strip(last, &ring, MAT, 0.9 + 0.1 * along);
        }
        before = Some(ring);
    }
    for frond in 0..KELP_FRONDS {
        let part = f64::from(frond);
        let mut point = [dice.pick(-0.75, 0.75), 0.0, dice.pick(-0.3, 0.3)];
        let mut heading = PI * f64::from(frond % 2) + dice.pick(-1.0, 1.0);
        let (stride, wide) = (dice.pick(0.045, 0.075), dice.pick(0.006, 0.017));
        let (tone, coil) = (dice.pick(0.7, 1.25), dice.pick(-0.55, 0.55));
        let mut before: Option<[Mark; 2]> = None;
        for joint in 0..=KELP_JOINTS {
            let along = f64::from(joint) / f64::from(KELP_JOINTS);
            let half = wide * (0.6 + 0.4 * sin(PI * along)) * (1.0 - along * along * along * along);
            let frill = 0.6 * half * sin(11.0 * along + part);
            point[1] = KELP_LIES + mat_height(point[0], point[2]) + 0.016 * sin(TAU * along + part).abs() * (1.0 - along);
            let row = [mark(step(point, heading + PI * 0.5, half, frill), 0.0, along), mark(step(point, heading - PI * 0.5, half, -frill), 1.0, along)];
            if let Some(last) = &before {
                out.strip(last, &row, WEED, tone);
            }
            before = Some(row);
            heading += coil * (0.4 + along) + dice.pick(-0.2, 0.2);
            point = step(point, heading, stride, 0.0);
        }
    }
    out.finish(false)
}

pub fn shells() -> ShoreMesh {
    let mut dice = Dice::new(140);
    let mut out = Builder::default();
    for index in 0..11 {
        let centre = step([0.0; 3], f64::from(index) * SPIRAL, 0.95 * sqrt((f64::from(index) + 0.5) / 11.0), 0.004);
        let (turn, size, tone) = (TAU * dice.roll(), dice.pick(0.028, 0.062), dice.pick(0.6, 1.35));
        if index % 4 == 3 {
            whelk(&mut out, centre, turn, size, tone);
        } else {
            scallop(&mut out, centre, turn, size, tone);
        }
    }
    out.finish(false)
}

fn scallop(out: &mut Builder, centre: Point, turn: f64, size: f64, tone: f64) {
    let mut before: Option<Vec<Mark>> = None;
    for row in 0..=4 {
        let along = f64::from(row) / 4.0;
        let arc: Vec<Mark> = (0..=12)
            .map(|rib| {
                let share = f64::from(rib) / 12.0;
                let spread = (share - 0.5) * 2.5;
                let reach = size * along * (1.0 - 0.13 * spread * spread);
                let ridge = if rib % 2 == 0 { 0.045 } else { -0.02 } * size * along;
                let dome = size * 0.42 * sin(PI * f64::min(1.0, 0.12 + 0.88 * along)) * (1.0 - 0.36 * spread * spread) + ridge;
                mark(step(centre, turn + spread, reach, f64::max(0.0, dome)), share, along)
            })
            .collect();
        if let Some(last) = &before {
            out.strip(last, &arc, SHELL, tone);
        }
        before = Some(arc);
    }
}

fn whelk(out: &mut Builder, centre: Point, turn: f64, size: f64, tone: f64) {
    let mut before: Option<Vec<Mark>> = None;
    for row in 0..=7 {
        let along = f64::from(row) / 7.0;
        let belly = size * 0.42 * pow(f64::max(sin(PI * (0.08 + 0.92 * pow(along, 0.62))), 0.0), 0.8) * (1.0 + 0.12 * f64::from(row % 2));
        let spine = step(centre, turn, size * 1.9 * (along - 0.4), size * 0.34);
        let ring: Vec<Mark> = (0..=8)
            .map(|side| {
                let around = TAU * f64::from(side % 8) / 8.0;
                mark(step(spine, turn + PI * 0.5, cos(around) * belly, sin(around) * belly), f64::from(side) / 8.0, along)
            })
            .collect();
        if let Some(last) = &before {
            out.strip(last, &ring, SHELL, tone);
        }
        before = Some(ring);
    }
}

struct Limb {
    start: Point,
    end: Point,
    radius: f64,
    curve: f64,
    sides: usize,
    rows: usize,
}

fn driftwood_limb(out: &mut Builder, limb: Limb, dice: &mut Dice) -> Vec<Point> {
    let phase = dice.roll() * TAU;
    let reach: Point = [0, 1, 2].map(|axis| limb.end[axis] - limb.start[axis]);
    let length = sqrt(reach.iter().map(|part| part * part).sum::<f64>());
    let (heading, climb) = (atan2(reach[2], reach[0]), asin(reach[1] / length));
    let mut path = Vec::with_capacity(limb.rows + 1);
    let mut before: Option<Vec<Mark>> = None;
    for row in 0..=limb.rows {
        let along = row as f64 / limb.rows as f64;
        let mut point: Point = [0, 1, 2].map(|axis| limb.start[axis] + reach[axis] * along);
        point[1] += limb.curve * sin(PI * along);
        point[2] += 0.21 * limb.radius * sin(9.0 * along);
        path.push(point);
        let ends = row == 0 || row == limb.rows;
        let ring: Vec<Mark> = (0..=limb.sides)
            .map(|side| {
                let around = TAU * (side % limb.sides) as f64 / limb.sides as f64;
                let gnarl = 0.94 + 0.09 * cos(5.0 * around + 2.0 * along) + 0.06 * sin(9.0 * around + phase) + 0.12 * cos(10.0 * along + around);
                let radius = limb.radius * (1.0 - 0.54 * along) * gnarl;
                let (across, high) = (cos(around) * radius, sin(around) * radius);
                let split = if ends { limb.radius * 0.42 * sin(17.0 * around + phase) } else { 0.0 } - sin(climb) * high;
                let place = [point[0] - sin(heading) * across + cos(heading) * split, point[1] + cos(climb) * high, point[2] + cos(heading) * across + sin(heading) * split];
                mark(place, side as f64 / limb.sides as f64, along * length / (limb.radius * 5.0))
            })
            .collect();
        if let Some(last) = &before {
            out.strip(last, &ring, DRIFT, 0.93 + 0.08 * sin(4.0 * along));
        }
        if ends {
            ring.windows(2).for_each(|pair| out.tri(pair[0], pair[1], mark(point, 0.5, 0.5), SPLIT, 0.87));
        }
        before = Some(ring);
    }
    path
}

pub fn driftwood() -> ShoreMesh {
    let mut dice = Dice::new(150);
    let mut out = Builder::default();
    let trunk = driftwood_limb(&mut out, Limb { start: [-0.49, 0.047, 0.0], end: [0.5, 0.069, 0.054], radius: 0.069, curve: 0.042, sides: 13, rows: 13 }, &mut dice);
    for index in 0..6 {
        let from = trunk[2 + index];
        let side = if index % 2 == 1 { 1.0 } else { -1.0 };
        let end = [from[0] + 0.13 + dice.roll() * 0.19, from[1] + 0.13 * dice.roll(), from[2] + side * (0.09 + dice.roll() * 0.16)];
        let (radius, curve) = (0.012 + 0.021 * dice.roll(), 0.05 * dice.roll());
        driftwood_limb(&mut out, Limb { start: from, end, radius, curve, sides: 6, rows: 5 }, &mut dice);
    }
    out.finish(false)
}

pub fn contact() -> ShoreMesh {
    let mut out = Builder::default();
    let ring = |radius: f64| -> Vec<Mark> { (0..=20).map(|side| mark(step([0.0; 3], TAU * f64::from(side % 20) / 20.0, radius, 0.0), 0.5, radius)).collect() };
    let rings = [0.0, 0.35, 0.7, 1.0].map(ring);
    rings.windows(2).for_each(|pair| out.strip(&pair[0], &pair[1], CONTACT, 1.0));
    out.finish(false)
}

#[cfg(test)]
mod tests;
