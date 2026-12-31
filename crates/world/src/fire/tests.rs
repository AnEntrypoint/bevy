use super::*;
use crate::breakage::fixed::{QUARTER, TURN};
use crate::breakage::section;
use crate::breakage::tests::{fallen_moved, shape, tube};
use crate::material::{GRANITE, PALM, PINE};
use crate::place::BodyKey;

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Work {
    pairs: usize,
    gaps: usize,
}

impl Work {
    pub(super) fn pair(&mut self) {
        self.pairs += 1;
    }

    pub(super) fn gap(&mut self) {
        self.gaps += 1;
    }
}

fn calm() -> WindQ {
    WindQ { x: 0, z: 0, speed: 0 }
}

fn spot(u: i32, height_mm: i32, v: i32) -> Spot {
    let mut spot = Spot { height_mm, ..Spot::default() };
    spot.place = spot.place.moved(u, v);
    spot
}

fn lit(body: &Shape, at: Spot, radius_mm: i32, wind: WindQ, steps: usize) -> Burn {
    let mut fire = Burn::new(body);
    assert!(fire.heat(body, at, radius_mm, TORCH_HEAT) > 0);
    for _ in 0..steps {
        fire.step(body.material, wind);
    }
    fire
}

fn charred_levels(fire: &Burn) -> Vec<usize> {
    (0..NY).filter(|&j| (0..FIRE_CELLS).any(|at| parts(at)[1] == j && fire.burnt[at] > 0)).collect()
}

fn mean_burning_u(body: &Shape, wind: WindQ) -> i64 {
    let fire = lit(body, spot(0, 300, 900), 500, wind, 60);
    let mut out = Vec::new();
    fire.emitters(body, &mut out);
    let power: i64 = out.iter().map(|e| i64::from(e.power)).sum();
    assert!(power > 0);
    out.iter().map(|e| i64::from(e.at.place.u) * i64::from(e.power)).sum::<i64>() / power
}

#[test]
fn fire_climbs_faster_than_it_descends() {
    let body = shape(PINE, tube(150, 6000, 24, 20));
    let start = charred_levels(&lit(&body, spot(0, 3000, 0), 400, calm(), 12));
    let later = charred_levels(&lit(&body, spot(0, 3000, 0), 400, calm(), 90));
    let climbed = later.last().unwrap() - start.last().unwrap();
    let sank = start[0] - later[0];
    assert!(climbed >= 4 && climbed > 2 * sank, "climbed {climbed}, sank {sank}");
}

#[test]
fn fire_leans_with_the_wind_whichever_way_the_body_faces() {
    for yaw_q16 in [0, QUARTER, TURN / 2] {
        let mut body = shape(PINE, tube(900, 3000, 40, 20));
        body.yaw_q16 = yaw_q16;
        let east = mean_burning_u(&body, WindQ { x: 1024, z: 0, speed: 800 });
        let west = mean_burning_u(&body, WindQ { x: -1024, z: 0, speed: 800 });
        assert!(east > 30 && west < -30, "yaw {yaw_q16}: {east} and {west}");
    }
}

#[test]
fn fire_burns_out_and_leaves_char() {
    let body = shape(PINE, tube(150, 6000, 24, 20));
    let fire = lit(&body, spot(0, 500, 150), 600, calm(), 600);
    assert!(fire.burnt_out() && fire.burning() == 0);
    assert!(fire.char_at([60, 5000, 137]) > 80);
    assert_eq!(fire.char_at([0, 90_000, 0]), 0);
}

#[test]
fn water_stops_a_young_fire() {
    let body = shape(PINE, tube(150, 6000, 24, 20));
    let mut fire = lit(&body, spot(0, 500, 150), 600, calm(), 6);
    assert!(fire.burning() > 0);
    assert!(fire.wet(&body, spot(0, 500, 0), 2500) > 0);
    for _ in 0..40 {
        fire.step(body.material, calm());
    }
    assert_eq!(fire.burning(), 0);
    assert!(charred_levels(&fire).len() < 8);
}

#[test]
fn rock_and_a_torch_out_of_reach_do_not_light() {
    let rock = shape(GRANITE, tube(900, 1500, 24, 8));
    assert_eq!(Burn::new(&rock).heat(&rock, spot(0, 500, 900), 600, TORCH_HEAT), 0);
    let tree = shape(PALM, tube(150, 6000, 24, 20));
    assert_eq!(Burn::new(&tree).heat(&tree, spot(4000, 500, 0), 600, TORCH_HEAT), 0);
}

#[test]
fn burning_neighbours_dry_and_light_a_tree() {
    let tree = shape(PINE, tube(150, 6000, 24, 20));
    let mut fire = Burn::new(&tree);
    let from = Radiation { centre: spot(-600, 1500, 0), radius_mm: 1300, heat: 13 };
    let mut peak = 0;
    for _ in 0..400 {
        for _ in 0..5 {
            fire.radiate(&tree, None, from);
        }
        peak = peak.max(fire.step(tree.material, calm()));
    }
    assert!(peak > 10, "{peak} cells");
}

#[test]
fn the_same_fire_repeats_in_any_triangle_order_and_round_trips() {
    let body = shape(PALM, tube(150, 6000, 24, 20));
    let mut turned: Vec<Triangle> = body.triangles.iter().rev().copied().collect();
    for t in &mut turned {
        t.corners.rotate_left(1);
    }
    let wind = WindQ { x: 850, z: 573, speed: 600 };
    let fire = lit(&body, spot(0, 500, 150), 600, wind, 70);
    assert_eq!(fire, lit(&shape(PALM, turned), spot(0, 500, 150), 600, wind, 70));
    let mut bytes = Vec::new();
    fire.encode(&mut bytes);
    assert!(bytes.len() < 4096, "{} bytes", bytes.len());
    let mut input = bytes.as_slice();
    let mut back = Burn::decode(&mut input).unwrap();
    assert!(input.is_empty());
    assert_eq!(back, fire);
    let mut on = fire.clone();
    assert_eq!(back.step(PALM, wind), on.step(PALM, wind));
    assert_eq!(back, on);
    for length in (0..bytes.len()).step_by(19) {
        assert_eq!(Burn::decode(&mut &bytes[..length]), None);
    }
}

#[test]
fn flames_follow_a_trunk_that_has_fallen() {
    let body = shape(PALM, tube(150, 6000, 24, 20));
    let mut broken = Broken::new(BodyKey(7), PALM);
    let split = (0..40)
        .find_map(|n| broken.strike(&body, None, [0, 1000, -150], [0, 0, 127], 60, n, calm()).and_then(|b| b.split))
        .unwrap();
    let mut fire = Burn::new(&body);
    fire.heat(&body, spot(0, 5000, 0), 600, TORCH_HEAT);
    for _ in 0..8 {
        fire.step(PALM, calm());
    }
    let highest = |stance: Option<Stance>| {
        let mut out = Vec::new();
        fire.emitters_on(&body, stance, &mut out);
        out.iter().map(|e| e.at.height_mm).max().unwrap()
    };
    assert!(highest(None) > 4000);
    assert!(highest(Some(Stance { broken: &broken, tick: split.tick + 400 })) < 1200);
}

const PALM_ROWS: [[i32; 2]; 17] = [
    [-30, 56],
    [0, 51],
    [18, 41],
    [43, 32],
    [80, 27],
    [145, 24],
    [230, 22],
    [320, 21],
    [420, 20],
    [515, 19],
    [610, 18],
    [700, 18],
    [790, 18],
    [870, 17],
    [930, 17],
    [986, 28],
    [1010, 12],
];
const PALM_SCALE: f64 = 8.5;
const STUMP_WIND: WindQ = WindQ { x: -894, z: -499, speed: 538 };
const TORCH_STEPS: usize = 16;
const SECONDS_40: usize = 213;

fn leaning_palm(yaw: f64) -> Shape {
    use std::f64::consts::{PI, TAU};
    let (sin, cos) = (libm::sin(yaw), libm::cos(yaw));
    let turned = |[x, y, z]: [f64; 3]| [x * cos + z * sin, y, z * cos - x * sin].map(|c| (c * PALM_SCALE).round() as i32);
    let stem = |y: f64| {
        let (along, weave) = (y + 0.48 * y * (1.0 - y), 0.057 * libm::sin(PI * y) * (1.1 - y));
        [290.0 * along + 1000.0 * weave, 60.0 * along + 530.0 * weave]
    };
    let ring = |[y, radius]: [i32; 2]| {
        let [x, z] = stem(f64::from(y) / 1000.0);
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9].map(|k| {
            let turn = f64::from(k) / 10.0 * TAU;
            turned([x + libm::cos(turn) * f64::from(radius), f64::from(y), z + libm::sin(turn) * f64::from(radius)])
        })
    };
    let mut triangles = Vec::new();
    for rows in PALM_ROWS.windows(2) {
        let (low, high) = (ring(rows[0]), ring(rows[1]));
        for k in 0..10 {
            let next = (k + 1) % 10;
            triangles.push(Triangle { corners: [low[k], low[next], high[next]], leaf: false });
            triangles.push(Triangle { corners: [low[k], high[next], high[k]], leaf: false });
        }
    }
    let [x, z] = stem(1.0);
    for k in 0..12 {
        let turn = f64::from(k) / 12.0 * TAU;
        let at = |turn: f64, out: f64, y: f64| turned([x + libm::cos(turn) * out, y, z + libm::sin(turn) * out]);
        let (rib, side) = (at(turn, 320.0, 1080.0), at(turn + 0.3, 300.0, 1030.0));
        triangles.push(Triangle { corners: [at(turn, 0.0, 1000.0), rib, side], leaf: true });
        triangles.push(Triangle { corners: [rib, side, at(turn, 460.0, 860.0)], leaf: true });
    }
    shape(PALM, triangles)
}

fn felled_palm(body: &Shape) -> (Broken, u64) {
    felled_palm_at(body, 1100)
}

fn felled_palm_at(body: &Shape, height: i32) -> (Broken, u64) {
    let cut = section(&body.triangles, height, None).unwrap();
    let mut broken = Broken::new(BodyKey(7), PALM);
    let bark = [cut.centre[0], height, cut.centre[1] - cut.radius];
    let split = (0..60).find_map(|n| broken.strike(body, None, bark, [0, 0, 127], 60, n * 7, calm()).and_then(|blow| blow.split)).expect("sixty blows fell a palm");
    (broken, split.tick + 400)
}

#[test]
fn a_torch_held_to_the_stump_of_a_felled_palm_sets_it_burning_and_chars_the_bole() {
    let mut brief = 0;
    for turn in 0..5 {
        let body = leaning_palm(0.2 + 0.7 * f64::from(turn));
        let (broken, tick) = felled_palm(&body);
        let stance = Some(Stance { broken: &broken, tick });
        let fresh = Burn::new(&body);
        let stands = |at: usize| broken.pieces()[broken.piece_at(fresh.point(at))].fall.is_none();
        for (height, side) in [1050, 900].into_iter().flat_map(|height| (0..4).map(move |side| (height, side))) {
            let bole = section(&body.triangles, height, None).unwrap();
            let [du, dv] = [[1, 0], [0, 1], [-1, 0], [0, -1]][side].map(|part| part * bole.radius);
            let torch = spot(bole.centre[0] + du, height, bole.centre[1] + dv);

            let nearest = fresh.within(&body, stance, torch, 350, true);
            let mut before = fresh.clone();
            let mut fire = fresh.clone();
            let mut lasted = (0, 0);
            for step in 0..TORCH_STEPS + SECONDS_40 {
                if step < TORCH_STEPS && step % 2 == 0 {
                    assert!(fire.heat_on(&body, stance, torch, 350, 1530) > 1, "turn {turn}, height {height}, side {side}: the torch warms one cell");
                    for &at in &nearest {
                        (before.heat[at], before.wet[at]) = (HEAT_MAX, 0);
                    }
                }
                if before.step_on(PALM, STUMP_WIND, stance) > 0 {
                    lasted.0 = step;
                }
                if fire.step_on(PALM, STUMP_WIND, stance) > 0 {
                    lasted.1 = step;
                }
            }
            brief += usize::from(lasted.0 < TORCH_STEPS + 64);
            assert_eq!(lasted.1, TORCH_STEPS + SECONDS_40 - 1, "turn {turn}, height {height}, side {side}: the stump went out");
            let inner = (0..FIRE_CELLS).filter(|&at| matches!(parts(at), [3 | 4, _, 3 | 4]) && stands(at));
            let char = inner.map(|at| fire.burnt[at]).max().unwrap();
            assert!(char > 200, "turn {turn}, height {height}, side {side}: the bole is charred {char} of 255");
        }
    }
    assert!(brief > 0, "no torch spot shows the fault: the cell nearest to the torch never burnt out within twelve seconds");
}

#[test]
fn a_torch_warms_no_wood_of_a_piece_that_lies_elsewhere() {
    let body = leaning_palm(0.2);
    let (broken, tick) = felled_palm(&body);
    let bole = section(&body.triangles, 900, None).unwrap();
    let torch = spot(bole.centre[0], 900, bole.centre[1] - bole.radius);
    let mut fire = Burn::new(&body);
    fire.heat_on(&body, Some(Stance { broken: &broken, tick }), torch, 350, TORCH_HEAT);
    let poses = broken.poses(tick);
    let c = to_local(&body, torch).unwrap();
    for at in (0..FIRE_CELLS).filter(|&at| fire.heat[at] > 0) {
        let p = fire.point(at);
        let piece = broken.piece_at(p);
        let away = |k: usize| f64::from(poses[piece].apply(p)[k] - c[k]);
        let far = libm::sqrt((0..3).map(|k| away(k) * away(k)).sum::<f64>());
        assert!(far < 350.0 + f64::from(fire.dy + fire.reach[0].max(fire.reach[1])) / 2.0, "a cell {far} mm away is warm");
    }
}

fn step_before(fire: &mut Burn, material: u8, wind: WindQ, stance: Option<Stance>) -> u32 {
    fire.burning.fill(false);
    if !fire.warm() {
        return 0;
    }
    let m = material::of(material);
    let [x, z] = unturned(fire.yaw_q16, [wind.x, wind.z]);
    let speed = wind.speed.clamp(0, 1024);
    let poses = stance.map_or_else(|| vec![PieceQ::STILL], |s| s.broken.poses(s.tick));
    let flows: Vec<[i32; 6]> = poses
        .iter()
        .map(|pose| {
            let (up, blown) = (pose.unswung([0, 1024, 0]), pose.unswung([x, 0, z]));
            NEIGHBOURS.map(|(axis, sign)| {
                let mut to = [0; 3];
                to[axis] = sign * 1024;
                let (lift, push) = (along(to, up), along(to, blown) * speed / 1024);
                let rise = if lift > 0 { 64 * lift / 1024 } else { 20 * lift / 1024 };
                let carried = if push > 0 { push / 2 } else { push / 4 };
                40 + rise + carried
            })
        })
        .collect();
    let mut next = fire.heat.clone();
    for at in 0..FIRE_CELLS {
        if fire.heat[at] <= WARM {
            continue;
        }
        let from = parts(at);
        let piece = stance.map_or(0, |s| s.broken.piece_at(fire.point(at)));
        for (n, (axis, sign)) in NEIGHBOURS.into_iter().enumerate() {
            let there = from[axis] as i32 + sign;
            if there < 0 || there >= FIRE_DIMS[axis] as i32 {
                continue;
            }
            let stride = [1, NX, NX * NY][axis];
            let to = if sign > 0 { at + stride } else { at - stride };
            if fire.fuel[to] == 0 && axis != 1 {
                continue;
            }
            let flow = (fire.heat[at] - fire.heat[to]) * flows[piece][n] / 640;
            if flow > 0 {
                next[to] += flow;
                next[at] -= flow >> 1;
            }
        }
    }
    for at in 0..FIRE_CELLS {
        let mut h = next[at];
        if fire.wet[at] > 0 && h > DRYING {
            let dry = fire.wet[at].min(1 + ((h - DRYING) >> 5));
            fire.wet[at] -= dry;
            h -= dry * 7;
        }
        let leaf = fire.leaf[at];
        let (lights, most, warmth) =
            if leaf { (m.ignition - 140, LEAF_RATE, 48) } else { (m.ignition, 3 + (m.flammability >> 6), 66) };
        if fire.wet[at] <= 0 && fire.fuel[at] > 0 && h >= lights {
            let rate = fire.fuel[at].min(most);
            let soot = if leaf { rate * 4 } else { (rate >> 1) + 2 };
            fire.fuel[at] -= rate;
            fire.burnt[at] = (fire.burnt[at] + soot).min(255);
            h += rate * warmth * (128 + m.flammability) / 256;
            fire.burning[at] = true;
        }
        fire.heat[at] = (h - (h >> 4) - 3).clamp(0, HEAT_MAX);
    }
    fire.burning()
}

fn emitters_before(fire: &Burn, shape: &Shape, stance: Option<Stance>, out: &mut Vec<Emitter>) {
    if !fire.burning.contains(&true) {
        return;
    }
    let points = fire.points(stance);
    for block in 0..FIRE_CELLS / 8 {
        let base = [block % (NX / 2) * 2, block / (NX / 2) % (NY / 2) * 2, block / (NX * NY / 4) * 2];
        let (mut power, mut leafy, mut sum) = (0_i64, 0_i64, [0_i64; 3]);
        for n in 0..8 {
            let at = base[0] + (n & 1) + NX * (base[1] + (n >> 1 & 1) + NY * (base[2] + (n >> 2 & 1)));
            let p = fire.power(at);
            power += p;
            leafy += if fire.leaf[at] { p } else { 0 };
            for (total, v) in sum.iter_mut().zip(points[at]) {
                *total += i64::from(v) * p;
            }
        }
        if power == 0 {
            continue;
        }
        out.push(Emitter {
            at: to_spot(shape, sum.map(|v| div_round(v, power) as i32)),
            radius_mm: (130 + (power * 1_000_000).isqrt() / 170).min(550) as i32,
            power: (power * 1024 / 600).min(1024) as i32,
            leaf: (leafy * 1024 / power) as i32,
        });
    }
}

const PAIRS_PER_PLACE: usize = 8;

fn places_before(fire: &Burn) -> usize {
    FIRE_CELLS + fire.heat.iter().filter(|&&heat| heat > WARM).count()
}

fn places_of(standing: &Standing) -> usize {
    let work = standing.work;
    standing.cells.iter().flatten().count() + work.gaps + work.pairs.div_ceil(PAIRS_PER_PLACE)
}

struct Beside<'a> {
    body: &'a Shape,
    stance: Stance<'a>,
    fallen: usize,
    pose: PieceQ,
    hearths: [[i32; 3]; 2],
}

impl<'a> Beside<'a> {
    fn new(body: &'a Shape, stance: Stance<'a>, gap_mm: i32, trunk_mm: i32) -> Beside<'a> {
        let [stump, trunk] = [900, trunk_mm].map(|height| section(&body.triangles, height, None).unwrap());
        let lies = [stump.centre[0] + stump.radius + gap_mm + trunk.radius, 600, stump.centre[1]];
        let pivot = [trunk.centre[0], trunk_mm, trunk.centre[1]];
        let shift = [0, 1, 2].map(|k| lies[k] - pivot[k]);
        Beside {
            body,
            stance,
            fallen: stance.broken.pieces().iter().position(|piece| piece.fall.is_some()).unwrap(),
            pose: PieceQ { pivot, towards: [0, 1 << 14], angle_q16: QUARTER, shift, moving: false },
            hearths: [[stump.centre[0], 900, stump.centre[1]], lies],
        }
    }

    fn standing(&self) -> Standing<'a> {
        let mut standing = Standing::new(Some(self.stance));
        standing.poses[self.fallen] = self.pose;
        standing
    }

    fn cells_of(&self, fire: &Burn, is_fallen: bool) -> Vec<usize> {
        (0..FIRE_CELLS).filter(|&at| (self.stance.broken.piece_at(fire.point(at)) == self.fallen) == is_fallen).collect()
    }

    fn feed(&self, fire: &mut Burn, is_fallen: bool) {
        let mut standing = self.standing();
        let hearth = self.hearths[usize::from(is_fallen)];
        let near = |p: [i32; 3]| square(apart(p, hearth)) < 600 * 600;
        let fed: Vec<usize> = self.cells_of(fire, is_fallen).into_iter().filter(|&at| fire.fuel[at] > 0 && near(standing.at(fire, at).point)).collect();
        assert!(!fed.is_empty(), "no wood by the hearth");
        for at in fed {
            (fire.heat[at], fire.wet[at]) = (HEAT_MAX, 0);
        }
    }

    fn hottest(&self, fire: &Burn, is_fallen: bool) -> i32 {
        self.cells_of(fire, is_fallen).into_iter().map(|at| fire.heat[at]).max().unwrap()
    }

    fn steps_to_light(&self, is_from_fallen: bool, wind: WindQ) -> Option<usize> {
        let mut fire = Burn::new(self.body);
        let others = self.cells_of(&fire, !is_from_fallen);
        (0..TORCH_STEPS + SECONDS_40).find(|&step| {
            if step < TORCH_STEPS && step % 2 == 0 {
                self.feed(&mut fire, is_from_fallen);
            }
            fire.step_standing(PALM, wind, &mut self.standing());
            others.iter().any(|&at| fire.burning[at])
        })
    }
}

fn blowing(x: i32, z: i32, speed: i32) -> WindQ {
    WindQ { x, z, speed }
}

#[test]
fn a_burning_stump_leaves_a_trunk_three_metres_away_cold_and_the_reverse() {
    for turn in 0..5 {
        let body = leaning_palm(0.2 + 0.7 * f64::from(turn));
        let (broken, tick) = felled_palm(&body);
        let stance = Stance { broken: &broken, tick };
        let beside = Beside::new(&body, stance, 3000, 1500);
        for is_from_fallen in [false, true] {
            let mut warmed = 0;
            for wind in [calm(), STUMP_WIND, blowing(894, 499, 1024)] {
                let mut fire = Burn::new(&body);
                let mut before = fire.clone();
                for step in 0..TORCH_STEPS + SECONDS_40 {
                    if step < TORCH_STEPS && step % 2 == 0 {
                        beside.feed(&mut fire, is_from_fallen);
                        beside.feed(&mut before, is_from_fallen);
                    }
                    let most = places_before(&fire);
                    let mut standing = beside.standing();
                    let burning = fire.step_standing(PALM, wind, &mut standing);
                    assert!(step > 60 || burning > 0, "turn {turn}, fallen {is_from_fallen}, step {step}: the fire went out");
                    fire.emitters_standing(&body, &mut standing, &mut Vec::new());
                    assert_eq!(standing.work.pairs, 0, "wood three metres apart is compared");
                    assert!(places_of(&standing) <= most);
                    assert_eq!(beside.hottest(&fire, !is_from_fallen), 0, "turn {turn}, fallen {is_from_fallen}, step {step}: heat crossed three metres");
                    step_before(&mut before, PALM, wind, Some(stance));
                    warmed = warmed.max(beside.hottest(&before, !is_from_fallen));
                }
            }
            assert!(warmed > 0, "turn {turn}, fallen {is_from_fallen}: the old rule shows no fault here");
        }
    }
}

#[test]
fn a_burning_stump_lights_a_trunk_that_lies_against_it_and_the_reverse() {
    for turn in 0..5 {
        let body = leaning_palm(0.2 + 0.7 * f64::from(turn));
        let (broken, tick) = felled_palm(&body);
        let beside = Beside::new(&body, Stance { broken: &broken, tick }, 0, 3000);
        for is_from_fallen in [false, true] {
            let lit = beside.steps_to_light(is_from_fallen, calm());
            assert!(lit.is_some(), "turn {turn}, fallen {is_from_fallen}: the wood lying against the fire stays unlit");
        }
    }
}

#[test]
fn a_torch_on_the_stump_warms_nothing_of_the_trunk_carried_three_metres_aside() {
    let mut warmed = 0;
    for turn in 0..5 {
        let body = leaning_palm(0.2 + 0.7 * f64::from(turn));
        let (felled, tick) = felled_palm(&body);
        let broken = fallen_moved(&felled, 3000);
        let stance = Some(Stance { broken: &broken, tick });
        let fresh = Burn::new(&body);
        let trunk: Vec<usize> = (0..FIRE_CELLS).filter(|&at| broken.pieces()[broken.piece_at(fresh.point(at))].fall.is_some()).collect();
        for (height, side) in [1050, 900].into_iter().flat_map(|height| (0..4).map(move |side| (height, side))) {
            let bole = section(&body.triangles, height, None).unwrap();
            let [du, dv] = [[1, 0], [0, 1], [-1, 0], [0, -1]][side].map(|part| part * bole.radius);
            let torch = spot(bole.centre[0] + du, height, bole.centre[1] + dv);
            let (mut fire, mut before) = (fresh.clone(), fresh.clone());
            for step in 0..TORCH_STEPS + SECONDS_40 {
                if step < TORCH_STEPS && step % 2 == 0 {
                    fire.heat_on(&body, stance, torch, 350, 1530);
                    before.heat_on(&body, stance, torch, 350, 1530);
                }
                assert!(fire.step_on(PALM, STUMP_WIND, stance) > 0 || step < 2, "turn {turn}, height {height}, side {side}, step {step}: the stump went out");
                step_before(&mut before, PALM, STUMP_WIND, stance);
                assert!(trunk.iter().all(|&at| fire.heat[at] == 0), "turn {turn}, height {height}, side {side}, step {step}: the trunk is warm");
            }
            warmed += usize::from(trunk.iter().any(|&at| before.burnt[at] > 0));
        }
    }
    assert!(warmed > 0, "the old rule burnt no trunk that lay three metres aside");
}

#[test]
fn a_body_in_one_piece_burns_as_before_heat_met_a_cut() {
    let palm = leaning_palm(0.9);
    let mut chipped = Broken::new(BodyKey(7), PALM);
    let bole = section(&palm.triangles, 1100, None).unwrap();
    for n in 0..3 {
        chipped.strike(&palm, None, [bole.centre[0], 1100, bole.centre[1] - bole.radius], [0, 0, 127], 60, n * 7, calm());
    }
    assert_eq!(chipped.pieces().len(), 1);
    let pine = shape(PINE, tube(150, 6000, 24, 20));
    let whole = Some(Stance { broken: &chipped, tick: 100 });
    for (body, stance) in [(&palm, None), (&palm, whole), (&pine, None)] {
        for wind in [calm(), STUMP_WIND, blowing(0, 1024, 1024)] {
            let mut fire = Burn::new(body);
            let bole = section(&body.triangles, 900, None).unwrap();
            assert!(fire.heat_on(body, stance, spot(bole.centre[0], 900, bole.centre[1]), 600, TORCH_HEAT) > 0);
            let mut before = fire.clone();
            for step in 0..400 {
                let most = places_before(&fire);
                let mut standing = Standing::new(stance);
                let burning = fire.step_standing(body.material, wind, &mut standing);
                assert_eq!(burning, step_before(&mut before, body.material, wind, stance), "step {step}");
                assert_eq!(fire, before, "step {step}");
                let (mut flames, mut flames_before) = (Vec::new(), Vec::new());
                fire.emitters_standing(body, &mut standing, &mut flames);
                emitters_before(&before, body, stance, &mut flames_before);
                assert_eq!(flames, flames_before, "step {step}");
                assert!(places_of(&standing) <= most);
            }
            assert!(fire.burnt.iter().any(|&burnt| burnt > 0));
        }
    }
}

#[test]
fn touching_wood_costs_no_more_than_a_step_did_and_two_peers_agree() {
    for turn in 0..5 {
        let body = leaning_palm(0.2 + 0.7 * f64::from(turn));
        let (broken, tick) = felled_palm(&body);
        let beside = Beside::new(&body, Stance { broken: &broken, tick }, 0, 3000);
        for is_all_alight in [false, true] {
            let mut host = Burn::new(&body);
            if is_all_alight {
                for at in (0..FIRE_CELLS).filter(|&at| host.fuel[at] > 0).collect::<Vec<_>>() {
                    (host.heat[at], host.wet[at]) = (HEAT_MAX - at as i32 % 97, 0);
                }
            }
            let mut guest = host.clone();
            for step in 0..TORCH_STEPS + SECONDS_40 {
                if step < TORCH_STEPS && step % 2 == 0 && !is_all_alight {
                    beside.feed(&mut host, false);
                    beside.feed(&mut guest, false);
                }
                if step == 40 {
                    let mut bytes = Vec::new();
                    host.encode(&mut bytes);
                    guest = Burn::decode(&mut bytes.as_slice()).unwrap();
                }
                let most = places_before(&host);
                let mut standing = beside.standing();
                host.step_standing(PALM, STUMP_WIND, &mut standing);
                host.emitters_standing(&body, &mut standing, &mut Vec::new());
                guest.step_standing(PALM, STUMP_WIND, &mut beside.standing());
                assert_eq!(host, guest, "step {step}");
                let cost = places_of(&standing);
                assert!(cost <= most, "turn {turn}, all alight {is_all_alight}, step {step}: {cost} places against {most}, {:?}", standing.work);
            }
        }
    }
}

#[test]
fn no_flame_burns_between_two_pieces() {
    let mut mixed = 0;
    for (turn, height) in (0..5).flat_map(|turn| [1100, 1350].map(|height| (turn, height))) {
        let body = leaning_palm(0.2 + 0.7 * f64::from(turn));
        let (felled, tick) = felled_palm_at(&body, height);
        let broken = fallen_moved(&felled, 3000);
        let stance = Stance { broken: &broken, tick };
        let mut fire = Burn::new(&body);
        for at in (0..FIRE_CELLS).filter(|&at| fire.fuel[at] > 0).collect::<Vec<_>>() {
            (fire.heat[at], fire.wet[at]) = (HEAT_MAX, 0);
        }
        assert!(fire.step_on(PALM, calm(), Some(stance)) > 100);
        let flames = |of: fn(&Burn, &Shape, Option<Stance>, &mut Vec<Emitter>)| {
            let mut whole = Vec::new();
            of(&fire, &body, Some(stance), &mut whole);
            let mut apart = Vec::new();
            for piece in 0..broken.pieces().len() {
                let mut alone = fire.clone();
                for at in (0..FIRE_CELLS).filter(|&at| broken.piece_at(fire.point(at)) != piece) {
                    alone.burning[at] = false;
                }
                of(&alone, &body, Some(stance), &mut apart);
            }
            for flames in [&mut whole, &mut apart] {
                flames.sort_by_key(|flame| (flame.at.height_mm, flame.at.place.u, flame.at.place.v, flame.power, flame.leaf));
            }
            (whole, apart)
        };
        let (whole, apart) = flames(Burn::emitters_on);
        assert_eq!(whole, apart, "turn {turn}, cut at {height} mm");
        let (whole, apart) = flames(emitters_before);
        mixed += usize::from(whole != apart);
    }
    assert!(mixed > 0, "the old flames show no fault");
}
