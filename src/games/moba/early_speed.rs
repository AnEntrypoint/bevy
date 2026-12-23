use jayzee_engine::replay_commands::Command;
use jayzee_engine::spell::S_SPEED_PCT;
use jayzee_engine::world::EngineWorld;

use super::rules::MobaRules;
use super::waves;

const EARLY_LANE_UNTIL_TICKS: i64 = 329 * 16;
const EARLY_LANE_TICKS: i32 = 15 * 16;
const UPGRADE_PERIOD_TICKS: i64 = 450 * 16;
const WAVE_CREEP_KINDS: [&str; 8] = [
    "creep", "creep_super", "creep_mega", "creep_ranged", "creep_ranged_super", "creep_ranged_mega", "creep_siege", "creep_siege_super",
];

pub(super) fn is_wave_kind(kind: &str) -> bool {
    let base = waves::shared_kind(kind);
    WAVE_CREEP_KINDS.contains(&base)
}

pub(super) fn upgrade_names(kind: &str) -> Option<&'static [&'static str]> {
    let base = waves::shared_kind(kind);
    match base {
        "creep" => Some(&["creep_up_dmg_1", "creep_up_hp_10"]),
        "creep_super" => Some(&["creep_up_dmg_2", "creep_up_hp_19"]),
        "creep_ranged" => Some(&["creep_up_dmg_2", "creep_up_hp_10"]),
        "creep_ranged_super" => Some(&["creep_up_dmg_3", "creep_up_hp_18"]),
        _ => None,
    }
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

fn apply_upgrades(rules: &mut MobaRules, unit: usize, names: &[&str], steps: i64) {
    for _ in 0..steps {
        for name in names {
            rules.queued.push(Command::ApplyResearch { name: (*name).to_owned(), unit });
        }
    }
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld, reused: &[usize]) {
    let level = i64::from(w.ticks) / UPGRADE_PERIOD_TICKS;
    if rules.upgraded_level != Some(level) {
        rules.upgraded_level = Some(level);
        let known: Vec<usize> = rules.upgraded.keys().copied().collect();
        for u in known {
            let at = rules.upgraded[&u];
            if at < level && w.alive[u] != 0 {
                if let Some(names) = upgrade_names(&waves::kind_name(w, u)) {
                    apply_upgrades(rules, u, names, level - at);
                }
                rules.upgraded.insert(u, level);
            }
        }
    }
    let early = i64::from(w.ticks) < EARLY_LANE_UNTIL_TICKS;
    for u in reused.iter().copied().chain(rules.early_next..w.n) {
        let kind = waves::kind_name(w, u);
        if is_wave_kind(&kind) && early {
            let owner = w.player[u];
            if owner <= 1 {
                let (x, y) = (i64::from(w.pos_x[u]), i64::from(w.pos_y[u]));
                if let Some(lane) = waves::lane_of_spawn(owner, x, y) {
                    let pct = lane_pct(owner, lane);
                    if pct != 0 {
                        rules.queued.push(Command::TimedStat { unit: u, code: S_SPEED_PCT, delta: pct, ticks: EARLY_LANE_TICKS, key: -1 });
                    }
                }
            }
        }
        if let Some(names) = upgrade_names(&kind) {
            apply_upgrades(rules, u, names, level);
            rules.upgraded.insert(u, level);
        }
    }
    rules.early_next = w.n;
}