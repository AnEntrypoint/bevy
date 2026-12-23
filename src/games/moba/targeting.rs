use jayzee_engine::aggro::{aggro_target, class_override_of, Fired};
use jayzee_engine::combat::issue::strikes_on_move;
use jayzee_engine::combat::strike::{is_structure, strike_ready};
use jayzee_engine::combat::targeting::can_target;
use jayzee_engine::data::types::ACTION_USE_ABILITY;
use jayzee_engine::native_hooks::sight_of;
use jayzee_engine::replay_commands::Command;
use jayzee_engine::spell::{TARGET_UNIT, TARGET_UNIT_OR_POINT};
use jayzee_engine::status::{self, disarmed, invulnerable, stunned, PHYSICAL_IMMUNE, TAUNT};
use jayzee_engine::world::EngineWorld;

use super::redirect;
use super::rules::{rule, MobaRules};

const NO_UNIT: i32 = -1;
const HERO_KIND: u8 = 2;
const STRUCTURE_KIND: u8 = 1;
const PLAIN_KIND: u8 = 0;
const FINISH_PERCENT: i64 = 25;
const AGGRO_PRIORITY: &str = "aggro_priority";

const ORDER_MOVE: u8 = 0;
const FIX: i64 = 65536;

pub fn on_hit(rules: &mut MobaRules, w: &mut EngineWorld, attacker: usize, victim: usize) {
    redirect::aggro_redirect(rules, w, attacker, victim);
}

pub fn on_attacked(rules: &mut MobaRules, w: &EngineWorld, unit: usize) {
    let kind = w.order_kind[unit];
    let (dx, dy) = (i64::from(w.tgt_x[unit]) - i64::from(w.pos_x[unit]), i64::from(w.tgt_y[unit]) - i64::from(w.pos_y[unit]));
    if kind == ORDER_MOVE && dx * dx + dy * dy > FIX * FIX {
        return;
    }
    if let Some(target) = nearest_enemy(w, unit) {
        rules.redirect.auto.insert(unit, target as i32);
        rules.queued.push(Command::Attack { unit, target });
    }
}

fn nearest_enemy(w: &EngineWorld, unit: usize) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (j, d2) in reach(w, unit, w.range_q[unit]) {
        if best.is_none_or(|(_, bd)| d2 < bd) {
            best = Some((j, d2));
        }
    }
    best.map(|(target, _)| target)
}

pub fn on_behaviour(rules: &mut MobaRules, w: &EngineWorld, fired: &Fired) {
    let unit = fired.unit as usize;
    if fired.action != ACTION_USE_ABILITY || w.alive[unit] == 0 {
        return;
    }
    let Ok(slot) = usize::try_from(fired.slot) else { return };
    let enemy = match fired.target_kind {
        TARGET_UNIT | TARGET_UNIT_OR_POINT => nearest_enemy(w, unit),
        _ => None,
    };
    if fired.target_kind == TARGET_UNIT && enemy.is_none() {
        return;
    }
    let target = enemy.map_or(NO_UNIT, |enemy| enemy as i32);
    rules.queued.push(Command::Cast { unit, slot, target, x: w.pos_x[unit], y: w.pos_y[unit] });
}

pub(crate) fn hostile_pair(w: &EngineWorld, a: u8, b: u8) -> bool {
    jayzee_engine::combat::targeting::hostile(w, a, b)
}

fn alive(w: &EngineWorld, u: i32) -> bool {
    usize::try_from(u).ok().is_some_and(|k| k < w.n && w.alive[k] != 0)
}

fn kind_of(w: &EngineWorld, u: usize) -> u8 {
    let hero = if w.is_attributed(u) { HERO_KIND } else { PLAIN_KIND };
    let structure = if is_structure(w, u) { STRUCTURE_KIND } else { PLAIN_KIND };
    hero + structure
}

fn can_target_pair(w: &EngineWorld, i: usize, j: usize) -> bool {
    if !can_target(w, i, j, true, true) {
        return false;
    }
    let (visible, detected) = sight_of(w, w.player[i], j);
    can_target(w, i, j, visible, detected)
}

pub(crate) fn can_strike_pair(w: &EngineWorld, i: usize, j: usize) -> bool {
    if stunned(w, i) || disarmed(w, i) {
        return false;
    }
    let (visible, detected) = sight_of(w, w.player[i], j);
    strike_ready(w, i, j, visible, detected)
}

fn reach(w: &EngineWorld, unit: usize, range: i32) -> Vec<(usize, i64)> {
    let r = i64::from(range.max(0));
    let r2 = r * r;
    let (ux, uy) = (i64::from(w.pos_x[unit]), i64::from(w.pos_y[unit]));
    let mut pairs = Vec::new();
    for j in 0..w.n {
        let (dx, dy) = (i64::from(w.pos_x[j]) - ux, i64::from(w.pos_y[j]) - uy);
        let d2 = dx * dx + dy * dy;
        if d2 <= r2 && can_target_pair(w, unit, j) {
            pairs.push((j, d2));
        }
    }
    pairs
}

pub(crate) fn within(w: &EngineWorld, a: usize, b: usize, range: i32) -> bool {
    let (dx, dy) = (i64::from(w.pos_x[a]) - i64::from(w.pos_x[b]), i64::from(w.pos_y[a]) - i64::from(w.pos_y[b]));
    let r = i64::from(range);
    dx * dx + dy * dy <= r * r
}

fn threat_rank(w: &EngineWorld, unit: usize, candidate: usize) -> i64 {
    let attacking = w.attack_order[candidate] == unit as i32 || w.strike_target[candidate] == unit as i32;
    let finishable = i64::from(w.hp[candidate]) * 100 <= i64::from(w.hp_max[candidate]) * FINISH_PERCENT;
    let caster = w.energy[candidate] > 0;
    i64::from(if attacking { 0 } else { 4 }) + i64::from(if finishable { 0 } else { 2 }) + i64::from(if caster { 0 } else { 1 })
}

fn class_order(forced: Option<u8>, attacker: u8, candidate: u8, aggro_target: bool, priority: i64) -> u8 {
    if let Some(c) = forced {
        return c;
    }
    if priority != 1 || attacker & HERO_KIND != 0 {
        return 0;
    }
    let candidate_hero = candidate & HERO_KIND != 0;
    if attacker & STRUCTURE_KIND != 0 {
        if aggro_target {
            0
        } else if candidate == PLAIN_KIND {
            1
        } else if candidate_hero {
            2
        } else {
            3
        }
    } else if candidate == PLAIN_KIND {
        0
    } else if candidate_hero {
        1
    } else {
        2
    }
}

fn best_in_reach(w: &EngineWorld, unit: usize, range: i32, aggro: i32, threat: bool, priority: i64) -> i32 {
    let forced = class_override_of(w, unit);
    let attacker = kind_of(w, unit);
    let mut best = NO_UNIT;
    let mut best_class: Option<u8> = None;
    let mut best_rank = 0;
    let mut best_d2 = 0;
    for (j, d2) in reach(w, unit, range) {
        let class = class_order(forced, attacker, kind_of(w, j), aggro == j as i32, priority);
        let rank = if threat { threat_rank(w, unit, j) } else { 0 };
        let better = match best_class {
            None => true,
            Some(bc) => {
                class < bc
                    || (class == bc
                        && (rank < best_rank || (rank == best_rank && (d2 < best_d2 || (d2 == best_d2 && (j as i32) < best)))))
            }
        };
        if better {
            best = j as i32;
            best_class = Some(class);
            best_rank = rank;
            best_d2 = d2;
        }
    }
    best
}

pub fn best_in_range(w: &EngineWorld, unit: usize, range: i32) -> Option<usize> {
    usize::try_from(best_in_reach(w, unit, range, aggro_target(w, unit), true, rule(w, AGGRO_PRIORITY))).ok()
}

fn strike_lands(w: &EngineWorld, j: usize) -> bool {
    status::status_left(w, j, PHYSICAL_IMMUNE) == 0 && !invulnerable(w, j) && w.response_keep.get(j).copied().unwrap_or(100) != 0
}

fn taunter(w: &EngineWorld, unit: usize) -> Option<usize> {
    if status::status_left(w, unit, TAUNT) <= 0 {
        return None;
    }
    usize::try_from(w.spell.taunter[unit]).ok().filter(|&t| t < w.n && w.alive[t] != 0)
}

fn strike_choice(rules: &mut MobaRules, w: &EngineWorld, unit: usize, priority: i64) -> i32 {
    let damage = w.damage[unit];
    let range = w.range_q[unit];
    if damage <= 0 {
        return NO_UNIT;
    }
    if let Some(t) = taunter(w, unit) {
        if within(w, unit, t, range) && can_target_pair(w, unit, t) {
            return t as i32;
        }
    }
    let ordered = w.attack_order[unit];
    if alive(w, ordered) && can_target_pair(w, unit, ordered as usize) {
        return ordered;
    }
    let last = w.strike_target[unit];
    let died_at = rules.died_at.get(&(last as usize)).copied().unwrap_or(-1);
    let picked_at = rules.picked_at.get(&unit).copied().unwrap_or(0);
    let last_died_since_picked = last >= 0 && died_at >= picked_at;
    if alive(w, last) && !last_died_since_picked && can_strike_pair(w, unit, last as usize) && can_target_pair(w, unit, last as usize) {
        return last;
    }
    let pick = best_in_reach(w, unit, range, aggro_target(w, unit), strikes_on_move(w, unit), priority);
    if pick >= 0 {
        rules.picked_at.insert(unit, i64::from(w.ticks));
    }
    pick
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let priority = rule(w, AGGRO_PRIORITY);
    redirect::settle_all(rules, w);
    for u in 0..w.n {
        if w.alive[u] == 0 {
            continue;
        }
        if w.is_attributed(u) {
            redirect::note_attack_order(rules, w, u);
        }
        let mut target = strike_choice(rules, w, u, priority);
        if w.order_kind[u] == ORDER_ATTACK_MOVE || w.order_kind[u] == ORDER_PATROL {
            if target >= 0 && !strike_lands(w, target as usize) {
                target = NO_UNIT;
            }
            let hold = target >= 0 && can_strike_pair(w, u, target as usize);
            rules.queued.push(Command::SetHoldOverride { unit: u, hold: Some(hold) });
        }
        rules.queued.push(Command::SetStrike { unit: u, target });
    }
}

const ORDER_ATTACK_MOVE: u8 = 2;
const ORDER_PATROL: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::WHOLE;
    use crate::games::moba::rules::Pack;
    use crate::games::moba::spells::field::Field;
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::fixed::from_int;
    use jayzee_engine::native_hooks::{unit_detected, visible_to};
    use jayzee_engine::seam::Engine;

    fn world() -> EngineWorld {
        let image = include_bytes!("../../../testdata/moba/moba.osdt");
        let rules = include_str!("../../../testdata/moba/attr_rules.txt");
        let mut w = load_native(image, rules, 1024).expect("moba loads");
        for _ in 0..4 {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        w
    }

    #[test]
    fn neutral_creeps_and_roshan_answer_an_attack_with_their_ability() {
        const ANSWER_TICKS: usize = 8;
        let answers = [
            ("neutral_centaur_khan", "creep_war_stomp"),
            ("neutral_furbolg_ursa_warrior", "creep_thunder_clap_furbolg"),
            ("neutral_satyr_hellcaller", "creep_shockwave"),
            ("neutral_big_thunder_lizard", "creep_frenzy"),
            ("roshan", "creep_roshan_slam"),
        ];
        for (pack, heroes) in [(Pack::Moba, ["sven", "axe"]), (Pack::Bota, ["willie", "lankdad"])] {
            for (kind, ability) in answers {
                let mut f = Field::in_pack(pack, heroes[0], heroes[1]);
                let hero = f.caster;
                f.toughen(hero);
                let (x, y) = f.game().position(hero);
                let creep = f.game().spawn_neutral(kind, x + WHOLE, y, None).expect("the creep spawns");
                let cooldown = |f: &mut Field| f.game().unit_abilities(creep).into_iter().find(|row| row.name == ability).expect("the creep has the ability").cooldown;
                assert_eq!(cooldown(&mut f), 0, "{kind}");
                let answered = (0..ANSWER_TICKS).any(|_| {
                    f.w.hurt_typed(creep, from_int(5), hero as i32);
                    Engine::tick(&mut f.w, &[]).expect("tick");
                    f.r.on_tick(&mut f.w);
                    cooldown(&mut f) > 0
                });
                assert!(answered, "{kind} never used {ability}");
                assert!(f.w.take_fired().is_empty(), "every fired behaviour is taken in its tick");
            }
        }
    }

    #[test]
    fn the_quick_choice_of_targets_equals_the_full_one_with_cloaks_and_detectors() {
        let mut w = world();
        let kinds: Vec<usize> = (0..w.n).filter(|&u| w.alive[u] != 0).map(|u| w.type_of[u] as usize).collect();
        let cloaked = kinds[0];
        let (mut allowed, mut unseen, mut found) = (0, 0, 0);
        for detector in [0, 400_000] {
            for (kind, ext) in w.cat.unit_ext.iter_mut().enumerate() {
                if kind == cloaked {
                    ext.cloak |= 1;
                } else {
                    ext.detector_radius = detector;
                }
            }
            for i in 0..w.n {
                for j in 0..w.n {
                    let player = w.player[i];
                    let (visible, detected) = (visible_to(&w, player, j), unit_detected(&w, player, j));
                    let full = can_target(&w, i, j, visible, detected);
                    assert_eq!(can_target_pair(&w, i, j), full, "{i} at {j}, detectors reach {detector}");
                    let strikes = !stunned(&w, i) && !disarmed(&w, i) && strike_ready(&w, i, j, visible, detected);
                    assert_eq!(can_strike_pair(&w, i, j), strikes, "{i} strikes {j}, detectors reach {detector}");
                    allowed += u32::from(full);
                    if can_target(&w, i, j, true, true) && w.type_of[j] as usize == cloaked {
                        unseen += u32::from(!detected);
                        found += u32::from(detected);
                    }
                }
            }
        }
        assert!(allowed > 0 && unseen > 0 && found > 0, "{allowed} allowed, {unseen} cloaked pairs unseen, {found} detected");
    }
}
