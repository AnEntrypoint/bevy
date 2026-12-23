use super::*;
use crate::breakage::fixed::{QUARTER, TURN};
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
