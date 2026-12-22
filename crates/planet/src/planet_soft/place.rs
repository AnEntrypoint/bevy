use crate::planet_living::session::{Need, Stand};
use jayzee_world::hash::mix3;
use jayzee_world::place::{BodyKey, CHUNK_MM, ChunkKey, Ground, Place, Shape, Spot};

pub const SOFT_TAG: u64 = jayzee_world::state::SOFT_TAG;
pub const POSTS_MAX: usize = 4;
pub const CORNERS: usize = 4;
pub const POST_SUNK_MM: i32 = 600;
pub const SHEET_CLEAR_MM: i32 = 200;
const UNIT: i32 = 1024;
const TREE_TAG: u64 = 1;
const LAND_BAND_MM: [i32; 2] = [900, 4_800];
const NET_BAND_MM: [i32; 2] = [1_400, 9_000];
const TIDE_BAND_MM: [i32; 2] = [-120, 480];
const SHALLOW_BAND_MM: [i32; 2] = [-4_500, -1_500];
const LEVEL_ENOUGH_MM: i32 = 900;
const LAND_TRIES: i32 = 8;
const NET_TRIES: i32 = 3;
const TIDE_TRIES: i32 = 12;
const SHALLOW_TRIES: i32 = 4;
const STRANDED_MOST: usize = 2;
const DRIFTING_MOST: usize = 2;
const SHEET_ROOM_MM: i32 = 2_600;
const JELLY_ROOM_MM: i32 = 500;
const NET_SEARCH_MM: i32 = 9_000;
const NET_SPAN_MM: [i64; 2] = [3_200, 7_500];
const NET_ROOM_MM: i32 = 700;
const NET_TOP_MM: i32 = 1_900;
const NET_FOOT_MM: i32 = 700;
const TRUNK_MOST_MM: i64 = 450;
const HEAD_ROOM_MM: i32 = 3_400;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoftKind {
    Awning,
    Sail,
    Flag,
    Net,
    Stranded,
    Drifting,
}

impl SoftKind {
    pub fn is_jelly(self) -> bool {
        matches!(self, SoftKind::Stranded | SoftKind::Drifting)
    }

    pub fn index(self) -> usize {
        match self {
            SoftKind::Awning => 0,
            SoftKind::Sail => 1,
            SoftKind::Flag => 2,
            SoftKind::Net => 3,
            SoftKind::Stranded => 4,
            SoftKind::Drifting => 5,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Post(usize),
    Tree(BodyKey),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Post {
    pub foot: Spot,
    pub length_mm: i32,
    pub lean_mm: [i32; 2],
    pub radius_mm: i32,
    pub falls: [i32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tie {
    pub corner: usize,
    pub support: Support,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SoftThing {
    pub key: BodyKey,
    pub kind: SoftKind,
    pub root: Spot,
    pub corners: [Spot; CORNERS],
    pub ties: Vec<Tie>,
    pub posts: Vec<Post>,
    pub size_mm: [i32; 2],
    pub dice: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Wait(Vec<Need>),
    Done(Vec<SoftThing>),
}

pub fn soft_key(chunk: ChunkKey, index: usize) -> BodyKey {
    BodyKey(SOFT_TAG << 56 | u64::from(chunk.face) << 48 | (chunk.i as u64 & 0xffff) << 32 | (chunk.j as u64 & 0xffff) << 16 | index as u64)
}

fn dice(seed: u64, chunk: ChunkKey, salt: i32) -> u32 {
    let here = mix3(chunk.i, chunk.j, i32::from(chunk.face)) as i32;
    mix3(here, (seed ^ (seed >> 32)) as i32, salt)
}

fn within(value: i32, [low, high]: [i32; 2]) -> bool {
    (low..=high).contains(&value)
}

fn anchor(chunk: ChunkKey, dice: u32) -> Place {
    let across = |bits: u32| ((bits & 0x7fff) as i32 * CHUNK_MM) >> 15;
    chunk.origin().moved(across(dice), across(dice >> 16))
}

pub fn heading(dice: u32) -> [i32; 2] {
    let [c, s] = [[1024, 0], [946, 392], [724, 724], [392, 946]][(dice & 3) as usize];
    match dice >> 2 & 3 {
        0 => [c, s],
        1 => [-s, c],
        2 => [-c, -s],
        _ => [s, -c],
    }
}

fn turned([c, s]: [i32; 2], [x, z]: [i32; 2]) -> [i32; 2] {
    [(x * c - z * s) / UNIT, (x * s + z * c) / UNIT]
}

fn spread(dice: u32, [low, high]: [i32; 2]) -> i32 {
    low + (dice & 0xff) as i32 * (high - low) / 255
}

fn is_level(ground: &dyn Ground, at: Place, reach_mm: i32) -> bool {
    let heights = [[-1, -1], [1, -1], [-1, 1], [1, 1], [0, 0]].map(|[du, dv]| ground.height_mm(at.moved(du * reach_mm, dv * reach_mm)));
    let (low, high) = (heights.iter().min().copied().unwrap_or(0), heights.iter().max().copied().unwrap_or(0));
    low > i32::MIN / 2 && high - low <= LEVEL_ENOUGH_MM
}

fn reach_mm(shape: &Shape, with_leaves: bool) -> i64 {
    shape
        .triangles
        .iter()
        .filter(|triangle| with_leaves || !triangle.leaf)
        .filter(|triangle| triangle.corners.iter().any(|corner| corner[1] < HEAD_ROOM_MM))
        .flat_map(|triangle| triangle.corners)
        .map(|[x, _, z]| i64::from(x) * i64::from(x) + i64::from(z) * i64::from(z))
        .max()
        .unwrap_or(0)
        .isqrt()
}

fn is_clear(stand: &dyn Stand, at: Place, room_mm: i32, with_leaves: bool, except: &[BodyKey]) -> bool {
    stand.near(at, room_mm + 1_000).into_iter().filter(|body| !except.contains(body)).all(|body| {
        stand.shape(body).is_some_and(|shape| {
            let apart = i64::from(room_mm) + reach_mm(&shape, with_leaves);
            shape.root.place.distance2(&at) > apart * apart
        })
    })
}

fn on_ground(ground: &dyn Ground, place: Place) -> Spot {
    Spot { place, height_mm: ground.height_mm(place) }
}

fn lifted(spot: Spot, by_mm: i32) -> Spot {
    Spot { height_mm: spot.height_mm + by_mm, ..spot }
}

pub fn sheet_point(corners: &[Spot; CORNERS], across: i32, down: i32, parts: i32) -> Spot {
    let blend = |of: fn(&Spot) -> i32| {
        let row = |a: usize, b: usize| i64::from(of(&corners[a])) * i64::from(parts - across) + i64::from(of(&corners[b])) * i64::from(across);
        let parts = i64::from(parts);
        ((row(0, 1) * (parts - i64::from(down)) + row(2, 3) * i64::from(down)).div_euclid(parts * parts)) as i32
    };
    Spot { place: Place { face: corners[0].place.face, u: blend(|spot| spot.place.u), v: blend(|spot| spot.place.v) }, height_mm: blend(|spot| spot.height_mm) }
}

pub fn hangs_free(ground: &dyn Ground, corners: &[Spot; CORNERS]) -> bool {
    (0..=4).all(|down| {
        (0..=4).all(|across| {
            let at = sheet_point(corners, across, down, 4);
            let floor = ground.height_mm(at.place);
            floor > i32::MIN / 2 && at.height_mm - floor >= SHEET_CLEAR_MM
        })
    })
}

fn post(ground: &dyn Ground, at: Place, stands_mm: i32, dice: u32) -> Post {
    Post {
        foot: on_ground(ground, at),
        length_mm: stands_mm,
        lean_mm: [spread(dice, [-90, 90]), spread(dice >> 8, [-90, 90])],
        radius_mm: spread(dice >> 16, [45, 65]),
        falls: heading(dice >> 24),
    }
}

pub fn top_of(post: &Post) -> Spot {
    Spot { place: post.foot.place.moved(post.lean_mm[0], post.lean_mm[1]), height_mm: post.foot.height_mm + post.length_mm - 60 }
}

fn apart_mm(a: Spot, b: Spot) -> i32 {
    let rise = i64::from(a.height_mm) - i64::from(b.height_mm);
    (a.place.distance2(&b.place) + rise * rise).isqrt() as i32
}

pub(super) fn cloth(ground: &dyn Ground, key: BodyKey, at: Place, dice: u32) -> Option<SoftThing> {
    let turn = heading(dice >> 4);
    let more = mix3(dice as i32, key.0 as i32, 5);
    let stand = |x: i32, z: i32, stands_mm: i32, n: u32| {
        let [du, dv] = turned(turn, [x, z]);
        post(ground, at.moved(du, dv), stands_mm, mix3(more as i32, n as i32, 7))
    };
    let root = on_ground(ground, at);
    let (kind, posts, corners, held, size_mm) = match dice % 5 {
        0 | 1 => {
            let posts = vec![stand(-1_350, -1_050, 1_950, 0), stand(1_350, -1_050, 1_950, 1), stand(-1_350, 1_050, 2_450, 2), stand(1_350, 1_050, 2_450, 3)];
            let corners = [0, 1, 2, 3].map(|n| top_of(&posts[n]));
            let size = [apart_mm(corners[0], corners[1]).max(apart_mm(corners[2], corners[3])) * 103 / 100, apart_mm(corners[0], corners[2]).max(apart_mm(corners[1], corners[3])) * 103 / 100];
            (SoftKind::Awning, posts, corners, vec![0, 1, 2, 3], size)
        }
        2 | 3 => {
            let posts = vec![stand(-1_250, 0, 2_800, 0), stand(1_250, 0, 2_700, 1)];
            let (left, right) = (top_of(&posts[0]), top_of(&posts[1]));
            let corners = [left, right, lifted(left, -2_000), lifted(right, -1_900)];
            (SoftKind::Sail, posts, corners, vec![0, 1], [apart_mm(left, right) * 102 / 100, 2_000])
        }
        _ => {
            let posts = vec![stand(0, 0, 3_300, 0)];
            let hoist = top_of(&posts[0]);
            let [du, dv] = turned(turn, [1_500, 0]);
            let fly = Spot { place: hoist.place.moved(du, dv), ..hoist };
            let corners = [hoist, fly, lifted(hoist, -950), lifted(fly, -950)];
            (SoftKind::Flag, posts, corners, vec![0, 2], [1_500, 950])
        }
    };
    let ties = held.into_iter().map(|corner| Tie { corner, support: Support::Post(if kind == SoftKind::Flag { 0 } else { corner }) }).collect();
    hangs_free(ground, &corners).then_some(SoftThing { key, kind, root, corners, ties, posts, size_mm, dice })
}

pub fn trunk_at(shape: &Shape, height_mm: i32) -> Option<([i32; 2], i32)> {
    let mut points: Vec<[i64; 2]> = Vec::new();
    for triangle in shape.triangles.iter().filter(|triangle| !triangle.leaf) {
        for [a, b] in [[0, 1], [1, 2], [2, 0]] {
            let ([ax, ay, az], [bx, by, bz]) = (triangle.corners[a].map(i64::from), triangle.corners[b].map(i64::from));
            let height = i64::from(height_mm);
            if (ay < height) != (by < height) {
                points.push([ax + (bx - ax) * (height - ay) / (by - ay), az + (bz - az) * (height - ay) / (by - ay)]);
            }
        }
    }
    if points.is_empty() {
        return None;
    }
    let count = points.len() as i64;
    let middle = [0, 1].map(|k| points.iter().map(|point| point[k]).sum::<i64>() / count);
    let radius = points.iter().map(|point| [0, 1].map(|k| (point[k] - middle[k]).pow(2)).iter().sum::<i64>().isqrt()).sum::<i64>() / count;
    (radius <= TRUNK_MOST_MM).then_some((middle.map(|c| c as i32), radius as i32))
}

pub(super) fn net(ground: &dyn Ground, stand: &dyn Stand, key: BodyKey, at: Place, dice: u32) -> Option<SoftThing> {
    let mut trees: Vec<(BodyKey, Shape)> =
        stand.near(at, NET_SEARCH_MM).into_iter().filter(|body| body.0 >> 56 == TREE_TAG).filter_map(|body| Some((body, stand.shape(body)?))).collect();
    trees.retain(|(_, shape)| shape.root.place.distance2(&at) <= i64::from(NET_SEARCH_MM).pow(2));
    trees.sort_by_key(|(body, _)| *body);
    for (n, (first, a)) in trees.iter().enumerate() {
        for (second, b) in &trees[n + 1..] {
            let span = a.root.place.distance2(&b.root.place).isqrt();
            if !(NET_SPAN_MM[0]..=NET_SPAN_MM[1]).contains(&span) || (a.root.height_mm - b.root.height_mm).abs() > LEVEL_ENOUGH_MM {
                continue;
            }
            let hung = |shape: &Shape, other: &Shape, height_mm: i32| {
                let ([x, z], radius) = trunk_at(shape, height_mm)?;
                let toward = [i64::from(other.root.place.u - shape.root.place.u), i64::from(other.root.place.v - shape.root.place.v)];
                let [du, dv] = toward.map(|c| (c * i64::from(radius) / span) as i32);
                Some(Spot { place: shape.root.place.moved(x + du, z + dv), height_mm: shape.root.height_mm + height_mm })
            };
            let found = [hung(a, b, NET_TOP_MM), hung(b, a, NET_TOP_MM), hung(a, b, NET_FOOT_MM), hung(b, a, NET_FOOT_MM)];
            let [Some(p), Some(q), Some(r), Some(s)] = found else { continue };
            let corners = [p, q, r, s];
            let between = [1, 2, 3].map(|part| sheet_point(&corners, part, 2, 4).place);
            if !hangs_free(ground, &corners) || !between.iter().all(|place| is_clear(stand, *place, NET_ROOM_MM, false, &[*first, *second])) {
                continue;
            }
            let ties = [(0, *first), (1, *second), (2, *first), (3, *second)].map(|(corner, tree)| Tie { corner, support: Support::Tree(tree) }).to_vec();
            let middle = sheet_point(&corners, 2, 2, 4).place;
            let size_mm = [apart_mm(p, q).max(apart_mm(r, s)) * 110 / 100, (NET_TOP_MM - NET_FOOT_MM) * 104 / 100];
            return Some(SoftThing { key, kind: SoftKind::Net, root: on_ground(ground, middle), corners, ties, posts: Vec::new(), size_mm, dice });
        }
    }
    None
}

pub(super) fn jelly(kind: SoftKind, key: BodyKey, root: Spot, dice: u32) -> SoftThing {
    let radius = spread(dice >> 3, [130, 240]);
    let arms = if kind == SoftKind::Drifting { radius * 3 } else { radius * 9 / 10 };
    SoftThing { key, kind, root, corners: [root; CORNERS], ties: Vec::new(), posts: Vec::new(), size_mm: [radius, arms], dice }
}

pub fn decide(seed: u64, chunk: ChunkKey, ground: &dyn Ground, stand: &dyn Stand) -> Verdict {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    let mut known = |need: Need| {
        let ready = stand.has(need);
        if !ready {
            missing.push(need);
        }
        ready
    };

    if dice(seed, chunk, 11).is_multiple_of(4) {
        for turn in 0..LAND_TRIES {
            let roll = dice(seed, chunk, 100 + turn);
            let at = anchor(chunk, roll);
            if !within(ground.height_mm(at), LAND_BAND_MM) || !is_level(ground, at, 1_500) {
                continue;
            }
            if !known(Need::Around(at, SHEET_ROOM_MM + 1_000)) {
                break;
            }
            if !is_clear(stand, at, SHEET_ROOM_MM, true, &[]) {
                continue;
            }
            if let Some(thing) = cloth(ground, soft_key(chunk, 0), at, mix3(roll as i32, turn, 13)) {
                found.push(thing);
                break;
            }
        }
    }

    if dice(seed, chunk, 12).is_multiple_of(3) {
        for turn in 0..NET_TRIES {
            let roll = dice(seed, chunk, 200 + turn);
            let at = anchor(chunk, roll);
            if !within(ground.height_mm(at), NET_BAND_MM) {
                continue;
            }
            if !known(Need::Around(at, NET_SEARCH_MM + 2_000)) {
                break;
            }
            if let Some(thing) = net(ground, stand, soft_key(chunk, 1), at, roll) {
                if found.iter().all(|other: &SoftThing| other.root.place.distance2(&thing.root.place) > 8_000 * 8_000) {
                    found.push(thing);
                }
                break;
            }
        }
    }

    for (salt, tries, most, band, kind, first) in
        [(14, TIDE_TRIES, STRANDED_MOST, TIDE_BAND_MM, SoftKind::Stranded, 2), (15, SHALLOW_TRIES, DRIFTING_MOST, SHALLOW_BAND_MM, SoftKind::Drifting, 2 + STRANDED_MOST)]
    {
        if !dice(seed, chunk, salt).is_multiple_of(2) {
            continue;
        }
        let mut placed: Vec<SoftThing> = Vec::new();
        for turn in 0..tries {
            let roll = dice(seed, chunk, salt * 100 + turn);
            let root = on_ground(ground, anchor(chunk, roll));
            if !within(root.height_mm, band) {
                continue;
            }
            if !known(Need::Around(root.place, JELLY_ROOM_MM + 1_000)) {
                break;
            }
            if !is_clear(stand, root.place, JELLY_ROOM_MM, false, &[]) || placed.iter().any(|other| other.root.place.distance2(&root.place) < 1_500 * 1_500) {
                continue;
            }
            placed.push(jelly(kind, soft_key(chunk, first + placed.len()), root, mix3(roll as i32, turn, 17)));
            if placed.len() == most {
                break;
            }
        }
        found.append(&mut placed);
    }

    if missing.is_empty() { Verdict::Done(found) } else { Verdict::Wait(missing) }
}
