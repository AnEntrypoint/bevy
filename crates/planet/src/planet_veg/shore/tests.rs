use super::*;
use crate::planet_veg::context::fixture;
use bevy::math::{Quat, Vec3};
use std::collections::BTreeMap;
use std::sync::OnceLock;

const WALKS: u32 = 48;
const WALK_STEP_M: f64 = 60.0;
const WALK_STEPS: u32 = 1600;
const WANTED_COASTS: usize = 60;

fn coast_dirs() -> Vec<V3> {
    let planet = fixture::planet();
    let mut found = Vec::new();
    for walk in 0..WALKS {
        let turn = TAU * f64::from(walk) / f64::from(WALKS);
        let mut last = f64::NAN;
        for step in 0..WALK_STEPS {
            let angle = f64::from(step) * WALK_STEP_M / fixture::RADIUS;
            let dir = normalise([sin(angle) * cos(turn), cos(angle), sin(angle) * sin(turn)]);
            let height = planet.height(dir, fixture::RADIUS);
            if last.is_finite() && (last < 0.0) != (height < 0.0) {
                found.push(dir);
            }
            last = height;
        }
    }
    let stride = (found.len() / WANTED_COASTS).max(1);
    found.into_iter().step_by(stride).collect()
}

fn shore_keys() -> &'static Vec<u64> {
    static KEYS: OnceLock<Vec<u64>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let ctx = fixture::context();
        let lattice = ctx.lattice(CHUNK_M, LAYOUT.grid);
        let mut keys: Vec<u64> = coast_dirs().into_iter().flat_map(|dir| lattice.ring_around_dir(dir, 90.0)).map(|key| key as u64 | SHORE_KEY).collect();
        keys.sort_unstable();
        keys.dedup();
        keys
    })
}

fn placed() -> &'static Vec<(u64, Vec<RockRecord>)> {
    static PLACED: OnceLock<Vec<(u64, Vec<RockRecord>)>> = OnceLock::new();
    PLACED.get_or_init(|| {
        let ctx = fixture::context();
        shore_keys().iter().map(|key| (*key, place_shore_chunk(&ctx, *key))).collect()
    })
}

fn class_of(record: &RockRecord) -> u32 {
    record.kind - FIRST_CLASS
}

fn elevation(ctx: &PlacementContext, key: u64, record: &RockRecord) -> f64 {
    let frame = ctx.chunk_frame(&ctx.lattice(CHUNK_M, LAYOUT.grid), plain_key(key));
    let [x, y, z] = record.local_position.map(f64::from);
    let point = [0, 1, 2].map(|axis| frame.basis.east[axis] * x + frame.basis.up[axis] * (y + frame.surface_base()) + frame.basis.north[axis] * z);
    sqrt(dot(point, point)) - ctx.radius
}

#[test]
fn a_chunk_is_placed_the_same_way_every_time() {
    let ctx = fixture::context();
    let full: Vec<_> = placed().iter().filter(|(_, records)| !records.is_empty()).take(12).collect();
    assert!(!full.is_empty(), "no coast grew anything");
    for (key, records) in full {
        assert_eq!(&place_shore_chunk(&ctx, *key), records, "chunk {key:#x}");
    }
}

#[test]
fn the_coasts_carry_every_kind_of_plant_and_wrack() {
    let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
    placed().iter().flat_map(|(_, records)| records).for_each(|record| *counts.entry(class_of(record)).or_default() += 1);
    eprintln!("shore classes over {} chunks: {counts:?}", placed().len());
    for class in PALM..=CONTACT_SHADE {
        assert!(counts.contains_key(&class), "no class {class} on any coast: {counts:?}");
    }
    let densest = placed().iter().map(|(_, records)| records.len()).max().unwrap();
    assert!(densest < 260, "one chunk holds {densest} records");
}

#[test]
fn plants_stand_above_the_tide_line_and_wrack_lies_at_it() {
    let ctx = fixture::context();
    for (key, records) in placed() {
        for record in records {
            let height = elevation(&ctx, *key, record);
            let (low, high) = match class_of(record) {
                PALM..TUSSOCK => (1.2, HIGHEST_SITE_M),
                TUSSOCK..=LEAF_LITTER => (0.6, HIGHEST_SITE_M),
                SEAWEED | DRIFTWOOD => (0.2, TIDE_LINE_M + TIDE_LINE_WANDER_M + TIDE_LINE_WIDTH_M),
                _ => (0.05, HIGHEST_SITE_M),
            };
            assert!((low..=high + 0.05).contains(&height), "class {} at {height} m in chunk {key:#x}", class_of(record));
        }
    }
}

#[test]
fn contact_shades_follow_every_plant_so_a_record_index_names_its_plant() {
    for (key, records) in placed() {
        let first = records.iter().position(|record| class_of(record) == CONTACT_SHADE).unwrap_or(records.len());
        assert!(records[first..].iter().all(|record| class_of(record) == CONTACT_SHADE), "chunk {key:#x}");
        let shaded = records[..first].iter().filter(|record| class_of(record) < TUSSOCK || class_of(record) == DRIFTWOOD).count();
        assert_eq!(records.len() - first, shaded, "chunk {key:#x}");
    }
}

#[test]
fn palms_lean_towards_the_sea() {
    let ctx = fixture::context();
    let mut seaward = 0;
    let mut all = 0;
    for (key, records) in placed() {
        let frame = ctx.chunk_frame(&ctx.lattice(CHUNK_M, LAYOUT.grid), plain_key(*key));
        let Some(coast) = Coast::around(&ctx, &frame) else { continue };
        let sea = Vec3::new(dot(coast.seaward, frame.basis.east) as f32, 0.0, dot(coast.seaward, frame.basis.north) as f32);
        for record in records.iter().filter(|record| class_of(record) < THICKET) {
            let lean = Quat::from_array(record.rotation) * Vec3::X;
            all += 1;
            seaward += usize::from(lean.dot(sea) > 0.5);
        }
    }
    assert!(all > 0 && seaward == all, "{seaward} of {all} palms lean to the sea");
}

fn is_dry_around(ctx: &PlacementContext, frame: &ChunkFrame) -> bool {
    let rays = 2 * COAST_RAYS;
    let farthest = COAST_REACHES_M[2] as u32;
    frame.anchor_height >= 0.0
        && (5..=farthest).step_by(5).all(|reach| {
            (0..rays).all(|ray| {
                let turn = TAU * f64::from(ray) / f64::from(rays);
                let point = [0, 1, 2].map(|axis| frame.basis.up[axis] * frame.radius + (frame.basis.east[axis] * cos(turn) + frame.basis.north[axis] * sin(turn)) * f64::from(reach));
                ctx.planet.height(normalise(point), ctx.radius) >= 0.0
            })
        })
}

#[test]
fn a_chunk_far_from_any_sea_or_deep_under_it_stays_empty() {
    let ctx = fixture::context();
    let lattice = ctx.lattice(CHUNK_M, LAYOUT.grid);
    let (mut deep, mut high, mut inland) = (0, 0, 0);
    for step in 0..4000 {
        let turn = f64::from(step) * 0.37;
        let up = 1.0 - 2.0 * f64::from(step) / 4000.0;
        let across = sqrt(1.0 - up * up);
        let key = lattice.chunk_key_of_dir([across * cos(turn), up, across * sin(turn)]) as u64;
        let frame = ctx.chunk_frame(&lattice, key);
        let seen = if frame.anchor_height < LOWEST_CHUNK_M {
            &mut deep
        } else if frame.anchor_height >= HIGHEST_CHUNK_M {
            &mut high
        } else if is_dry_around(&ctx, &frame) {
            &mut inland
        } else {
            continue;
        };
        *seen += 1;
        assert!(place_shore_chunk(&ctx, key | SHORE_KEY).is_empty(), "chunk {key:#x} at {} m", frame.anchor_height);
    }
    assert!(deep > 10 && high > 10 && inland > 0, "{deep} deep, {high} high and {inland} inland chunks");
}

#[test]
fn a_shore_key_never_collides_with_a_chunk_of_the_planet() {
    let ctx = fixture::context();
    assert!(fits(&ctx.lattice(CHUNK_M, LAYOUT.grid)));
    assert!(shore_keys().iter().all(|key| is_shore(*key) && !is_shore(plain_key(*key))));
    let earth = PlacementContext::new(fixture::planet(), fixture::SEED, 6_360_000.0, crate::height::HashVersion::Integer);
    assert!(!fits(&earth.lattice(CHUNK_M, LAYOUT.grid)), "the keys of an earth-sized planet use the shore bit");
}
