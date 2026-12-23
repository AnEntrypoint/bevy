use std::collections::BTreeSet;

use super::game::{Game, TICKS, WHOLE};
use super::spell_lib;
use super::trigger_spells::move_stat;

const SCRIPT_MAGICAL: i64 = 6;
const S_MAGIC_RESIST: usize = 11;
const S_ATTACK_SPEED: usize = 12;

const BLOOD_ABILITY: &str = "huskar_berserker_s_blood";
const BLOOD_STEP_PERCENT: i64 = 7;
const BLOOD_MAX_STEPS: i64 = 14;
const BLOOD_SPEED_BASE: i64 = 12;
const BLOOD_SPEED_PER_RANK: i64 = 2;
const BLOOD_RESIST_BASE: i64 = 2;
const BLOOD_RESIST_PER_RANK: i64 = 1;
const BLOOD_RESIST_TIER: i64 = 4;
const BLOOD_EVERY: usize = 8;

const SPEAR_ABILITY: &str = "huskar_burning_spear";
const SPEAR_COST: i64 = 15;
const SPEAR_DAMAGE_PER_RANK: i64 = 5;
const SPEAR_BUCKETS: [&str; 8] = ["spear_1", "spear_2", "spear_3", "spear_4", "spear_5", "spear_6", "spear_7", "spear_8"];
const SPEAR_FRESH: &str = SPEAR_BUCKETS[SPEAR_BUCKETS.len() - 1];

const VITALITY_ABILITY: &str = "huskar_inner_vitality";
const VITALITY_TICKS: i64 = 16 * TICKS;
const VITALITY_PERIOD: i64 = TICKS / 8;
const VITALITY_PERCENT_PER_RANK: i64 = 5;
const VITALITY_LOW_PERCENT_PER_RANK: i64 = 20;
const VITALITY_LOW_LIFE: i64 = 40;

const BREAK_ABILITY: &str = "huskar_life_break";
const BREAK_FRACTION: i64 = 35;

#[derive(Default)]
pub struct State {
    stricken: BTreeSet<usize>,
    vital: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { stricken, vital } = self;
        for units in [stricken, vital] {
            units.remove(&unit);
        }
    }
}

fn state<'s>(g: &'s mut Game<'_>) -> &'s mut State {
    &mut g.r.m.trigger_huskar
}

fn blood_steps(g: &mut Game, unit: usize) -> i64 {
    let missing = 100 - spell_lib::life_percent(g, unit);
    missing.div_euclid(BLOOD_STEP_PERCENT).clamp(1, BLOOD_MAX_STEPS)
}

fn set_blood(g: &mut Game, unit: usize, speed: i64, resist: i64) {
    move_stat(g, unit, S_ATTACK_SPEED, "blood_speed", speed);
    move_stat(g, unit, S_MAGIC_RESIST, "blood_resist", resist);
}

fn update_blood(g: &mut Game, unit: usize) {
    let rank = spell_lib::rank_of(g, unit, BLOOD_ABILITY);
    if rank == 0 || !g.alive(unit) {
        if g.counter(unit, "blood_speed") != 0 || g.counter(unit, "blood_resist") != 0 {
            set_blood(g, unit, 0, 0);
        }
        return;
    }
    let steps = blood_steps(g, unit);
    let tiers = (BLOOD_RESIST_BASE + BLOOD_RESIST_PER_RANK * rank) * steps / BLOOD_RESIST_TIER;
    set_blood(g, unit, (BLOOD_SPEED_BASE + BLOOD_SPEED_PER_RANK * rank) * steps, tiers * BLOOD_RESIST_TIER);
}

fn add_stack(g: &mut Game, victim: usize, source: usize) {
    let stacks = g.counter(victim, SPEAR_FRESH) + 1;
    g.set_counter(victim, SPEAR_FRESH, stacks);
    g.set_counter(victim, "spear_source", source as i64 + 1);
    state(g).stricken.insert(victim);
}

fn clear_stacks(g: &mut Game, victim: usize) {
    for bucket in SPEAR_BUCKETS {
        g.set_counter(victim, bucket, 0);
    }
    g.set_counter(victim, "spear_source", 0);
    state(g).stricken.remove(&victim);
}

fn stacks_on(g: &Game, victim: usize) -> i64 {
    SPEAR_BUCKETS.iter().map(|bucket| g.counter(victim, bucket)).sum()
}

fn burn(g: &mut Game, victim: usize) {
    let total = stacks_on(g, victim);
    let source = usize::try_from(g.counter(victim, "spear_source") - 1).ok();
    let Some(source) = source.filter(|_| total != 0 && g.alive(victim)) else {
        clear_stacks(g, victim);
        return;
    };
    let rank = spell_lib::rank_of(g, source, SPEAR_ABILITY).max(1);
    g.spell_damage(source, victim, total * SPEAR_DAMAGE_PER_RANK * rank, SCRIPT_MAGICAL);
    for (at, bucket) in SPEAR_BUCKETS.iter().enumerate() {
        let next = SPEAR_BUCKETS.get(at + 1).map_or(0, |later| g.counter(victim, later));
        g.set_counter(victim, bucket, next);
    }
    if stacks_on(g, victim) == 0 {
        clear_stacks(g, victim);
    }
}

fn spear_proc(g: &mut Game, caster: usize) {
    let Some(victim) = g.strike_of(caster).target.filter(|&victim| g.alive(victim)) else { return };
    if !g.hostile(g.owner(caster), g.owner(victim)) {
        return;
    }
    let left = (g.hp(caster) - SPEAR_COST * WHOLE).max(WHOLE);
    g.set_hp(caster, left);
    add_stack(g, victim, caster);
}

fn inner_vitality(g: &mut Game, caster: usize) {
    let rank = spell_lib::rank_of(g, caster, VITALITY_ABILITY);
    let Some(target) = g.cast_target(caster).filter(|&target| rank != 0 && g.alive(target)) else { return };
    let due = g.counter(target, "vitality_due").max(g.ticks()) + VITALITY_TICKS;
    g.set_counter(target, "vitality_due", due);
    g.set_counter(target, "vitality_rank", rank);
    state(g).vital.insert(target);
}

fn vitality_step(g: &mut Game, unit: usize) {
    if g.counter(unit, "vitality_due") <= g.ticks() || !g.alive(unit) {
        g.set_counter(unit, "vitality_due", 0);
        state(g).vital.remove(&unit);
        return;
    }
    let rank = g.counter(unit, "vitality_rank");
    let healthy = spell_lib::life_percent(g, unit) > VITALITY_LOW_LIFE;
    let percent = if healthy { VITALITY_PERCENT_PER_RANK } else { VITALITY_LOW_PERCENT_PER_RANK };
    let per_second = (rank * percent * spell_lib::main_attribute(g, unit) * WHOLE).div_euclid(100);
    let healed = g.hp(unit) + (per_second * VITALITY_PERIOD).div_euclid(TICKS);
    g.set_hp(unit, healed);
}

fn life_break(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster).filter(|&target| g.alive(target)) else { return };
    if spell_lib::rank_of(g, caster, BREAK_ABILITY) == 0 {
        return;
    }
    let taken = g.hp(target) * BREAK_FRACTION / 100 / WHOLE;
    let own = g.hp(caster);
    let left = (own - own * BREAK_FRACTION / 100).max(WHOLE);
    g.set_hp(caster, left);
    g.spell_damage(caster, target, taken, SCRIPT_MAGICAL);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        VITALITY_ABILITY => inner_vitality(g, caster),
        BREAK_ABILITY => life_break(g, caster),
        _ => {}
    }
}

pub fn on_proc(g: &mut Game, caster: usize, ability: &str) {
    if ability == SPEAR_ABILITY {
        spear_proc(g, caster);
    }
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    let first = usize::try_from(now % BLOOD_EVERY as i64).unwrap_or(0);
    for unit in (first..g.unit_count()).step_by(BLOOD_EVERY) {
        if g.is_attributed(unit) {
            update_blood(g, unit);
        }
    }
    if now % TICKS == 0 {
        let stricken: Vec<usize> = state(g).stricken.iter().copied().collect();
        for unit in stricken {
            burn(g, unit);
        }
    }
    if now % VITALITY_PERIOD == 0 {
        let vital: Vec<usize> = state(g).vital.iter().copied().collect();
        for unit in vital {
            vitality_step(g, unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::status::stat;

    use super::super::trigger_spells::rig::{Rig, TILE};
    use super::*;

    #[test]
    fn berserkers_blood_speeds_up_with_every_seven_percent_of_life_missing() {
        let mut rig = Rig::new("huskar", "axe");
        let hero = rig.hero;
        rig.learn(hero, BLOOD_ABILITY, 1);
        rig.w.ticks = (hero % BLOOD_EVERY) as u32;
        let base = stat(&rig.w, hero, S_ATTACK_SPEED);
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_ATTACK_SPEED) - base, 14, "full life holds one step");
        rig.w.hp[hero] = rig.w.hp_max[hero] / 2;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_ATTACK_SPEED) - base, 98, "half life holds seven steps");
        assert_eq!(rig.w.counter(hero, "blood_resist"), 20);
    }

    #[test]
    fn a_burning_spear_burns_eight_times_and_ends() {
        let mut rig = Rig::new("huskar", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, SPEAR_ABILITY, 1);
        rig.toughen(foe);
        add_stack(&mut rig.game(), foe, hero);
        for burned in 1..=8 {
            let before = rig.w.hp[foe];
            rig.w.ticks = burned * 16;
            on_tick(&mut rig.game());
            assert!(rig.w.hp[foe] < before, "burn {burned} hurts");
        }
        let spent = rig.w.hp[foe];
        rig.w.ticks = 9 * 16;
        on_tick(&mut rig.game());
        assert_eq!(rig.w.hp[foe], spent, "there is no ninth burn");
        assert_eq!(rig.w.counter(foe, "spear_source"), 0);
    }

    #[test]
    fn inner_vitality_heals_until_it_is_due() {
        let mut rig = Rig::new("huskar", "axe");
        let hero = rig.hero;
        rig.w.hp[hero] = 100 * TILE;
        rig.w.set_counter(hero, "vitality_due", 32);
        rig.w.set_counter(hero, "vitality_rank", 1);
        rig.r.m.trigger_huskar.vital.insert(hero);
        rig.w.ticks = 2;
        on_tick(&mut rig.game());
        let healed = rig.w.hp[hero];
        assert!(healed > 100 * TILE);
        rig.w.ticks = 32;
        on_tick(&mut rig.game());
        assert_eq!(rig.w.hp[hero], healed, "the heal is over");
        assert_eq!(rig.w.counter(hero, "vitality_due"), 0);
    }
}
