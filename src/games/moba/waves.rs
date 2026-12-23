use jayzee_engine::replay_commands::Command;
use jayzee_engine::world::EngineWorld;

use super::rules::MobaRules;

const WAVE_PERIOD: i64 = 30 * 16;
const TICKS_PER_SECOND: f64 = 16.0;
const SIEGE_EVERY_WAVES: i64 = 7;
const SLOT_SPACING: i64 = 700;
const MELEE_RAISES: [i64; 3] = [849, 1759, 2669];
const RANGED_RAISES: [i64; 1] = [2669];
const FIX: i64 = 65536;
const SENTINEL_PREFIX: &str = "sentinel_";

struct Lane {
    name: &'static str,
    route: i32,
    melee: (i64, i64),
    ranged: (i64, i64),
}

pub(crate) fn lanes_of(owner: u8) -> Option<[Lane; 3]> {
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

struct Spec {
    base: &'static str,
    sup: &'static str,
    mega: Option<&'static str>,
    rax: &'static str,
}

fn specs_of(owner: u8) -> [Spec; 3] {
    if owner == 0 {
        [
            Spec { base: "sentinel_creep", sup: "sentinel_creep_super", mega: Some("sentinel_creep_mega"), rax: "melee" },
            Spec { base: "sentinel_creep_ranged", sup: "sentinel_creep_ranged_super", mega: Some("sentinel_creep_ranged_mega"), rax: "ranged" },
            Spec { base: "sentinel_creep_siege", sup: "sentinel_creep_siege_super", mega: None, rax: "ranged" },
        ]
    } else {
        [
            Spec { base: "creep", sup: "creep_super", mega: Some("creep_mega"), rax: "melee" },
            Spec { base: "creep_ranged", sup: "creep_ranged_super", mega: Some("creep_ranged_mega"), rax: "ranged" },
            Spec { base: "creep_siege", sup: "creep_siege_super", mega: None, rax: "ranged" },
        ]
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
    pub x: i64,
    pub y: i64,
}

#[derive(Clone)]
pub struct Barracks {
    pub unit: usize,
    pub owner: u8,
    pub rax: &'static str,
    pub x: i64,
    pub y: i64,
}

#[derive(Default)]
pub struct State {
    pub spawners: Vec<Spawner>,
    pub barracks: Vec<Barracks>,
}

pub(crate) fn kind_name(w: &EngineWorld, u: usize) -> String {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default()
}

pub(crate) fn shared_kind(kind: &str) -> &str {
    kind.strip_prefix(SENTINEL_PREFIX).unwrap_or(kind)
}

pub(crate) fn ruled_kind(live: bool, kind: &str) -> &str {
    if live { shared_kind(kind) } else { kind }
}

pub(crate) fn lane_of_spawn(owner: u8, x: i64, y: i64) -> Option<&'static str> {
    let lanes = lanes_of(owner)?;
    let mut best: Option<(&'static str, i64)> = None;
    for lane in &lanes {
        for (rx, ry) in [lane.melee, lane.ranged] {
            let (dx, dy) = (i64::from(milli(rx)) - x, i64::from(milli(ry)) - y);
            let d = dx * dx + dy * dy;
            if best.is_none_or(|(_, bd)| d < bd) {
                best = Some((lane.name, d));
            }
        }
    }
    best.map(|(name, _)| name)
}

pub fn register(rules: &mut MobaRules, w: &EngineWorld, unit: usize) {
    let kind = kind_name(w, unit);
    let lane = match kind.as_str() {
        "lane_spawner_top" => "top",
        "lane_spawner_mid" => "mid",
        "lane_spawner_bot" => "bot",
        _ => "",
    };
    if !lane.is_empty() {
        let route = match lane { "top" => 1, "mid" => 2, _ => 3 };
        let (x, y) = (i64::from(w.pos_x[unit]), i64::from(w.pos_y[unit]));
        rules.waves.spawners.push(Spawner { unit, owner: w.player[unit], route, lane, due: 1, x, y });
        return;
    }
    let rax = match kind.as_str() {
        "barracks_melee" | "barracks_melee_scourge" => "melee",
        "barracks_ranged" | "barracks_ranged_scourge" => "ranged",
        _ => return,
    };
    let (x, y) = (i64::from(w.pos_x[unit]), i64::from(w.pos_y[unit]));
    rules.waves.barracks.push(Barracks { unit, owner: w.player[unit], rax, x, y });
}

fn lane_of_barracks(rules: &MobaRules, owner: u8, x: i64, y: i64) -> Option<&'static str> {
    let mut best: Option<(&'static str, i64)> = None;
    for s in rules.waves.spawners.iter().filter(|s| s.owner == owner) {
        let d = (s.x - x) * (s.x - x) + (s.y - y) * (s.y - y);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((s.lane, d));
        }
    }
    best.map(|(lane, _)| lane)
}

fn enemy_barracks_dead(rules: &MobaRules, w: &EngineWorld, owner: u8, lane: &str, rax: &str) -> bool {
    rules.waves.barracks.iter().any(|b| {
        b.owner != owner && b.rax == rax && lane_of_barracks(rules, b.owner, b.x, b.y) == Some(lane) && w.alive[b.unit] == 0
    })
}

fn all_enemy_barracks_dead(rules: &MobaRules, w: &EngineWorld, owner: u8) -> bool {
    let mut any = false;
    for b in rules.waves.barracks.iter().filter(|b| b.owner != owner) {
        if w.alive[b.unit] != 0 {
            return false;
        }
        any = true;
    }
    any
}

fn kind_for(rules: &MobaRules, w: &EngineWorld, spec: &Spec, owner: u8, lane: &str) -> &'static str {
    if let Some(mega) = spec.mega {
        if all_enemy_barracks_dead(rules, w, owner) {
            return mega;
        }
    }
    if enemy_barracks_dead(rules, w, owner, lane, spec.rax) {
        return spec.sup;
    }
    spec.base
}

fn spawn_wave(rules: &mut MobaRules, w: &EngineWorld, s: &Spawner) {
    let Some(lanes) = lanes_of(s.owner) else { return };
    let Some(lane) = lanes.iter().find(|l| l.name == s.lane) else { return };
    let now = i64::from(w.ticks);
    let seconds = now as f64 / TICKS_PER_SECOND;
    let melee_count = 3 + raised(seconds, &MELEE_RAISES);
    let ranged_count = 1 + raised(seconds, &RANGED_RAISES);
    let specs = specs_of(s.owner);
    let index = |name: &str| w.cat.unit_index(name).map(|k| k as u32);
    for i in 0..melee_count {
        let kind = kind_for(rules, w, &specs[0], s.owner, s.lane);
        if let Some(k) = index(kind) {
            rules.queued.push(Command::Spawn { handle: 0, index: k, x: milli(lane.melee.0 + i * SLOT_SPACING), y: milli(lane.melee.1), owner: s.owner, route: s.route });
        }
    }
    for i in 0..ranged_count {
        let kind = kind_for(rules, w, &specs[1], s.owner, s.lane);
        if let Some(k) = index(kind) {
            rules.queued.push(Command::Spawn { handle: 0, index: k, x: milli(lane.ranged.0 + i * SLOT_SPACING), y: milli(lane.ranged.1), owner: s.owner, route: s.route });
        }
    }
    let wave = now / WAVE_PERIOD + 1;
    if wave % SIEGE_EVERY_WAVES == 0 {
        for i in 0..ranged_count {
            let kind = kind_for(rules, w, &specs[2], s.owner, s.lane);
            if let Some(k) = index(kind) {
                rules.queued.push(Command::Spawn { handle: 0, index: k, x: milli(lane.ranged.0 + (ranged_count + i) * SLOT_SPACING), y: milli(lane.ranged.1), owner: s.owner, route: s.route });
            }
        }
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

#[cfg(test)]
mod tests {
    use super::super::rules::Pack;
    use super::super::witness::{BOTA, MOBA};
    use super::super::{announce, early_speed, protection, redirect, spells, stats, turn_rates};
    use super::*;
    use jayzee_engine::adapter::load_native;

    fn kinds_of(image: &[u8], rules: &str) -> Vec<String> {
        let w = load_native(image, rules, 1024).expect("the pack loads");
        w.cat.units.iter().map(|unit| w.cat.name(unit.name).to_owned()).collect()
    }

    #[test]
    fn every_rule_that_names_a_creep_or_a_barracks_names_the_one_of_the_other_side() {
        for (pack, files) in [(Pack::Moba, &MOBA), (Pack::Bota, &BOTA)] {
            let kinds = kinds_of(files.image, files.rules);
            let creeps: Vec<&str> = kinds.iter().filter_map(|kind| kind.strip_prefix(SENTINEL_PREFIX)).collect();
            assert_eq!(creeps.len(), 9, "{creeps:?}");
            for scourge in creeps {
                assert!(kinds.iter().any(|kind| kind == scourge), "{scourge}");
                let sentinel = format!("{SENTINEL_PREFIX}{scourge}");
                assert!(stats::is_lane_creep(true, scourge), "{scourge}");
                let rules_for = |kind: &str| {
                    (
                        stats::is_lane_creep(true, kind),
                        redirect::turns_on_attackers(true, kind),
                        turn_rates::turn_rate(pack, ruled_kind(true, kind)),
                        early_speed::is_wave_kind(kind),
                        early_speed::upgrade_names(kind),
                    )
                };
                assert_eq!(rules_for(&sentinel), rules_for(scourge), "{sentinel}");
                assert_eq!(ruled_kind(false, &sentinel), sentinel, "a recorded match keeps the kind as it was named");
            }
            let barracks: Vec<&str> = kinds.iter().filter_map(|kind| kind.strip_suffix("_scourge")).collect();
            assert_eq!(barracks.len(), 2, "{barracks:?}");
            for sentinel in barracks {
                let scourge = format!("{sentinel}_scourge");
                for kind in [sentinel, scourge.as_str()] {
                    assert!(announce::BARRACKS.contains(&kind) && spells::LIVING_ARMOR_STRUCTURES.contains(&kind), "{kind}");
                    assert!(protection::barracks_gold(kind).is_some(), "{kind}");
                }
                assert_eq!(protection::barracks_gold(sentinel), protection::barracks_gold(&scourge));
            }
        }
    }

    #[test]
    fn the_creeps_of_both_sides_turn_at_one_rate_in_a_live_match() {
        use super::super::units::fixture;
        use super::super::{game::Game, unit_rules};
        for live in [true, false] {
            let mut w = fixture::drafted(&[0]);
            let creeps = [("sentinel_creep", 0), ("creep", 1)].map(|(kind, player)| fixture::spawn_at_hero(&mut w, player, kind));
            let before = creeps.map(|unit| w.turn_step[unit]);
            let mut r = MobaRules { live, ..MobaRules::default() };
            for unit in creeps {
                unit_rules::on_spawned(&mut Game { w: &mut w, r: &mut r }, unit);
            }
            assert_ne!(w.turn_step[creeps[1]], before[1]);
            assert_eq!(w.turn_step[creeps[0]] == w.turn_step[creeps[1]], live, "live {live}");
        }
    }
}
