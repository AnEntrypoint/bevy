use super::*;
use crate::breakage::fixed::{QUARTER, TURN};
use crate::breakage::section;
use crate::breakage::tests::{shape, tube};
use crate::material::{GRANITE, PALM, PINE};
use crate::place::BodyKey;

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
    let cut = section(&body.triangles, 1100, None).unwrap();
    let mut broken = Broken::new(BodyKey(7), PALM);
    let bark = [cut.centre[0], 1100, cut.centre[1] - cut.radius];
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
