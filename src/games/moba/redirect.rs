use std::collections::BTreeMap;

use jayzee_engine::acquire::acquire_of;
use jayzee_engine::aggro::aggro_target;
use jayzee_engine::combat::targeting::hostile;
use jayzee_engine::native_hooks::visible_to;
use jayzee_engine::replay_commands::Command;
use jayzee_engine::status::is_illusion;
use jayzee_engine::world::EngineWorld;

use super::rules::{rule, MobaRules};
use super::targeting::within;
use super::waves;

const TICKS_PER_SECOND: i64 = 16;
const FIX: i64 = 65536;
const AGGRO_RADIUS: i64 = 500 * FIX / 64;
const NO_UNIT: i32 = -1;
const AGGRO_KINDS: [&str; 10] = [
    "tower", "tower_t2", "tower_t3", "tower_t4", "creep", "creep_super", "creep_mega", "creep_ranged", "creep_ranged_super", "creep_ranged_mega",
];

pub(super) fn turns_on_attackers(live: bool, kind: &str) -> bool {
    AGGRO_KINDS.contains(&waves::ruled_kind(live, kind))
}

#[derive(Clone, Copy)]
pub struct Entry {
    pub hero: usize,
    pub kind: u8,
    pub x: i32,
    pub y: i32,
    pub engaged: bool,
}

#[derive(Default)]
pub struct State {
    pub seen: BTreeMap<usize, i32>,
    pub holds: BTreeMap<usize, (usize, i64)>,
    pub redirected: BTreeMap<usize, Entry>,
    pub auto: BTreeMap<usize, i32>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { seen, holds, redirected, auto } = self;
        seen.remove(&unit);
        auto.remove(&unit);
        for aimed in seen.values_mut().chain(auto.values_mut()).filter(|aimed| **aimed == unit as i32) {
            *aimed = NO_UNIT;
        }
        holds.retain(|&victim, &mut (holder, _)| victim != unit && holder != unit);
        redirected.retain(|&held, entry| held != unit && entry.hero != unit);
    }
}

fn alive(w: &EngineWorld, i: i32) -> bool {
    usize::try_from(i).ok().is_some_and(|k| k < w.n && w.alive[k] != 0)
}

fn creep_owned(w: &EngineWorld, u: usize) -> bool {
    !w.is_attributed(u) && w.player[u] < 2
}

fn hold_active(rules: &MobaRules, w: &EngineWorld, victim: usize, now: i64) -> bool {
    rules.redirect.holds.get(&victim).is_some_and(|&(holder, until)| now < until && alive(w, holder as i32))
}

pub(crate) fn aggro_redirect(rules: &mut MobaRules, w: &mut EngineWorld, attacker: usize, victim: usize) {
    if attacker == victim || rule(w, "aggro_priority") != 1 {
        return;
    }
    if !w.is_attributed(victim) || creep_owned(w, attacker) {
        return;
    }
    let side = w.player[attacker];
    let now = i64::from(w.ticks);
    if hold_active(rules, w, victim, now) {
        return;
    }
    let hold_ticks = rule(w, "aggro_hold_s") * TICKS_PER_SECOND;
    rules.redirect.holds.insert(victim, (attacker, now + hold_ticks));
    let (ax, ay) = (i64::from(w.pos_x[attacker]), i64::from(w.pos_y[attacker]));
    for u in 0..w.n {
        if w.alive[u] == 0 {
            continue;
        }
        let (dx, dy) = (i64::from(w.pos_x[u]) - ax, i64::from(w.pos_y[u]) - ay);
        if dx * dx + dy * dy > AGGRO_RADIUS * AGGRO_RADIUS {
            continue;
        }
        let kind = waves::kind_name(w, u);
        if turns_on_attackers(rules.live, &kind) && creep_owned(w, u) && hostile(w, w.player[u], side) && aggro_target(w, u) < 0 {
            rules.emit(w, Command::SetAggro { unit: u, target: attacker, hold: hold_ticks as u32 });
            let entry = Entry { hero: attacker, kind: w.order_kind[u], x: w.tgt_x[u], y: w.tgt_y[u], engaged: false };
            rules.redirect.redirected.insert(u, entry);
            rules.queued.push(Command::Attack { unit: u, target: attacker });
        }
    }
}

fn settle(rules: &mut MobaRules, w: &mut EngineWorld, u: usize) {
    let Some(mut entry) = rules.redirect.redirected.get(&u).copied() else { return };
    if w.alive[u] == 0 || !alive(w, entry.hero as i32) {
        rules.redirect.redirected.remove(&u);
        return;
    }
    let ordered = w.attack_order[u];
    if ordered == entry.hero as i32 {
        entry.engaged = true;
    }
    let acquire = i64::from(acquire_of(w, u)) * FIX / 1000;
    let idle_away = entry.engaged && ordered < 0 && !within(w, u, entry.hero, acquire as i32);
    rules.redirect.redirected.insert(u, entry);
    if aggro_target(w, u) >= 0 && !idle_away {
        return;
    }
    rules.redirect.redirected.remove(&u);
    rules.emit(w, Command::Kind { unit: u, kind: entry.kind, x: entry.x, y: entry.y });
}

pub fn settle_all(rules: &mut MobaRules, w: &mut EngineWorld) {
    for u in 0..w.n {
        settle(rules, w, u);
    }
}

pub fn note_attack_order(rules: &mut MobaRules, w: &mut EngineWorld, hero: usize) {
    let ordered = w.attack_order[hero];
    let previous = rules.redirect.seen.get(&hero).copied().unwrap_or(NO_UNIT);
    rules.redirect.seen.insert(hero, ordered);
    if ordered < 0 || ordered == previous || rules.redirect.auto.get(&hero) == Some(&ordered) {
        return;
    }
    let j = ordered as usize;
    if j >= w.n {
        return;
    }
    if w.is_attributed(j) && !is_illusion(w, j) && hostile(w, w.player[hero], w.player[j]) && visible_to(w, w.player[j], hero) {
        aggro_redirect(rules, w, hero, j);
    }
}

#[cfg(test)]
mod tests {
    use super::super::units::fixture;
    use super::*;

    fn creep_turns_on_the_attacker(live: bool, side: u8, kind: &str) -> bool {
        let mut w = fixture::drafted(&[0, 1]);
        let mut rules = MobaRules { live, ..MobaRules::default() };
        let (victim, attacker) = (fixture::hero(&w, side), fixture::hero(&w, 1 - side));
        let index = w.cat.unit_index(kind).expect("a kind of the catalogue") as u32;
        let (x, y) = (w.pos_x[attacker], w.pos_y[attacker]);
        let creep = w.spawn_for(side, index, x, y).expect("room for a creep");
        aggro_redirect(&mut rules, &mut w, attacker, victim);
        aggro_target(&w, creep) == attacker as i32
    }

    #[test]
    fn the_creeps_of_both_sides_turn_on_a_hero_that_attacks_their_hero() {
        for (side, kind) in [(0, "sentinel_creep"), (0, "sentinel_creep_ranged"), (1, "creep"), (1, "creep_ranged")] {
            assert!(creep_turns_on_the_attacker(true, side, kind), "{kind}");
        }
        assert!(!creep_turns_on_the_attacker(false, 0, "sentinel_creep"), "the recorded matches keep the rule they were recorded with");
    }
}
