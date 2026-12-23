use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS, WHOLE};
use super::trigger_spells::{move_stat, ranked};

const S_DAMAGE: usize = 0;
const S_SPEED_PCT: usize = 19;
const PHYSICAL: i64 = 1;
const MAGICAL: i64 = 2;

const BACKTRACK_ABILITY: &str = "faceless_void_backtrack";
const BACKTRACK_CHANCE_BASE: i64 = 5;
const BACKTRACK_CHANCE_PER_RANK: i64 = 5;

const PRESS_ABILITY: &str = "legion_commander_press_the_attack";
const PRESS_DISPELLED: [&str; 9] = ["stun", "slow", "silence", "root", "taunt", "hex", "disarm", "mute", "break"];

const ODDS_ABILITY: &str = "legion_commander_overwhelming_odds";
const ODDS_RADIUS: i64 = 5547;
const ODDS_BASE: i64 = 40;
const ODDS_UNIT_BASE: i64 = 12;
const ODDS_UNIT_PER_RANK: i64 = 2;
const ODDS_HERO_BASE: i64 = 5;
const ODDS_HERO_PER_RANK: i64 = 15;
const ODDS_MOVE_PER_HERO: i64 = 9;
const ODDS_MOVE_PER_UNIT: i64 = 3;
const ODDS_TICKS: i64 = 7 * TICKS;

const DUEL_ABILITY: &str = "legion_commander_duel";
const DUEL_TICKS: [i64; 3] = [64, 76, 88];
const DUEL_BONUS: [i64; 3] = [10, 14, 18];

const NOVA_ABILITY: &str = "leshrac_pulse_nova";
const NOVA_RADIUS: i64 = 7422;
const NOVA_DAMAGE: [i64; 3] = [100, 130, 160];
const NOVA_SCEPTER_DAMAGE: [i64; 3] = [160, 190, 220];
const NOVA_MANA_PER_RANK: i64 = 20;
const NOVA_MAX_RANK: i64 = 3;
const NOVA_PULSE_TICKS: i64 = TICKS;

const WALK_ABILITY: &str = "faceless_void_time_walk";
const WALK_KINDS: [&str; 2] = ["faceless_void", "finger_dan"];
const WALK_RADIUS: i64 = 5078;
const WALK_SLOW_MULTIPLIER: [i64; 4] = [52429, 45875, 39322, 32768];
const WALK_SLOW_TICKS: i64 = 3 * TICKS;

const CALL_DOWN_ABILITY: &str = "gyrocopter_call_down";
const CALL_DOWN_RADIUS: i64 = 9375;
const CALL_DOWN_DELAY: i64 = 4 * TICKS + 1;
const CALL_DOWN_BONUS: i64 = 75;

const HOMING_ABILITY: &str = "gyrocopter_homing_missile";
const HOMING_WAIT_SECONDS: f64 = 3.0;
const HOMING_START_AHEAD: f64 = 150.0;
const HOMING_SPEED_BASE: f64 = 280.0;
const HOMING_SPEED_GROWTH: f64 = 20.0;
const HOMING_DISTANCE_CAP: f64 = 1750.0;
const HOMING_DAMAGE_PER_RANK: f64 = 125.0;
const HOMING_DAMAGE_FLOOR: i64 = 50;
const HOMING_STUN_SECONDS_BASE: f64 = 2.0;
const HOMING_STUN_SECONDS_PER_RANK: f64 = 0.2;
const UNITS_PER_CELL: f64 = 64.0;

const STORM_ABILITY: &str = "leshrac_lightning_storm";
const STORM_WINDOW_TICKS: i64 = 10;
const STORM_SLOW_TICKS: [i64; 4] = [11, 13, 14, 16];
const STORM_SLOW_MULTIPLIER: i64 = 16384;

const TIME_LOCK_ABILITY: &str = "faceless_void_time_lock";
const CHRONOSPHERE_ABILITY: &str = "faceless_void_chronosphere";
const CHRONOSPHERE_RADIUS: i64 = 7422;
const CHRONOSPHERE_TICKS: [i64; 3] = [64, 72, 80];
const TIME_LOCK_DAMAGE_BASE: i64 = 30;
const TIME_LOCK_DAMAGE_PER_RANK: i64 = 10;
const TIME_LOCK_HIT_WINDOW: i64 = 3;

const FLAK_ABILITY: &str = "gyrocopter_flak_cannon";
const FLAK_RADIUS: i64 = 15625;
const FLAK_ATTACKS_BASE: i64 = 3;
const FLAK_TICKS: i64 = 15 * TICKS;

const WRATH_ABILITY: &str = "furion_wrath_of_nature";
const WRATH_WINDOW_TICKS: i64 = 64;
const WRATH_BONUS: [i64; 3] = [15, 30, 50];

#[derive(Default)]
pub struct State {
    hasted: BTreeSet<usize>,
    duelling: BTreeSet<usize>,
    novas: BTreeSet<usize>,
    walker_types: Option<Vec<i32>>,
    walkers: BTreeMap<usize, (i64, i64)>,
    pending_calldowns: BTreeSet<usize>,
    flying: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { hasted, duelling, novas, walker_types: _, walkers, pending_calldowns, flying } = self;
        for units in [hasted, duelling, novas, pending_calldowns, flying] {
            units.remove(&unit);
        }
        walkers.remove(&unit);
    }
}

fn state<'s>(g: &'s mut Game<'_>) -> &'s mut State {
    &mut g.r.m.trigger_spells_hero
}

fn has_scepter(g: &Game, unit: usize) -> bool {
    g.upgrade_bits(unit) % 2 == 1
}

fn held(g: &Game, unit: usize, status: &str) -> bool {
    g.status_left(unit, status) > 0
}

fn foes_at(g: &Game, owner: u8, x: i64, y: i64, radius: i64) -> Vec<usize> {
    let mut found = g.units_near(x, y, milli(radius));
    found.retain(|&unit| g.alive(unit) && !g.is_structure(unit) && g.hostile(owner, g.owner(unit)));
    found
}

fn distance(ax: i64, ay: i64, bx: i64, by: i64) -> f64 {
    let (dx, dy) = ((bx - ax) as f64, (by - ay) as f64);
    (dx * dx + dy * dy).sqrt()
}

fn stored_unit(g: &Game, holder: usize, key: &str) -> Option<usize> {
    usize::try_from(g.counter(holder, key) - 1).ok()
}

fn backtrack_hit(g: &mut Game, victim: usize, dealt: i64) {
    if dealt <= 0 || !g.alive(victim) || !g.is_attributed(victim) {
        return;
    }
    let rank = g.rank_of(victim, BACKTRACK_ABILITY);
    if rank == 0 || held(g, victim, "break") {
        return;
    }
    if g.random(100) + 1 <= BACKTRACK_CHANCE_BASE + BACKTRACK_CHANCE_PER_RANK * rank {
        let restored = g.hp(victim) + dealt;
        g.set_hp(victim, restored);
    }
}

fn press_the_attack(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster).filter(|&target| g.alive(target)) else { return };
    for status in PRESS_DISPELLED {
        g.clear_status(target, status);
    }
    g.clear_dots(target);
    g.clear_timed_mods(target, 0);
}

fn set_odds_speed(g: &mut Game, unit: usize, amount: i64, due: i64) {
    move_stat(g, unit, S_SPEED_PCT, "odds_move", amount);
    g.set_counter(unit, "odds_due", due);
}

fn overwhelming_odds(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, ODDS_ABILITY);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let foes = foes_at(g, g.owner(caster), x, y, ODDS_RADIUS);
    let heroes = foes.iter().filter(|&&unit| g.is_hero(unit)).count() as i64;
    let others = foes.len() as i64 - heroes;
    let per_unit = ODDS_UNIT_BASE + ODDS_UNIT_PER_RANK * rank;
    let per_hero = ODDS_HERO_BASE + ODDS_HERO_PER_RANK * rank;
    let amount = ODDS_BASE * rank + per_unit * others + per_hero * heroes;
    for &unit in &foes {
        g.spell_damage(caster, unit, amount, MAGICAL);
    }
    let speed = ODDS_MOVE_PER_HERO * heroes + ODDS_MOVE_PER_UNIT * others;
    if speed > 0 {
        let due = g.ticks() + ODDS_TICKS;
        set_odds_speed(g, caster, speed, due);
        state(g).hasted.insert(caster);
    }
}

fn expire_odds(g: &mut Game) {
    let units: Vec<usize> = state(g).hasted.iter().copied().collect();
    for unit in units {
        if g.ticks() >= g.counter(unit, "odds_due") || !g.alive(unit) {
            set_odds_speed(g, unit, 0, 0);
            state(g).hasted.remove(&unit);
        }
    }
}

fn duel(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, DUEL_ABILITY);
    let (Some(ticks), Some(bonus)) = (ranked(&DUEL_TICKS, rank), ranked(&DUEL_BONUS, rank)) else { return };
    let Some(target) = g.cast_target(caster).filter(|&target| g.alive(target)) else { return };
    if g.counter(caster, "duel_foe") != 0 {
        return;
    }
    let due = g.ticks() + ticks;
    g.set_counter(caster, "duel_foe", target as i64 + 1);
    g.set_counter(caster, "duel_due", due);
    g.set_counter(caster, "duel_bonus", bonus);
    state(g).duelling.insert(caster);
}

fn end_duel(g: &mut Game, caster: usize, foe_alive: bool) {
    let bonus = g.counter(caster, "duel_bonus");
    g.set_counter(caster, "duel_foe", 0);
    g.set_counter(caster, "duel_due", 0);
    g.set_counter(caster, "duel_bonus", 0);
    state(g).duelling.remove(&caster);
    if g.alive(caster) && !foe_alive {
        g.add_stat(caster, S_DAMAGE, bonus);
        let won = g.counter(caster, "duel_won") + bonus;
        g.set_counter(caster, "duel_won", won);
    }
}

fn tick_duels(g: &mut Game) {
    let casters: Vec<usize> = state(g).duelling.iter().copied().collect();
    for caster in casters {
        let foe = stored_unit(g, caster, "duel_foe").filter(|&foe| g.alive(foe));
        let running = g.alive(caster) && g.ticks() < g.counter(caster, "duel_due");
        match foe.filter(|_| running) {
            Some(foe) => {
                let (foe_x, foe_y) = g.position(foe);
                let (own_x, own_y) = g.position(caster);
                g.cmd_order(caster, foe_x, foe_y);
                g.cmd_order(foe, own_x, own_y);
            }
            None => end_duel(g, caster, foe.is_some()),
        }
    }
}

fn stop_nova(g: &mut Game, unit: usize) {
    g.set_counter(unit, "nova_on", 0);
    state(g).novas.remove(&unit);
}

fn pulse_nova(g: &mut Game, caster: usize) {
    if g.counter(caster, "nova_on") == 1 {
        stop_nova(g, caster);
    } else {
        g.set_counter(caster, "nova_on", 1);
        state(g).novas.insert(caster);
    }
}

fn nova_pulse(g: &mut Game, unit: usize) {
    let rank = g.rank_of(unit, NOVA_ABILITY).min(NOVA_MAX_RANK);
    let cost = NOVA_MANA_PER_RANK * rank;
    let mana = g.mana(unit);
    let table = if has_scepter(g, unit) { &NOVA_SCEPTER_DAMAGE } else { &NOVA_DAMAGE };
    let Some(damage) = ranked(table, rank).filter(|_| mana >= cost) else {
        stop_nova(g, unit);
        return;
    };
    g.set_mana(unit, mana - cost);
    let (x, y) = g.position(unit);
    for other in foes_at(g, g.owner(unit), x, y, NOVA_RADIUS) {
        g.spell_damage(unit, other, damage, MAGICAL);
    }
}

fn tick_novas(g: &mut Game) {
    if g.ticks() % NOVA_PULSE_TICKS != 0 {
        return;
    }
    let units: Vec<usize> = state(g).novas.iter().copied().collect();
    for unit in units {
        if g.alive(unit) {
            nova_pulse(g, unit);
        } else {
            stop_nova(g, unit);
        }
    }
}

fn distance_to_segment(point: (i64, i64), from: (i64, i64), to: (i64, i64)) -> f64 {
    let (px, py) = (point.0 as f64, point.1 as f64);
    let (ax, ay) = (from.0 as f64, from.1 as f64);
    let (dx, dy) = ((to.0 - from.0) as f64, (to.1 - from.1) as f64);
    let length = dx * dx + dy * dy;
    let along = if length > 0.0 { (((px - ax) * dx + (py - ay) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    let (cx, cy) = (ax + along * dx, ay + along * dy);
    ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt()
}

fn time_walk(g: &mut Game, caster: usize) {
    let Some(multiplier) = ranked(&WALK_SLOW_MULTIPLIER, g.rank_of(caster, WALK_ABILITY)) else { return };
    let Some(from) = state(g).walkers.get(&caster).copied() else { return };
    let to = g.position(caster);
    let half_length = distance(from.0, from.1, to.0, to.1) / 2.0;
    let radius = milli(WALK_RADIUS) as f64;
    let reach = (half_length + radius).floor() as i64;
    let (middle_x, middle_y) = ((from.0 + to.0).div_euclid(2), (from.1 + to.1).div_euclid(2));
    for unit in g.units_near(middle_x, middle_y, reach) {
        if !g.alive(unit) || g.is_structure(unit) || !g.hostile(g.owner(caster), g.owner(unit)) {
            continue;
        }
        if distance_to_segment(g.position(unit), from, to) <= radius {
            g.apply_slow(unit, WALK_SLOW_TICKS, multiplier);
        }
    }
}

fn walker_types(g: &Game) -> Vec<i32> {
    let units = g.w.cat.units.iter().enumerate();
    units.filter(|(_, def)| WALK_KINDS.contains(&g.w.cat.name(def.name))).map(|(kind, _)| kind as i32).collect()
}

fn track_walkers(g: &mut Game) {
    let known = state(g).walker_types.take();
    let types = known.unwrap_or_else(|| walker_types(g));
    for unit in 0..g.unit_count() {
        if types.contains(&g.w.type_of[unit]) && g.alive(unit) {
            let at = g.position(unit);
            state(g).walkers.insert(unit, at);
        }
    }
    state(g).walker_types = Some(types);
}

fn call_down(g: &mut Game, caster: usize) {
    if !has_scepter(g, caster) {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let due = g.ticks() + CALL_DOWN_DELAY;
    g.set_counter(caster, "calldown_x", x);
    g.set_counter(caster, "calldown_y", y);
    g.set_counter(caster, "calldown_due", due);
    state(g).pending_calldowns.insert(caster);
}

fn tick_calldowns(g: &mut Game) {
    let casters: Vec<usize> = state(g).pending_calldowns.iter().copied().collect();
    for caster in casters {
        if g.ticks() < g.counter(caster, "calldown_due") {
            continue;
        }
        state(g).pending_calldowns.remove(&caster);
        g.set_counter(caster, "calldown_due", 0);
        if !g.alive(caster) {
            continue;
        }
        let (x, y) = (g.counter(caster, "calldown_x"), g.counter(caster, "calldown_y"));
        for unit in foes_at(g, g.owner(caster), x, y, CALL_DOWN_RADIUS) {
            if !held(g, unit, "spell_immunity") {
                g.spell_damage(caster, unit, CALL_DOWN_BONUS, MAGICAL);
            }
        }
    }
}

fn game_units(fixed_distance: f64) -> f64 {
    fixed_distance * UNITS_PER_CELL / WHOLE as f64
}

fn flight_seconds(units: f64) -> f64 {
    let travel = (units - HOMING_START_AHEAD).max(0.0);
    let (base, growth, wait) = (HOMING_SPEED_BASE, HOMING_SPEED_GROWTH, HOMING_WAIT_SECONDS);
    let already = base * wait + growth * wait * wait / 2.0;
    let total = (-base + (base * base + 2.0 * growth * (travel + already)).sqrt()) / growth;
    wait.max(total)
}

fn homing_missile(g: &mut Game, caster: usize) {
    if g.rank_of(caster, HOMING_ABILITY) == 0 {
        return;
    }
    let Some(target) = g.cast_target(caster) else { return };
    let (x, y) = g.position(caster);
    let (tx, ty) = g.position(target);
    let units = game_units(distance(x, y, tx, ty));
    let due = g.ticks() + (flight_seconds(units) * TICKS as f64).ceil() as i64;
    g.set_counter(caster, "homing_target", target as i64 + 1);
    g.set_counter(caster, "homing_x", x);
    g.set_counter(caster, "homing_y", y);
    g.set_counter(caster, "homing_due", due);
    state(g).flying.insert(caster);
}

fn land_homing(g: &mut Game, caster: usize) {
    let target = stored_unit(g, caster, "homing_target");
    let (ox, oy) = (g.counter(caster, "homing_x"), g.counter(caster, "homing_y"));
    g.set_counter(caster, "homing_target", 0);
    g.set_counter(caster, "homing_due", 0);
    state(g).flying.remove(&caster);
    let rank = g.rank_of(caster, HOMING_ABILITY);
    let Some(target) = target.filter(|&target| rank != 0 && g.alive(target)) else { return };
    let (tx, ty) = g.position(target);
    let units = game_units(distance(ox, oy, tx, ty)).min(HOMING_DISTANCE_CAP);
    let scaled = (units / HOMING_DISTANCE_CAP * HOMING_DAMAGE_PER_RANK * rank as f64).floor() as i64;
    g.spell_damage(caster, target, scaled.max(HOMING_DAMAGE_FLOOR), MAGICAL);
    let stun_seconds = HOMING_STUN_SECONDS_BASE + HOMING_STUN_SECONDS_PER_RANK * rank as f64;
    g.apply_status(target, "stun", (stun_seconds * TICKS as f64 + 0.5).floor() as i64);
}

fn tick_homing(g: &mut Game) {
    let casters: Vec<usize> = state(g).flying.iter().copied().collect();
    for caster in casters {
        if g.ticks() >= g.counter(caster, "homing_due") {
            land_homing(g, caster);
        }
    }
}

fn lightning_storm(g: &mut Game, caster: usize) {
    let until = g.ticks() + STORM_WINDOW_TICKS;
    g.set_counter(caster, "storm_until", until);
}

fn lightning_storm_hit(g: &mut Game, attacker: Option<usize>, victim: usize) {
    let Some(attacker) = attacker else { return };
    if g.counter(attacker, "storm_until") < g.ticks() || !g.alive(victim) {
        return;
    }
    let Some(ticks) = ranked(&STORM_SLOW_TICKS, g.rank_of(attacker, STORM_ABILITY)) else { return };
    if g.hostile(g.owner(attacker), g.owner(victim)) && !g.is_structure(victim) {
        g.apply_slow(victim, ticks, STORM_SLOW_MULTIPLIER);
    }
}

fn chronosphere(g: &mut Game, caster: usize) {
    let Some(ticks) = ranked(&CHRONOSPHERE_TICKS, g.rank_of(caster, CHRONOSPHERE_ABILITY)) else { return };
    let (x, y) = g.cast_point(caster);
    let due = g.ticks() + ticks;
    g.set_counter(caster, "chrono_x", x);
    g.set_counter(caster, "chrono_y", y);
    g.set_counter(caster, "chrono_due", due);
}

fn time_lock_proc(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, TIME_LOCK_ABILITY);
    if rank == 0 || g.counter(caster, "chrono_due") <= g.ticks() {
        return;
    }
    let (x, y) = (g.counter(caster, "chrono_x"), g.counter(caster, "chrono_y"));
    for unit in foes_at(g, g.owner(caster), x, y, CHRONOSPHERE_RADIUS) {
        if g.recent_hitters(unit, TIME_LOCK_HIT_WINDOW).contains(&caster) {
            g.spell_damage(caster, unit, TIME_LOCK_DAMAGE_BASE + TIME_LOCK_DAMAGE_PER_RANK * rank, MAGICAL);
            let doubled = g.counter(caster, "time_lock_doubled") + 1;
            g.set_counter(caster, "time_lock_doubled", doubled);
        }
    }
}

fn flak_cannon(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, FLAK_ABILITY);
    if rank == 0 {
        return;
    }
    let due = g.ticks() + FLAK_TICKS;
    g.set_counter(caster, "flak_left", FLAK_ATTACKS_BASE + rank);
    g.set_counter(caster, "flak_due", due);
}

fn flak_hit(g: &mut Game, attacker: usize, victim: usize) {
    let left = g.counter(attacker, "flak_left");
    if left <= 0 {
        return;
    }
    if g.ticks() >= g.counter(attacker, "flak_due") {
        g.set_counter(attacker, "flak_left", 0);
        return;
    }
    g.set_counter(attacker, "flak_left", left - 1);
    let damage = g.weapon(attacker).map_or(0, |weapon| weapon.damage.div_euclid(WHOLE));
    let (x, y) = g.position(attacker);
    for unit in foes_at(g, g.owner(attacker), x, y, FLAK_RADIUS) {
        if unit != victim {
            g.spell_damage(attacker, unit, damage, PHYSICAL);
        }
    }
}

fn wrath_of_nature(g: &mut Game, caster: usize) {
    if !has_scepter(g, caster) {
        return;
    }
    let now = g.ticks();
    g.set_counter(caster, "wrath_until", now + WRATH_WINDOW_TICKS);
    g.set_counter(caster, "wrath_cast", now);
}

fn wrath_hit(g: &mut Game, attacker: Option<usize>, victim: usize) {
    let Some(attacker) = attacker else { return };
    if g.counter(attacker, "wrath_until") < g.ticks() {
        return;
    }
    let stamp = g.counter(attacker, "wrath_cast") + 1;
    if g.counter(victim, "wrath_boosted") == stamp || !g.alive(victim) {
        return;
    }
    let Some(bonus) = ranked(&WRATH_BONUS, g.rank_of(attacker, WRATH_ABILITY)) else { return };
    if !g.hostile(g.owner(attacker), g.owner(victim)) || g.is_structure(victim) {
        return;
    }
    g.set_counter(victim, "wrath_boosted", stamp);
    g.spell_damage(attacker, victim, bonus, MAGICAL);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        PRESS_ABILITY => press_the_attack(g, caster),
        ODDS_ABILITY => overwhelming_odds(g, caster),
        DUEL_ABILITY => duel(g, caster),
        NOVA_ABILITY => pulse_nova(g, caster),
        WALK_ABILITY => time_walk(g, caster),
        CALL_DOWN_ABILITY => call_down(g, caster),
        HOMING_ABILITY => homing_missile(g, caster),
        STORM_ABILITY => lightning_storm(g, caster),
        FLAK_ABILITY => flak_cannon(g, caster),
        WRATH_ABILITY => wrath_of_nature(g, caster),
        CHRONOSPHERE_ABILITY => chronosphere(g, caster),
        _ => {}
    }
}

pub fn on_proc(g: &mut Game, caster: usize, ability: &str) {
    if ability == TIME_LOCK_ABILITY {
        time_lock_proc(g, caster);
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let attacker = usize::try_from(hit.attacker).ok();
    let victim = hit.victim as usize;
    backtrack_hit(g, victim, i64::from(hit.dealt));
    lightning_storm_hit(g, attacker, victim);
    wrath_hit(g, attacker, victim);
    if let Some(attacker) = attacker.filter(|&attacker| hit.attack && g.alive(attacker)) {
        flak_hit(g, attacker, victim);
    }
}

pub fn on_tick(g: &mut Game) {
    expire_odds(g);
    tick_duels(g);
    tick_novas(g);
    tick_calldowns(g);
    tick_homing(g);
    track_walkers(g);
}

#[cfg(test)]
mod tests {
    use jayzee_engine::status::{stat, status_left, SLOW, STUN};

    use super::super::trigger_spells::rig::{Rig, TILE};
    use super::*;

    #[test]
    fn backtrack_heals_some_hits_back_and_lets_others_through() {
        let mut rig = Rig::new("faceless_void", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "faceless_void_backtrack", 4);
        rig.w.rng = 7;
        let hit = rig.hit(foe, hero, 10, true);
        let mut healed = 0;
        for _ in 0..200 {
            rig.w.hp[hero] = 50 * TILE;
            on_hit(&mut rig.game(), &hit);
            healed += i32::from(rig.w.hp[hero] == 60 * TILE);
        }
        assert!((20..=80).contains(&healed), "a quarter of the hits is expected, {healed} of 200 came back");
    }

    #[test]
    fn the_winner_of_a_duel_to_the_death_keeps_the_bonus_damage() {
        let mut rig = Rig::new("legion_commander", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        let base = stat(&rig.w, hero, S_DAMAGE);
        rig.w.set_counter(hero, "duel_foe", foe as i64 + 1);
        rig.w.set_counter(hero, "duel_due", 64);
        rig.w.set_counter(hero, "duel_bonus", 10);
        rig.r.m.trigger_spells_hero.duelling.insert(hero);
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_DAMAGE), base, "the duel is still on");
        rig.w.alive[foe] = 0;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_DAMAGE) - base, 10);
        assert_eq!(rig.w.counter(hero, "duel_foe"), 0);
    }

    #[test]
    fn a_duel_that_runs_out_gives_nothing() {
        let mut rig = Rig::new("legion_commander", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        let base = stat(&rig.w, hero, S_DAMAGE);
        rig.w.set_counter(hero, "duel_foe", foe as i64 + 1);
        rig.w.set_counter(hero, "duel_due", 64);
        rig.w.set_counter(hero, "duel_bonus", 10);
        rig.r.m.trigger_spells_hero.duelling.insert(hero);
        rig.w.ticks = 64;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_DAMAGE), base);
        assert_eq!(rig.w.counter(hero, "duel_foe"), 0);
    }

    #[test]
    fn a_nova_without_the_mana_for_a_pulse_turns_itself_off() {
        let mut rig = Rig::new("leshrac", "axe");
        let hero = rig.hero;
        rig.learn(hero, "leshrac_pulse_nova", 1);
        rig.w.energy[hero] = 0;
        on_cast(&mut rig.game(), hero, "leshrac_pulse_nova");
        assert_eq!(rig.w.counter(hero, "nova_on"), 1);
        on_tick(&mut rig.game());
        assert_eq!(rig.w.counter(hero, "nova_on"), 0);
    }

    #[test]
    fn a_nova_pulse_costs_twenty_mana_per_rank_and_hits_what_stands_near() {
        let mut rig = Rig::new("leshrac", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.toughen(foe);
        rig.learn(hero, "leshrac_pulse_nova", 1);
        rig.w.attributed.mana_max[hero] = 100;
        rig.w.energy[hero] = 100;
        let before = rig.w.hp[foe];
        on_cast(&mut rig.game(), hero, "leshrac_pulse_nova");
        on_tick(&mut rig.game());
        assert_eq!(rig.w.counter(hero, "nova_on"), 1, "the nova stays on while the mana lasts");
        assert_eq!(rig.w.energy[hero], 80);
        assert!(rig.w.hp[foe] < before);
    }

    #[test]
    fn flak_hits_the_other_enemies_for_four_attacks_at_rank_one() {
        let mut rig = Rig::new("gyrocopter", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        let other = rig.second_foe("axe");
        rig.toughen(other);
        rig.learn(hero, "gyrocopter_flak_cannon", 1);
        on_cast(&mut rig.game(), hero, "gyrocopter_flak_cannon");
        let attack = rig.hit(hero, foe, 10, true);
        for shot in 0..4 {
            let before = rig.w.hp[other];
            on_hit(&mut rig.game(), &attack);
            assert!(rig.w.hp[other] < before, "attack {shot} reaches the other enemy");
        }
        let spent = rig.w.hp[other];
        on_hit(&mut rig.game(), &attack);
        assert_eq!(rig.w.hp[other], spent, "the fifth attack hits its target alone");
    }

    #[test]
    fn storm_hits_inside_the_window_slow_and_later_ones_do_not() {
        let mut rig = Rig::new("leshrac", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "leshrac_lightning_storm", 1);
        on_cast(&mut rig.game(), hero, "leshrac_lightning_storm");
        let hit = rig.hit(hero, foe, 10, false);
        rig.w.ticks = 11;
        on_hit(&mut rig.game(), &hit);
        assert_eq!(status_left(&rig.w, foe, SLOW), 0);
        rig.w.ticks = 10;
        on_hit(&mut rig.game(), &hit);
        assert_eq!(status_left(&rig.w, foe, SLOW), 11);
    }

    #[test]
    fn time_walk_slows_the_enemies_beside_the_path() {
        let mut rig = Rig::new("faceless_void", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "faceless_void_time_walk", 1);
        on_tick(&mut rig.game());
        let (x, y) = (rig.w.pos_x[hero], rig.w.pos_y[hero]);
        assert!(rig.w.set_position(foe, x + 3 * TILE, y + 2 * TILE));
        assert!(rig.w.set_position(hero, x + 6 * TILE, y));
        on_cast(&mut rig.game(), hero, "faceless_void_time_walk");
        assert_eq!(status_left(&rig.w, foe, SLOW), 48);
        assert_eq!(rig.w.slow_mul[foe], 52429);
    }

    #[test]
    fn a_homing_missile_lands_when_due_with_at_least_the_damage_floor_and_a_stun() {
        let mut rig = Rig::new("gyrocopter", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "gyrocopter_homing_missile", 1);
        rig.toughen(foe);
        rig.w.magic_keep[foe] = 100;
        rig.w.set_counter(hero, "homing_target", foe as i64 + 1);
        rig.w.set_counter(hero, "homing_x", i64::from(rig.w.pos_x[foe]));
        rig.w.set_counter(hero, "homing_y", i64::from(rig.w.pos_y[foe]));
        rig.w.set_counter(hero, "homing_due", 48);
        rig.r.m.trigger_spells_hero.flying.insert(hero);
        rig.w.ticks = 47;
        on_tick(&mut rig.game());
        assert_eq!(rig.w.hp[foe], 2000 * TILE, "the missile is still flying");
        rig.w.ticks = 48;
        on_tick(&mut rig.game());
        assert_eq!(rig.w.hp[foe], 1950 * TILE);
        assert_eq!(status_left(&rig.w, foe, STUN), 35);
    }

    #[test]
    fn a_homing_missile_waits_three_seconds_and_gains_speed_after() {
        assert_eq!(flight_seconds(0.0), 3.0);
        assert!(flight_seconds(1750.0) > 3.0);
        assert!(flight_seconds(1750.0) - 3.0 < 1600.0 / 340.0);
    }
}
