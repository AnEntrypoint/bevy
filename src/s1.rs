use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use replay::{Recording, Replayer};

use crate::games::duel_routes::{parse_hashes, DuelWorld};
const IMAGE: &[u8] = include_bytes!("../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../testdata/duel-routes/attr_rules.txt");
const REPLAY: &str = include_str!("../testdata/duel-routes/duel-routes.replay");
const HASHES: &str = include_str!("../testdata/duel-routes/duel-routes.hashes");
const PROD_IMAGE: &[u8] = include_bytes!("../testdata/production-routes/production-routes.osdt");
const PROD_REPLAY: &str = include_str!("../testdata/production-routes/production-routes-mod.replay");
const PROD_HASHES: &str = include_str!("../testdata/production-routes/production-routes-mod.hashes");
const STRESS_IMAGE: &[u8] = include_bytes!("../testdata/stress-routes/stress-routes.osdt");
const STRESS_REPLAY: &str = include_str!("../testdata/stress-routes/stress-routes.replay");
const STRESS_HASHES: &str = include_str!("../testdata/stress-routes/stress-routes.hashes");
const STRESS_RULES: &str = include_str!("../testdata/stress-routes/attr_rules.txt");

const TICK_HZ: f64 = 16.0;

pub struct Recording16 {
    pub name: &'static str,
    pub image: &'static [u8],
    pub rules: &'static str,
    pub replay: &'static str,
    pub hashes: &'static str,
    pub unit_cap: usize,
}

pub const RECORDINGS: [Recording16; 3] = [
    Recording16 { name: "duel", image: IMAGE, rules: RULES, replay: REPLAY, hashes: HASHES, unit_cap: 1024 },
    Recording16 { name: "production", image: PROD_IMAGE, rules: RULES, replay: PROD_REPLAY, hashes: PROD_HASHES, unit_cap: 1024 },
    Recording16 { name: "stress", image: STRESS_IMAGE, rules: STRESS_RULES, replay: STRESS_REPLAY, hashes: STRESS_HASHES, unit_cap: 4096 },
];

#[derive(Resource, Default)]
pub struct Witness {
    oracle: BTreeMap<u32, u64>,
    last: u32,
    pub checked: u32,
    pub missing: u32,
    pub mismatches: Vec<(u32, u64, u64)>,
    pub step_ms_total: f64,
    pub step_ms_max: f64,
    pub error: Option<String>,
    pub done: bool,
}

fn step_and_check(mut world: ResMut<DuelWorld>, mut witness: ResMut<Witness>) {
    if witness.done {
        return;
    }
    let started = Instant::now();
    if let Err(e) = world.step(&[]) {
        witness.error = Some(e);
        witness.done = true;
        return;
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    witness.step_ms_total += ms;
    witness.step_ms_max = witness.step_ms_max.max(ms);
    let (tick, hash) = world.hash();
    witness.checked += 1;
    match witness.oracle.get(&tick).copied() {
        None => witness.missing += 1,
        Some(want) if want != hash => witness.mismatches.push((tick, hash, want)),
        Some(_) => {}
    }
    if tick >= witness.last {
        witness.done = true;
    }
}

pub fn load(rec: &Recording16) -> Result<DuelWorld, String> {
    let mut sim = sim::load(rec.image, rec.unit_cap).map_err(|e| format!("load: {e:?}"))?;
    if !sim.set_attr_rules_text(rec.rules) {
        return Err("the rules text is refused".to_owned());
    }
    let recording = Recording::parse(rec.replay).map_err(|e| format!("parse: {e:?}"))?;
    let player = Replayer::new(recording, &sim).map_err(|e| format!("start: {e:?}"))?;
    Ok(DuelWorld { sim, player: Mutex::new(player) })
}

pub fn run(rec: &Recording16) -> Result<Witness, String> {
    let world = load(rec)?;
    let rows = parse_hashes(rec.hashes)?;
    let start_ok = rows.first().is_some_and(|&(t, h)| t == 0 && h == world.hash().1);
    let last = rows.last().map(|&(t, _)| t).ok_or("no oracle rows")?;
    let oracle: BTreeMap<u32, u64> = rows.into_iter().collect();
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / TICK_HZ)))
        .insert_resource(Time::<Fixed>::from_hz(TICK_HZ))
        .insert_resource(world)
        .insert_resource(Witness { oracle, last, ..default() })
        .add_systems(FixedUpdate, step_and_check);
    let mut updates = 0u32;
    while !app.world().resource::<Witness>().done {
        app.update();
        updates += 1;
        if updates > last + 16 {
            return Err(format!("{} ran {updates} updates without finishing", rec.name));
        }
    }
    let mut witness = app.world_mut().remove_resource::<Witness>().ok_or("witness gone")?;
    witness.missing += u32::from(!start_ok);
    Ok(witness)
}

pub fn run_all() -> i32 {
    let mut code = 0;
    for rec in &RECORDINGS {
        match run(rec) {
            Ok(w) => {
                let ok = w.error.is_none() && w.mismatches.is_empty() && w.missing == 0;
                println!("S1 {} {} ticks {} mismatches {} missing {} step_ms mean {:.3} max {:.3}{}", rec.name, if ok { "PASS" } else { "FAIL" }, w.checked, w.mismatches.len(), w.missing, w.step_ms_total / f64::from(w.checked.max(1)), w.step_ms_max, w.error.as_ref().map(|e| format!(" error {e}")).unwrap_or_default());
                for (t, got, want) in w.mismatches.iter().take(5) {
                    println!("  tick {t}: {got:016x} vs oracle {want:016x}");
                }
                if !ok { code = 1; }
            }
            Err(e) => {
                println!("S1 {} FAIL {e}", rec.name);
                code = 1;
            }
        }
    }
    code
}
