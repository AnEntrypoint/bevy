use crate::engine::replay_commands::Command;
use crate::engine::spell::S_SPEED_PCT;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;
use super::waves;

const EARLY_LANE_UNTIL_TICKS: i64 = 329 * 16;
const EARLY_LANE_TICKS: i32 = 15 * 16;
const WAVE_CREEP_KINDS: [&str; 8] = [
    "creep", "creep_super", "creep_mega", "creep_ranged", "creep_ranged_super", "creep_ranged_mega", "creep_siege", "creep_siege_super",
];

fn is_wave_kind(kind: &str) -> bool {
    let base = kind.strip_prefix("sentinel_").unwrap_or(kind);
    WAVE_CREEP_KINDS.contains(&base)
}

fn lane_pct(owner: u8, lane: &str) -> i32 {
    match (owner, lane) {
        (0, "top") => -25,
        (0, "bot") => 25,
        (1, "top") => 25,
        (1, "bot") => -25,
        _ => 0,
    }
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let early = i64::from(w.ticks) < EARLY_LANE_UNTIL_TICKS;
    for u in rules.early_next..w.n {
        if !is_wave_kind(&waves::kind_name(w, u)) || !early {
            continue;
        }
        let owner = w.player[u];
        if owner > 1 {
            continue;
        }
        let (x, y) = (i64::from(w.pos_x[u]), i64::from(w.pos_y[u]));
        let Some(lane) = waves::lane_of_spawn(owner, x, y) else { continue };
        let pct = lane_pct(owner, lane);
        if pct != 0 {
            rules.queued.push(Command::TimedStat { unit: u, code: S_SPEED_PCT, delta: pct, ticks: EARLY_LANE_TICKS, key: -1 });
        }
    }
    rules.early_next = w.n;
    let note = "lanes: the upgrade loop for new units (apply_upgrades, lanes.lua on_tick) is not ported".to_owned();
    if !rules.unported.contains(&note) {
        rules.unported.push(note);
    }
}
