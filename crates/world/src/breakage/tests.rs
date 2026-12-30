#[allow(dead_code)]
mod before;

use super::*;
use crate::fire::{STEP_TICKS, TORCH_HEAT};
use crate::hash;
use crate::material::{DRIFTWOOD, GLASS, GRANITE, HARDWOOD, PALM, PINE};
use crate::place::{Place, Spot};

pub(crate) fn ring_point(radius: i32, part: usize, whole: usize) -> [i32; 2] {
    let angle = part as f64 / whole as f64 * std::f64::consts::TAU;
    [(f64::from(radius) * libm::cos(angle)).round() as i32, (f64::from(radius) * libm::sin(angle)).round() as i32]
}

pub(crate) fn shape(material: u8, triangles: Vec<Triangle>) -> Shape {
    Shape { material, root: Spot::default(), yaw_q16: 0, triangles: triangles.into() }
}

pub(crate) fn fallen_moved(broken: &Broken, aside_mm: i32) -> Broken {
    let mut moved = broken.clone();
    for fall in moved.pieces.iter_mut().filter_map(|piece| piece.fall.as_mut()) {
        assert!(fall.settle.is_none(), "a settled piece keeps its own place");
        let [x, z] = fall.towards;
        fall.shift = [fall.shift[0] - z * aside_mm / (1 << 14), fall.shift[1] + x * aside_mm / (1 << 14)];
    }
    moved
}

fn quad(out: &mut Vec<Triangle>, [a, b, c, d]: [[i32; 3]; 4]) {
    out.push(Triangle { corners: [a, b, c], leaf: false });
    out.push(Triangle { corners: [a, c, d], leaf: false });
}

pub(crate) fn tube(radius: i32, height: i32, around: usize, rows: i32) -> Vec<Triangle> {
    let mut out = Vec::new();
    let at = |i: usize, y: i32| {
        let [x, z] = ring_point(radius, i % around, around);
        [x, y, z]
    };
    for j in 0..rows {
        let (low, high) = (j * height / rows, (j + 1) * height / rows);
        for i in 0..around {
            quad(&mut out, [at(i, low), at(i + 1, low), at(i + 1, high), at(i, high)]);
        }
    }
    out
}

fn ball(radius: i32) -> Vec<Triangle> {
    let n = 20;
    let mut out = Vec::new();
    let at = |i: usize, j: usize| {
        let angle = j as f64 / n as f64 * std::f64::consts::PI;
        let [x, z] = ring_point((f64::from(radius) * libm::sin(angle)).round() as i32, i % n, n);
        [x, (f64::from(radius) * (1.0 + 0.8 * libm::cos(angle))).round() as i32, z]
    };
    for j in 0..n {
        for i in 0..n {
            quad(&mut out, [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    out
}

fn wind(x: i32, z: i32, speed: i32) -> WindQ {
    WindQ { x, z, speed }
}

fn blow(broken: &mut Broken, shape: &Shape, at: [i32; 3], n: i32, air: [i32; 3]) -> Option<Blow> {
    let point = [at[0] + ((n * 7) % 5 - 2) * 8, at[1] + ((n * 3) % 5 - 2) * 8, at[2]];
    broken.strike(shape, None, point, [0, 0, 127], 60, n as u64 * 8, wind(air[0], air[1], air[2]))
}

fn fell(shape: &Shape, at: [i32; 3], air: [i32; 3]) -> (Broken, Split, i32) {
    let mut broken = Broken::new(BodyKey(7), shape.material);
    for n in 0..40 {
        if let Some(split) = blow(&mut broken, shape, at, n, air).and_then(|b| b.split) {
            return (broken, split, n + 1);
        }
    }
    panic!("forty blows did not break {}", material::of(shape.material).name);
}

fn bytes(broken: &Broken) -> Vec<u8> {
    let mut out = Vec::new();
    broken.encode(&mut out);
    out
}

fn regrouped(triangles: &[Triangle]) -> Vec<Triangle> {
    let mut out: Vec<Triangle> = triangles.iter().rev().copied().collect();
    for (n, t) in out.iter_mut().enumerate() {
        t.corners.rotate_left(n % 3);
        if n % 2 == 1 {
            t.corners.swap(0, 1);
        }
    }
    out
}

fn bodies() -> Vec<(Shape, [i32; 3])> {
    vec![
        (shape(PALM, tube(150, 6000, 24, 20)), [0, 1000, -150]),
        (shape(PINE, tube(150, 6000, 24, 20)), [0, 1000, -150]),
        (shape(DRIFTWOOD, tube(120, 4000, 24, 20)), [0, 900, -120]),
        (shape(GRANITE, ball(900)), [0, 900, -900]),
        (shape(GLASS, ball(300)), [0, 300, -300]),
    ]
}

struct Slope(i32);

impl Ground for Slope {
    fn height_mm(&self, at: Place) -> i32 {
        at.v * self.0 / 1000
    }
}

#[test]
fn the_same_strikes_give_the_same_hash_in_any_triangle_and_corner_order() {
    for (body, at) in bodies() {
        let other = shape(body.material, regrouped(&body.triangles));
        let (first, split, blows) = fell(&body, at, [0; 3]);
        let (second, same, count) = fell(&other, at, [0; 3]);
        assert_eq!((split, blows), (same, count));
        assert_eq!(hash::of(&bytes(&first)), hash::of(&bytes(&second)), "{}", material::of(body.material).name);
        assert_eq!(first.pieces().len(), 2);
    }
}

#[test]
fn another_strike_changes_the_hash() {
    let (body, at) = bodies().swap_remove(0);
    let mut broken = Broken::new(BodyKey(7), body.material);
    blow(&mut broken, &body, at, 0, [0; 3]).unwrap();
    let once = bytes(&broken);
    blow(&mut broken, &body, at, 1, [0; 3]).unwrap();
    assert_ne!(hash::of(&once), hash::of(&bytes(&broken)));
}

#[test]
fn a_tree_stands_after_one_blow_and_falls_towards_the_notch() {
    let body = shape(HARDWOOD, tube(150, 6000, 24, 20));
    let (broken, split, blows) = fell(&body, [0, 1000, -150], [0; 3]);
    assert!((3..25).contains(&blows), "{blows} blows");
    assert!(split.towards[2] < -900, "{:?}", split.towards);
    let over = &broken.pieces()[usize::from(split.over)];
    assert!(broken.pieces()[usize::from(split.under)].fall.is_none());
    let top = |later: u64| Broken::pose(over, &body, split.tick + later).apply([0, 6000, 0]);
    assert!(top(4)[1] > 5800, "{:?}", top(4));
    assert!(top(16)[2] < top(4)[2]);
    let lying = top(16 * 12);
    assert!(lying[2] < -4000 && (-60..700).contains(&lying[1]), "{lying:?}");
    assert!(!broken.moving(split.tick + 16 * 12));
}

#[test]
fn a_fallen_trunk_and_its_stump_do_not_break_again_by_themselves() {
    let body = shape(HARDWOOD, tube(150, 6000, 24, 20));
    let (mut broken, split, _) = fell(&body, [0, 1000, -150], [0; 3]);
    for n in 0..20 {
        assert_eq!(broken.support(None, wind(0, -1024, 900), split.tick + 400 + n), None);
    }
}

#[test]
fn a_palm_chopped_downwards_is_notched_and_stays_whole_above_and_below_the_notch() {
    let body = shape(PALM, tube(250, 6000, 24, 20));
    let mut broken = Broken::new(BodyKey(7), PALM);
    for n in 0..8 {
        broken.strike(&body, None, [0, 1000, -250], [0, -60, 112], 60, n * 8, wind(0, 0, 0));
    }
    assert!(broken.carved_at([0, 990, -235]));
    for height in [400, 600, 1400, 1800] {
        assert!(!broken.carved_at([0, height, -235]), "{height} mm");
    }
}

#[test]
fn wind_towards_the_notch_brings_a_tree_down_sooner() {
    let body = shape(HARDWOOD, tube(150, 6000, 24, 20));
    let against = fell(&body, [0, 1000, -150], [0, 1024, 1024]).2;
    let along = fell(&body, [0, 1000, -150], [0, -1024, 1024]).2;
    assert!(along < against, "{along} with the wind, {against} against it");
}

#[test]
fn the_ground_decides_where_a_trunk_comes_to_rest() {
    let body = shape(PALM, tube(150, 6000, 24, 20));
    let (level, split, _) = fell(&body, [0, 1000, -150], [0; 3]);
    let rest = |ground: Slope| {
        let mut broken = level.clone();
        broken.land(&split, &body, &ground);
        broken.pieces()[usize::from(split.over)].fall.unwrap()
    };
    let flat = rest(Slope(0));
    assert_eq!(Some(flat), level.pieces()[usize::from(split.over)].fall);
    assert!((flat.rest_q16 - fixed::QUARTER).abs() < 900, "{flat:?}");
    let (down, up) = (rest(Slope(300)), rest(Slope(-300)));
    assert!(down.rest_q16 > flat.rest_q16 + 1500, "{down:?}");
    assert!(up.rest_q16 < flat.rest_q16 - 1500, "{up:?}");
}

#[test]
fn granite_splits_on_a_curved_face_into_two_solid_halves_that_part() {
    let body = shape(GRANITE, ball(900));
    let (broken, split, blows) = fell(&body, [0, 900, -900], [0; 3]);
    assert!(blows > 3, "{blows} blows");
    assert_eq!(split.clip.kind, ClipKind::Conchoidal);
    let n = split.clip.normal;
    for (index, sign) in [(split.under, -1), (split.over, 1)] {
        let piece = &broken.pieces()[usize::from(index)];
        let inside = [sign * n[0] * 400 / 1024, 800, sign * n[2] * 400 / 1024];
        assert!(piece.keeps(inside) && broken.solid_at(inside));
        let moved = piece.pose_at(split.tick + 160).apply(inside);
        let away = along(n, [moved[0] - inside[0], 0, moved[2] - inside[2]]) * sign;
        assert!(away > 60, "piece {index} moved {away}");
    }
}

#[test]
fn a_vertical_blow_on_rock_only_takes_a_rounded_chip() {
    let body = shape(GRANITE, ball(900));
    let mut broken = Broken::new(BodyKey(3), GRANITE);
    let made = broken.strike(&body, None, [0, 1620, 0], [0, -127, 0], 60, 5, wind(0, 0, 0)).unwrap();
    assert!(made.removed > 0);
    assert!(broken.carved_at([0, 1600, 0]));
    assert!(!broken.carved_at([260, 1570, 0]) && !broken.carved_at([0, 1570, 260]));
}

#[test]
fn a_miss_changes_nothing_but_the_grid() {
    let body = shape(PALM, tube(150, 6000, 24, 20));
    let mut broken = Broken::new(BodyKey(7), PALM);
    assert_eq!(broken.strike(&body, None, [0, 1000, -150], [0, 0, 0], 60, 1, wind(0, 0, 0)), None);
    assert_eq!(broken.strike(&body, None, [0, 9000, 0], [0, 0, 127], 60, 1, wind(0, 0, 0)), None);
    assert_eq!(broken.strikes(), 0);
    assert_eq!(broken, Broken::new(BodyKey(7), PALM).with_reach(&broken));
}

impl Broken {
    fn with_reach(mut self, other: &Broken) -> Broken {
        self.top_mm = other.top_mm;
        self
    }
}

fn burnt_through(body: &Shape) -> Burn {
    let mut fire = Burn::new(body);
    for height_mm in (0..6000).step_by(500) {
        fire.heat(body, Spot { height_mm, ..body.root }, 600, TORCH_HEAT);
    }
    for _ in 0..600 {
        fire.step(body.material, wind(0, 0, 0));
    }
    fire
}

#[test]
fn charring_brings_down_a_notched_tree_that_stood() {
    let body = shape(PALM, tube(150, 6000, 48, 20));
    let mut broken = Broken::new(BodyKey(7), PALM);
    for n in 0..2 {
        assert_eq!(blow(&mut broken, &body, [0, 1000, -150], n, [0; 3]).unwrap().split, None);
    }
    assert_eq!(broken.support(None, wind(0, 0, 0), 90), None);
    let fresh = Burn::new(&body);
    assert_eq!(broken.support(Some(&fresh), wind(0, 0, 0), 90), None);
    let fire = burnt_through(&body);
    assert!(broken.support(Some(&fire), wind(0, 0, 0), 90 + STEP_TICKS).is_some());
}

#[test]
fn a_tree_nobody_struck_falls_when_its_trunk_has_burnt_through() {
    let body = shape(PALM, tube(150, 6000, 48, 20));
    let mut broken = Broken::new(BodyKey(7), PALM);
    assert_eq!(broken.support(Some(&Burn::new(&body)), wind(1024, 0, 700), 5), None);
    let split = broken.support(Some(&burnt_through(&body)), wind(1024, 0, 700), 6).unwrap();
    assert!(split.towards[0] > 900, "{split:?}");
    broken.land(&split, &body, &Slope(0));
    assert!(broken.pieces()[usize::from(split.over)].pose_at(400).angle_q16 > 12_000);
}

#[test]
fn a_body_round_trips_and_a_cut_buffer_is_refused() {
    for (body, at) in bodies() {
        let (broken, split, _) = fell(&body, at, [0; 3]);
        let whole = bytes(&broken);
        let mut input = whole.as_slice();
        let back = Broken::decode(&mut input).unwrap();
        assert!(input.is_empty());
        assert_eq!(back, broken);
        assert_eq!(back.poses(split.tick + 23), broken.poses(split.tick + 23));
        for length in (0..whole.len()).step_by(37) {
            assert_eq!(Broken::decode(&mut &whole[..length]), None, "{length} of {}", whole.len());
        }
    }
}

#[test]
fn damaged_bytes_never_panic() {
    let (body, at) = bodies().swap_remove(0);
    let whole = bytes(&fell(&body, at, [0; 3]).0);
    for at in 0..whole.len().min(400) {
        for flip in [0x01, 0x40, 0xff] {
            let mut bent = whole.clone();
            bent[at] ^= flip;
            if let Some(broken) = Broken::decode(&mut bent.as_slice()) {
                broken.poses(1 << 20);
                broken.solid_at([0, 1000, 0]);
            }
        }
    }
}

#[test]
fn a_fresh_notch_is_a_small_message() {
    for ((body, at), most) in bodies().into_iter().zip([2048, 2048, 2048, 8192, 8192]) {
        let mut broken = Broken::new(BodyKey(7), body.material);
        blow(&mut broken, &body, at, 0, [0; 3]).unwrap();
        let size = bytes(&broken).len();
        assert!(size < most, "{} takes {size} bytes", material::of(body.material).name);
    }
}

#[test]
fn a_second_notch_out_of_the_first_grid_gets_its_own() {
    let body = shape(PALM, tube(150, 6000, 24, 20));
    let mut broken = Broken::new(BodyKey(7), PALM);
    blow(&mut broken, &body, [0, 1000, -150], 0, [0; 3]).unwrap();
    blow(&mut broken, &body, [0, 4000, -150], 1, [0; 3]).unwrap();
    assert_eq!(broken.regions().len(), 2);
    assert!(broken.carved_at([0, 1000, -140]) && broken.carved_at([0, 4000, -140]));
}

#[test]
fn a_trunk_of_two_long_triangles_a_side_is_cut_like_a_fine_one() {
    let fine = fell(&shape(PINE, tube(150, 6000, 24, 20)), [0, 1000, -150], [0; 3]).2;
    let coarse = fell(&shape(PINE, tube(150, 6000, 24, 1)), [0, 1000, -150], [0; 3]).2;
    assert!((fine - coarse).abs() <= 1, "{fine} and {coarse}");
}

pub(crate) fn laid(triangles: &[Triangle], turn: f64, pitch: f64) -> Vec<Triangle> {
    let (lo, hi) = extent(triangles.iter()).unwrap();
    let middle = f64::from(lo[1] + hi[1]) / 2.0;
    let (ct, st, cp, sp) = (libm::cos(turn), libm::sin(turn), libm::cos(pitch), libm::sin(pitch));
    let (grain, side, rise) = ([ct * cp, sp, st * cp], [-st, 0.0, ct], [-ct * sp, cp, -st * sp]);
    let lay = |p: [i32; 3]| {
        let [x, y, z] = p.map(f64::from);
        [0, 1, 2].map(|k| (grain[k] * (y - middle) + side[k] * x + rise[k] * z).round() as i32)
    };
    triangles.iter().map(|t| Triangle { corners: t.corners.map(lay), leaf: t.leaf }).collect()
}

fn above(body: &Shape, ground: &dyn Ground, p: [i32; 3]) -> i32 {
    p[1] - ground.height_mm(fixed::to_spot(body, [p[0], 0, p[2]]).place) + body.root.height_mm
}

fn log_on(ground: &dyn Ground, turn: f64, pitch: f64) -> Shape {
    let mut body = shape(DRIFTWOOD, laid(&tube(120, 2400, 24, 40), turn, pitch));
    let least = body.triangles.iter().flat_map(|t| t.corners).map(|p| above(&body, ground, p)).min().unwrap();
    let put = |t: &Triangle| Triangle { corners: t.corners.map(|[x, y, z]| [x, y - least, z]), leaf: t.leaf };
    body.triangles = body.triangles.iter().map(put).collect();
    body
}

fn cut_through(body: &Shape, ground: &dyn Ground) -> (Broken, Split) {
    let near = |p: &[i32; 3]| p[0] * p[0] + p[2] * p[2] < 130 * 130;
    let top = body.triangles.iter().flat_map(|t| t.corners).filter(near).max_by_key(|p| p[1]).unwrap();
    let mut broken = Broken::new(BodyKey(7), body.material);
    for n in 0..40 {
        let made = broken.strike(body, None, [0, top[1], 0], [0, -127, 0], 60, n * 8, wind(0, 1024, 900));
        if let Some(split) = made.and_then(|b| b.split) {
            broken.land(&split, body, ground);
            return (broken, split);
        }
    }
    panic!("forty blows did not cut the log");
}

fn resting(broken: &Broken, body: &Shape, ground: &dyn Ground, index: u8, tick: u64, sunk: i32) {
    let piece = &broken.pieces()[usize::from(index)];
    let pose = piece.pose_at(tick);
    let points: Vec<([i32; 3], i32)> = woody(&body.triangles)
        .flat_map(|t| t.corners)
        .filter(|&p| piece.keeps(p))
        .map(|p| pose.apply(p))
        .map(|p| (p, above(body, ground, p)))
        .collect();
    let least = points.iter().map(|p| p.1).min().unwrap();
    assert!(least >= -sunk, "piece {index} is {} mm in the ground at {tick}", -least);
    if pose.moving {
        return;
    }
    let ahead = |p: [i32; 3]| (i64::from(p[0]) * i64::from(pose.towards[0]) + i64::from(p[2]) * i64::from(pose.towards[1])) >> 14;
    let middle = points.iter().map(|p| ahead(p.0)).sum::<i64>() / points.len() as i64;
    for side in [-1, 1] {
        let held = points.iter().filter(|p| (ahead(p.0) - middle) * side > 0).map(|p| p.1).min().unwrap();
        assert!(held <= 25, "piece {index} hangs {held} mm over the ground on one side");
    }
}

struct Hollow;

impl Ground for Hollow {
    fn height_mm(&self, at: Place) -> i32 {
        ((at.v.abs() - 1000) * 3 / 10).min(0)
    }
}

#[test]
fn a_log_cut_in_the_middle_leaves_two_pieces_that_rest_on_the_ground() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let grounds: [(&dyn Ground, f64, f64); 5] = [
        (&Slope(0), 0.6, 0.0),
        (&Slope(0), quarter, 0.0),
        (&Slope(250), quarter, libm::atan(0.25)),
        (&Slope(250), 0.0, 0.0),
        (&Hollow, quarter, 0.0),
    ];
    for (ground, turn, pitch) in grounds {
        let body = log_on(ground, turn, pitch);
        let (broken, split) = cut_through(&body, ground);
        assert_eq!(broken.pieces().len(), 2);
        let grain = [libm::cos(turn) * libm::cos(pitch), libm::sin(pitch), libm::sin(turn) * libm::cos(pitch)];
        let held: f64 = (0..3).map(|k| f64::from(split.clip.normal[k]) / 1024.0 * grain[k]).sum();
        assert!(held.abs() > 0.99, "the face {:?} does not cross the grain {grain:?}", split.clip.normal);
        for index in [split.under, split.over] {
            assert!(broken.pieces()[usize::from(index)].fall.is_some());
            for later in 0..48 {
                resting(&broken, &body, ground, index, split.tick + later, 12);
            }
        }
        assert!(!broken.moving(split.tick + 48));
    }
}

#[test]
fn halves_over_a_hollow_tip_into_it_and_a_bedded_half_stays() {
    let quarter = std::f64::consts::FRAC_PI_2;
    let body = log_on(&Hollow, quarter, 0.0);
    let (broken, split) = cut_through(&body, &Hollow);
    for index in [split.under, split.over] {
        let pose = broken.pieces()[usize::from(index)].pose_at(split.tick + 200);
        assert!(pose.angle_q16 > 1500, "{pose:?}");
        assert!(broken.pieces()[usize::from(index)].pose_at(split.tick).angle_q16 == 0);
    }
    let body = log_on(&Slope(0), 0.6, 0.0);
    let (broken, split) = cut_through(&body, &Slope(0));
    let under = broken.pieces()[usize::from(split.under)].pose_at(split.tick + 200);
    assert!(under.angle_q16.abs() <= 40 && under.shift.iter().all(|s| s.abs() <= 3), "{under:?}");
}

#[test]
fn two_peers_cut_a_log_to_the_same_hash_and_a_joiner_reads_it() {
    let ground = Slope(250);
    let body = log_on(&ground, 0.9, 0.1);
    let other = shape(DRIFTWOOD, regrouped(&body.triangles));
    let (first, split) = cut_through(&body, &ground);
    let (second, same) = cut_through(&other, &ground);
    assert_eq!(split, same);
    let whole = bytes(&first);
    assert_eq!(hash::of(&whole), hash::of(&bytes(&second)));
    let mut input = whole.as_slice();
    let joined = Broken::decode(&mut input).unwrap();
    assert!(input.is_empty());
    assert_eq!(joined, first);
    assert_eq!(joined.poses(split.tick + 3), first.poses(split.tick + 3));
    for length in (0..whole.len()).step_by(37) {
        assert_eq!(Broken::decode(&mut &whole[..length]), None);
    }
}

#[test]
fn a_fallen_trunk_cut_again_settles_from_where_it_lay() {
    let body = shape(PALM, tube(150, 6000, 24, 60));
    let ground = Slope(0);
    let (mut broken, split, _) = fell(&body, [0, 1000, -150], [0; 3]);
    broken.land(&split, &body, &ground);
    let lay = broken.pieces()[usize::from(split.over)].pose_at(split.tick + 400);
    assert!(!lay.moving);
    for n in 0..40 {
        let tick = split.tick + 400 + n * 8;
        let made = broken.strike(&body, None, [0, 3500, 150], [0, 0, -127], 60, tick, wind(0, 0, 0));
        let Some(again) = made.and_then(|b| b.split) else { continue };
        broken.land(&again, &body, &ground);
        for index in [again.under, again.over] {
            let start = broken.pieces()[usize::from(index)].pose_at(tick);
            assert_eq!((start.pivot, start.towards, start.angle_q16, start.shift), (lay.pivot, lay.towards, lay.angle_q16, lay.shift));
            resting(&broken, &body, &ground, index, tick + 100, 45);
        }
        return;
    }
    panic!("forty blows did not cut the fallen trunk");
}

fn branched() -> Shape {
    let limb = tube(35, 500, 12, 6).into_iter().map(|t| Triangle {
        corners: t.corners.map(|p| {
            let [x, y, z] = p.map(f64::from);
            [100.0 + x * 0.8 + y * 0.6, 900.0 - x * 0.6 + y * 0.8, z].map(|v| v.round() as i32)
        }),
        ..t
    });
    let whole: Vec<Triangle> = tube(120, 2400, 24, 40).into_iter().chain(limb).collect();
    shape(DRIFTWOOD, laid(&whole, 0.0, 0.0))
}

#[test]
fn a_limb_of_a_lying_log_is_chopped_off_without_breaking_the_trunk() {
    let body = branched();
    let on_limb = [-100, 30, 250];
    let mut broken = Broken::new(BodyKey(7), DRIFTWOOD);
    let first = broken.strike(&body, None, on_limb, [0, -127, 0], 60, 0, wind(0, 0, 0)).expect("the limb was not met");
    assert!(first.removed > 0);
    for n in 1..8 {
        broken.strike(&body, None, on_limb, [0, -127, 0], 60, n * 8, wind(0, 0, 0));
    }
    assert!(broken.carved_at([-100, 0, 250]));
    assert_eq!((broken.regions().len(), broken.pieces().len()), (1, 1), "a limb broke the trunk or took several grids");
    let other = shape(DRIFTWOOD, regrouped(&body.triangles));
    let mut again = Broken::new(BodyKey(7), DRIFTWOOD);
    for n in 0..8 {
        again.strike(&other, None, on_limb, [0, -127, 0], 60, n * 8, wind(0, 0, 0));
    }
    assert_eq!(bytes(&again), bytes(&broken));
    assert_eq!(Broken::decode(&mut bytes(&broken).as_slice()), Some(broken.clone()));
    let cut = (8..48).any(|n| broken.strike(&body, None, [0, 120, 0], [0, -127, 0], 60, n * 8, wind(0, 0, 0)).is_some_and(|b| b.split.is_some()));
    assert!(cut, "the trunk of a log with a cut limb never broke");
}

fn five_limbed() -> Shape {
    let limb = |n: i32| {
        let side = if n % 2 == 0 { 1.0 } else { -1.0 };
        tube(35, 500, 12, 6).into_iter().map(move |t| Triangle {
            corners: t.corners.map(|p| {
                let [x, y, z] = p.map(f64::from);
                [side * (100.0 + x * 0.8 + y * 0.6), f64::from(200 + n * 380) - x * 0.6 + y * 0.8, side * z].map(|v| v.round() as i32)
            }),
            ..t
        })
    };
    let whole: Vec<Triangle> = tube(120, 2400, 24, 40).into_iter().chain((0..5).flat_map(limb)).collect();
    shape(DRIFTWOOD, laid(&whole, 0.0, 0.0))
}

#[test]
fn five_limbs_of_one_lying_tree_struck_in_turn_all_lose_matter_in_few_bytes() {
    const MOST: usize = 24 << 10;
    let body = five_limbed();
    let mut broken = Broken::new(BodyKey(7), DRIFTWOOD);
    for round in 0..3 {
        for n in 0..5 {
            let at = [200 + n * 380 + 200 - 1200, 30, if n % 2 == 0 { 250 } else { -250 }];
            let blow = broken.strike(&body, None, at, [0, -127, 0], 60, (round * 5 + n) as u64 * 8, wind(0, 0, 0));
            assert!(blow.is_some_and(|blow| blow.removed > 0), "round {round}: limb {n} lost nothing");
        }
    }
    let blow = broken.strike(&body, None, [0, 120, 0], [0, -127, 0], 60, 200, wind(0, 0, 0)).unwrap();
    assert!(blow.removed > 0, "the trunk lost nothing after its limbs");
    assert_eq!(broken.pieces().len(), 1, "a limb broke the trunk");
    assert_eq!(broken.regions().iter().filter(|r| r.limb.is_some()).count(), 5);
    let stored = bytes(&broken);
    assert!(stored.len() < MOST && MOST < BROKEN_BYTES_MAX, "{} bytes", stored.len());
    assert_eq!(Broken::decode(&mut stored.as_slice()), Some(broken));
}

#[test]
fn a_standing_tree_loses_matter_wherever_it_is_struck() {
    let body = shape(PALM, tube(150, 12_000, 24, 40));
    let mut broken = Broken::new(BodyKey(7), PALM);
    for n in 0..11 {
        let blow = broken.strike(&body, None, [0, 700 + n * 1000, -150], [0, 0, 127], 60, n as u64 * 8, wind(0, 0, 0));
        assert!(blow.is_some_and(|blow| blow.removed > 0), "blow {n} took nothing");
    }
    assert!((4..=REGIONS_MAX).contains(&broken.regions().len()), "{} grids", broken.regions().len());
    assert!(bytes(&broken).len() < BROKEN_BYTES_MAX);
}

#[test]
fn a_rock_struck_all_over_loses_matter_at_every_blow_and_stays_bounded() {
    let body = shape(GRANITE, ball(2400));
    let mut broken = Broken::new(BodyKey(7), GRANITE);
    for n in 0..60 {
        let [x, z] = ring_point(2400, n * 7 % 20, 20);
        let height = 2400 + [0, 900, -900][n % 3];
        let dir = unit([-x, 0, -z]).map(|v| v / 9);
        let blow = broken.strike(&body, None, [x, height, z], dir, 60, n as u64 * 8, wind(0, 0, 0));
        assert!(blow.is_some_and(|blow| blow.removed > 0), "blow {n} took nothing");
    }
    assert!(broken.regions().len() > 3 && broken.regions().len() <= LUMP_REGIONS_MAX);
    let stored = bytes(&broken);
    assert!(stored.len() < 24 << 10, "{} bytes", stored.len());
    assert_eq!(Broken::decode(&mut stored.as_slice()), Some(broken));
}

#[test]
fn a_rock_struck_a_few_times_in_one_place_costs_a_few_kilobytes() {
    let body = shape(GRANITE, ball(1200));
    let mut broken = Broken::new(BodyKey(7), GRANITE);
    for n in 0..10 {
        blow(&mut broken, &body, [0, 1200, -1200], n, [0; 3]);
    }
    let stored = bytes(&broken);
    assert!(stored.len() < 8 << 10, "{} bytes", stored.len());
    assert_eq!(Broken::decode(&mut stored.as_slice()), Some(broken));
}

#[test]
fn a_body_hammered_all_over_never_outgrows_its_bound_and_says_when_it_is_full() {
    for (material, triangles, middle, radius) in [(GRANITE, ball(500), 500, 500), (HARDWOOD, tube(150, 12_000, 24, 40), 5_000, 150)] {
        let body = shape(material, triangles);
        let spread = if material == GRANITE { 180 } else { 4_400 };
        let mut broken = Broken::new(BodyKey(7), material);
        let (mut taken, mut full) = (0, 0);
        for n in 0..400_usize {
            let [x, z] = ring_point(radius, n * 7 % 20, 20);
            let height = middle + spread * ((n * 5 % 11) as i32 - 5) / 5;
            let dir = unit([-x, 0, -z]).map(|v| v / 9);
            let kept = bytes(&broken);
            match broken.try_strike(&body, None, [x, height, z], dir, 60, n as u64 * 8, wind(0, 0, 0)) {
                Ok(_) => taken += 1,
                Err(unmet) => {
                    assert_eq!(bytes(&broken), kept, "a blow that was refused changed the body");
                    full += i32::from(unmet == Unmet::Full);
                    assert_eq!(broken.is_full_at(&body, [x, height, z], dir), unmet == Unmet::Full, "blow {n}");
                }
            }
            let stored = bytes(&broken).len();
            assert!(stored <= BROKEN_BYTES_MAX, "{} holds {stored} bytes after blow {n}", material::of(material).name);
            if full > 3 {
                break;
            }
        }
        assert!(taken >= 40, "{} took only {taken} blows", material::of(material).name);
    }
}

#[test]
fn a_thick_trunk_struck_at_one_spot_falls_after_a_believable_number_of_blows() {
    for material in [PALM, HARDWOOD] {
        for radius in [200, 300, 400] {
            let body = shape(material, tube(radius, 6000, 24, 20));
            let mut broken = Broken::new(BodyKey(7), material);
            let fell = (0..70).find(|&n| broken.strike(&body, None, [0, 1000, -radius], [0, 0, 127], 60, n * 8, wind(0, 0, 0)).is_some_and(|b| b.split.is_some()));
            let blows = fell.map(|n| n + 1);
            assert!(blows.is_some_and(|blows| (7..=30).contains(&blows)), "{} of radius {radius}: {blows:?}", material::of(material).name);
        }
    }
}

#[test]
fn a_log_nobody_struck_burns_through_across_its_grain() {
    let ground = Slope(0);
    let body = log_on(&ground, 0.6, 0.0);
    let mut fire = Burn::new(&body);
    fire.heat(&body, body.root, 2000, TORCH_HEAT);
    for _ in 0..600 {
        fire.step(body.material, wind(0, 0, 0));
    }
    let mut broken = Broken::new(BodyKey(7), DRIFTWOOD);
    let split = broken.support(Some(&fire), wind(0, 0, 0), 6).unwrap();
    broken.land(&split, &body, &ground);
    assert!(split.clip.normal[1].abs() < 60, "{:?}", split.clip);
    let mut stored = Vec::new();
    fire.encode(&mut stored);
    assert_eq!(Burn::decode(&mut stored.as_slice()), Some(fire));
}

#[test]
fn an_upright_trunk_encodes_as_it_did_before_logs_could_lie_until_a_fallen_piece_is_cut() {
    for (material, ground) in [(PALM, Slope(0)), (PINE, Slope(300)), (HARDWOOD, Slope(-200)), (DRIFTWOOD, Slope(0))] {
        let body = shape(material, tube(150, 6000, 24, 20));
        let mut now = Broken::new(BodyKey(7), material);
        let mut then = before::Broken::new(BodyKey(7), material);
        let mut splits = 0;
        for n in 0..36 {
            let height = if splits == 0 { 1000 } else { 400 };
            let point = [((n * 7) % 5 - 2) * 8, height + ((n * 3) % 5 - 2) * 8, -150];
            let (tick, air) = (n as u64 * 40, wind(600, -800, 300));
            let fallen: Vec<bool> = now.pieces().iter().map(|p| p.fall.is_some()).collect();
            let new = now.strike(&body, None, point, [0, 0, 127], 60, tick, air).and_then(|b| b.split);
            let old = then.strike(&body, None, point, [0, 0, 127], 60, tick, air).and_then(|b| b.split);
            assert_eq!(format!("{new:?}"), format!("{old:?}"), "{} at blow {n}", material::of(material).name);
            if let Some(cut) = new.filter(|cut| fallen[usize::from(cut.under)]) {
                let settles = |index: u8| now.pieces()[usize::from(index)].fall.is_some_and(|fall| fall.settle.is_some());
                assert!(settles(cut.under) && settles(cut.over), "{cut:?}");
                break;
            }
            assert!(now.pieces().iter().all(|p| p.fall.is_none_or(|fall| fall.settle.is_none())), "blow {n}");
            if let (Some(new), Some(old)) = (new, old) {
                now.land(&new, &body, &ground);
                then.land(&old, &body, &ground);
                splits += 1;
            }
            let mut stored = Vec::new();
            then.encode(&mut stored);
            assert_eq!(bytes(&now), stored, "{} after blow {n}", material::of(material).name);
            assert_eq!(Broken::decode(&mut stored.as_slice()), Some(now.clone()));
        }
        assert!(splits > 0);
    }
    let body = shape(PALM, tube(150, 6000, 48, 20));
    let (mut now, mut then) = (Broken::new(BodyKey(7), PALM), before::Broken::new(BodyKey(7), PALM));
    let fire = burnt_through(&body);
    assert!(now.support(Some(&fire), wind(1024, 0, 700), 6).is_some());
    assert!(then.support(Some(&fire), wind(1024, 0, 700), 6).is_some());
    let mut stored = Vec::new();
    then.encode(&mut stored);
    assert_eq!(bytes(&now), stored);
}
