use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;

const WAVE_PERIOD: i64 = 30 * 16;
const TICKS_PER_SECOND: f64 = 16.0;
const SIEGE_EVERY_WAVES: i64 = 7;
const SLOT_SPACING: i64 = 700;
const MELEE_RAISES: [i64; 3] = [849, 1759, 2669];
const RANGED_RAISES: [i64; 1] = [2669];
const FIX: i64 = 65536;

struct Lane {
    name: &'static str,
    route: i32,
    melee: (i64, i64),
    ranged: (i64, i64),
}

fn lanes_of(owner: u8) -> Option<[Lane; 3]> {
    match owner {
        0 => Some([
            Lane { name: "top", route: 1, melee: (66750, 226500), ranged: (66250, 230250) },
            Lane { name: "mid", route: 2, melee: (88750, 246500), ranged: (87500, 251250) },
            Lane { name: "bot", route: 3, melee: (107750, 269000), ranged: (99000, 268000) },
        ]),
        1 => Some([
            Lane { name: "top", route: 1, melee: (202500, 77000), ranged: (208250, 76750) },
            Lane { name: "mid", route: 2, melee: (221500, 104750), ranged: (229250, 102000) },
            Lane { name: "bot", route: 3, melee: (261250, 112000), ranged: (259500, 106750) },
        ]),
        _ => None,
    }
}

fn kinds_of(owner: u8) -> [&'static str; 3] {
    if owner == 0 {
        ["sentinel_creep", "sentinel_creep_ranged", "sentinel_creep_siege"]
    } else {
        ["creep", "creep_ranged", "creep_siege"]
    }
}

fn milli(v: i64) -> i32 {
    (v * FIX / 1000) as i32
}

fn raised(seconds: f64, raises: &[i64]) -> i64 {
    raises.iter().filter(|&&from| seconds >= from as f64).count() as i64
}

#[derive(Clone)]
pub struct Spawner {
    pub unit: usize,
    pub owner: u8,
    pub route: i32,
    pub lane: &'static str,
    pub due: i64,
}

#[derive(Default)]
pub struct State {
    pub spawners: Vec<Spawner>,
}

pub fn register(rules: &mut MobaRules, w: &EngineWorld, unit: usize) {
    let kind = usize::try_from(w.type_of[unit]).ok().and_then(|k| w.cat.units.get(k)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default();
    let lane = match kind.as_str() {
        "lane_spawner_top" => "top",
        "lane_spawner_mid" => "mid",
        "lane_spawner_bot" => "bot",
        _ => return,
    };
    let route = match lane { "top" => 1, "mid" => 2, _ => 3 };
    rules.waves.spawners.push(Spawner { unit, owner: w.player[unit], route, lane, due: 1 });
}

fn spawn_wave(rules: &mut MobaRules, w: &EngineWorld, s: &Spawner) {
    let Some(lanes) = lanes_of(s.owner) else { return };
    let Some(lane) = lanes.iter().find(|l| l.name == s.lane) else { return };
    let now = i64::from(w.ticks);
    let seconds = now as f64 / TICKS_PER_SECOND;
    let melee_count = 3 + raised(seconds, &MELEE_RAISES);
    let ranged_count = 1 + raised(seconds, &RANGED_RAISES);
    let kinds = kinds_of(s.owner);
    let index = |name: &str| w.cat.unit_index(name).map(|k| k as u32);
    for i in 0..melee_count {
        if let Some(kind) = index(kinds[0]) {
            rules.queued.push(Command::Spawn { handle: 0, index: kind, x: milli(lane.melee.0 + i * SLOT_SPACING), y: milli(lane.melee.1), owner: s.owner, route: s.route });
        }
    }
    for i in 0..ranged_count {
        if let Some(kind) = index(kinds[1]) {
            rules.queued.push(Command::Spawn { handle: 0, index: kind, x: milli(lane.ranged.0 + i * SLOT_SPACING), y: milli(lane.ranged.1), owner: s.owner, route: s.route });
        }
    }
    let wave = now / WAVE_PERIOD + 1;
    if wave % SIEGE_EVERY_WAVES == 0 {
        for i in 0..ranged_count {
            if let Some(kind) = index(kinds[2]) {
                rules.queued.push(Command::Spawn { handle: 0, index: kind, x: milli(lane.ranged.0 + (ranged_count + i) * SLOT_SPACING), y: milli(lane.ranged.1), owner: s.owner, route: s.route });
            }
        }
    }
    let note = "lanes wave_kind: the super and mega kinds assume the barracks stand; barracks death is not tracked";
    if !rules.unported.iter().any(|n| n == note) {
        rules.unported.push(note.to_owned());
    }
}

pub fn fire_timers(rules: &mut MobaRules, w: &EngineWorld) {
    let now = i64::from(w.ticks);
    for index in 0..rules.waves.spawners.len() {
        let s = rules.waves.spawners[index].clone();
        if s.due <= now {
            spawn_wave(rules, w, &s);
            rules.waves.spawners[index].due = s.due + WAVE_PERIOD;
        }
    }
}
