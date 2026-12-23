use super::place::{CORNERS, SoftKind, SoftThing, sheet_point};
use crate::planet_living::chart::{Chart, Fine};
use bevy::math::{DVec3, Vec2, Vec3, Vec4};
use std::f32::consts::{FRAC_PI_2, TAU};

pub const SLOTS: usize = 12;
pub const FREE: f32 = 0.0;
pub const BELL_SHARE: f32 = 0.55;
pub const ARMS: f32 = 8.0;
const BLEND_PARTS: i32 = 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SoftTier {
    #[default]
    High,
    Medium,
    Low,
}

impl SoftTier {
    pub const ALL: [SoftTier; 3] = [SoftTier::High, SoftTier::Medium, SoftTier::Low];

    pub fn named(name: &str) -> Option<SoftTier> {
        match name {
            "high" => Some(SoftTier::High),
            "medium" => Some(SoftTier::Medium),
            "low" => Some(SoftTier::Low),
            _ => None,
        }
    }

    pub fn side(self) -> usize {
        match self {
            SoftTier::High => 32,
            SoftTier::Medium => 24,
            SoftTier::Low => 20,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: DVec3,
    pub x: DVec3,
    pub up: DVec3,
    pub z: DVec3,
}

impl Frame {
    pub fn at(chart: &Chart, at: Fine) -> Frame {
        let tangents = chart.tangents(at);
        let up = tangents.up;
        let x = (tangents.along_u - up * up.dot(tangents.along_u)).normalize();
        Frame { origin: chart.world(at), x, up, z: x.cross(up) }
    }

    pub fn turned(&self, world: DVec3) -> Vec3 {
        DVec3::new(world.dot(self.x), world.dot(self.up), world.dot(self.z)).as_vec3()
    }

    pub fn local(&self, world: DVec3) -> Vec3 {
        self.turned(world - self.origin)
    }

    pub fn world(&self, local: Vec3) -> DVec3 {
        let local = local.as_dvec3();
        self.origin + self.x * local.x + self.up * local.y + self.z * local.z
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pin {
    pub column: usize,
    pub row: usize,
    pub holds: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cast {
    pub side: usize,
    pub home: Vec<Vec4>,
    pub normals: Vec<Vec3>,
    pub freedom: Vec<f32>,
    pub spacing: Vec2,
    pub pins: [Pin; CORNERS],
    pub wraps: bool,
}

pub fn corner_node(corner: usize, side: usize) -> [usize; 2] {
    [(corner % 2) * (side - 1), (corner / 2) * (side - 1)]
}

fn sheet(chart: &Chart, frame: &Frame, thing: &SoftThing, side: usize) -> Cast {
    let last = (side - 1) as f32;
    let spacing = Vec2::new(thing.size_mm[0] as f32, thing.size_mm[1] as f32) / (1000.0 * last);
    let corners = thing.corners.map(|corner| frame.local(chart.world(Fine::of(corner))));
    let mut pins = [Pin::default(); CORNERS];
    for tie in &thing.ties {
        let [column, row] = corner_node(tie.corner, side);
        pins[tie.corner] = Pin { column, row, holds: true };
    }
    let slack = match thing.kind {
        SoftKind::Net => 0.32,
        SoftKind::Awning => 0.12,
        _ => 0.05,
    };
    let is_flag = thing.kind == SoftKind::Flag;
    let mut home = Vec::with_capacity(side * side);
    let mut freedom = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let (s, t) = (column as f32 / last, row as f32 / last);
            let point = corners[0].lerp(corners[1], s).lerp(corners[2].lerp(corners[3], s), t);
            let dip = slack * (4.0 * s * (1.0 - s)).max(if thing.kind == SoftKind::Awning { 4.0 * t * (1.0 - t) } else { 0.0 });
            let held = if is_flag { (column == 0).then_some(if row * 2 < side { 0 } else { 2 }) } else { (0..CORNERS).find(|corner| pins[*corner].holds && corner_node(*corner, side) == [column, row]) };
            home.push((point - Vec3::Y * if held.is_some() { 0.0 } else { dip }).extend(held.map_or(FREE, |corner| -(corner as f32 + 1.0))));
            let nearest = pins.iter().filter(|pin| pin.holds).map(|pin| (Vec2::new(column as f32 - pin.column as f32, row as f32 - pin.row as f32) * spacing).length()).fold(f32::INFINITY, f32::min);
            freedom.push(if held.is_some() || !nearest.is_finite() { 0.0 } else if is_flag { column as f32 * spacing.x } else { nearest });
        }
    }
    let normals = normals_of(&home, side, false);
    Cast { side, home, normals, freedom, spacing, pins, wraps: false }
}

pub fn jelly_point(kind: SoftKind, radius: f32, arms: f32, seed: f32, turn: f32, down: f32) -> Vec4 {
    let (s, c) = turn.sin_cos();
    let wobble = 1.0 + 0.05 * (3.0 * turn + seed).sin() + 0.03 * (5.0 * turn - 2.0 * seed).sin();
    let afloat = kind == SoftKind::Drifting;
    let height = radius * if afloat { 0.78 } else { 0.42 };
    if down <= BELL_SHARE {
        let slope = down / BELL_SHARE * FRAC_PI_2;
        let reach = radius * slope.sin() * wobble;
        let rise = height * slope.cos() + if afloat { 0.0 } else { 0.006 };
        return Vec4::new(c * reach, rise, s * reach, if afloat { 0.012 } else { 0.007 });
    }
    let along = (down - BELL_SHARE) / (1.0 - BELL_SHARE);
    if afloat {
        let tuck = 1.0 - (along * 5.0).min(1.0);
        let reach = radius * (0.3 + 0.7 * tuck * tuck) * (1.0 - 0.55 * along);
        return Vec4::new(c * reach, -arms * along + 0.02 * radius * (1.0 - tuck), s * reach, 0.012 * (1.0 - along).powi(2) + 0.000_25);
    }
    let lobe = 0.5 + 0.5 * (turn * ARMS * 0.5 + seed).sin();
    let reach = radius * wobble + arms * along * (0.35 + 0.65 * lobe);
    Vec4::new(c * reach, 0.006 + 0.012 * (1.0 - along), s * reach, 0.003)
}

fn jelly(thing: &SoftThing, side: usize) -> Cast {
    let (radius, arms) = (thing.size_mm[0] as f32 / 1000.0, thing.size_mm[1] as f32 / 1000.0);
    let seed = (thing.dice & 0xff) as f32 / 255.0 * TAU;
    let home: Vec<Vec4> = (0..side * side)
        .map(|index| jelly_point(thing.kind, radius, arms, seed, (index % side) as f32 / side as f32 * TAU, (index / side) as f32 / (side - 1) as f32))
        .collect();
    let normals = normals_of(&home, side, true);
    let freedom = home.iter().map(|node| (0.012 - node.w).max(0.0) * 20.0).collect();
    Cast { side, home, normals, freedom, spacing: Vec2::new(radius, arms), pins: [Pin::default(); CORNERS], wraps: true }
}

pub fn draped(mut cast: Cast, thing: &SoftThing, pins: &[Pin; CORNERS], floor: impl Fn(f32, f32) -> f32) -> Cast {
    let hold = |corner: usize| {
        let tied = |corner: usize| thing.ties.iter().any(|tie| tie.corner == corner);
        let follows = if tied(corner) { corner } else if corner >= 2 && tied(corner - 2) { corner - 2 } else { corner & 2 };
        f32::from(u8::from(pins[follows].holds))
    };
    let [a, b, c, d] = [0, 1, 2, 3].map(hold);
    let last = (cast.side - 1) as f32;
    for (index, home) in cast.home.iter_mut().enumerate() {
        let (s, t) = ((index % cast.side) as f32 / last, (index / cast.side) as f32 / last);
        let held = (a + (b - a) * s) * (1.0 - t) + (c + (d - c) * s) * t;
        let fold = 0.02 + 0.03 * ((s * 19.0).sin() * (t * 13.0).cos()).abs();
        home.y = home.y * held + (floor(home.x, home.z) + fold) * (1.0 - held);
        cast.freedom[index] *= held;
    }
    cast.normals = normals_of(&cast.home, cast.side, cast.wraps);
    cast
}

pub fn cast(chart: &Chart, frame: &Frame, thing: &SoftThing, side: usize) -> Cast {
    if thing.kind.is_jelly() { jelly(thing, side) } else { sheet(chart, frame, thing, side) }
}

pub fn normals_of(nodes: &[Vec4], side: usize, wraps: bool) -> Vec<Vec3> {
    let at = |column: usize, row: usize| nodes[row * side + column].truncate();
    (0..side * side)
        .map(|index| {
            let (column, row) = (index % side, index / side);
            let (left, right) = if wraps { ((column + side - 1) % side, (column + 1) % side) } else { (column.saturating_sub(1), (column + 1).min(side - 1)) };
            let across = at(right, row) - at(left, row);
            let down = at(column, (row + 1).min(side - 1)) - at(column, row.saturating_sub(1));
            across.cross(down).normalize_or(Vec3::Y)
        })
        .collect()
}

pub fn lowest_clearance_mm(thing: &SoftThing, ground: &dyn jayzee_world::place::Ground) -> i32 {
    let mut least = i32::MAX;
    for down in 0..=8 {
        for across in 0..=8 {
            let at = sheet_point(&thing.corners, across * BLEND_PARTS / 8, down * BLEND_PARTS / 8, BLEND_PARTS);
            least = least.min(at.height_mm - ground.height_mm(at.place));
        }
    }
    least
}
