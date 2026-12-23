use std::collections::BTreeMap;

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS, WHOLE};
use super::trigger_spells::{move_stat, ranked};

const MAGICAL: i64 = 2;
const S_ATTACK_SPEED: usize = 12;
const S_SPEED_PCT: usize = 19;

struct Debuff {
    stat: usize,
    amount: &'static str,
    due: &'static str,
}

const NAPALM_SLOW: usize = 0;
const UNTOUCHABLE: usize = 1;
const DEBUFF_KINDS: usize = 2;
static DEBUFFS: [Debuff; DEBUFF_KINDS] = [
    Debuff { stat: S_SPEED_PCT, amount: "napalm_slow_amount", due: "napalm_slow_due" },
    Debuff { stat: S_ATTACK_SPEED, amount: "untouchable_amount", due: "untouchable_due" },
];

const NAPALM_ABILITY: &str = "batrider_sticky_napalm";
const NAPALM_RADIUS: i64 = 5859;
const NAPALM_MAX_STACKS: i64 = 10;
const NAPALM_TICKS: i64 = 8 * TICKS;
const NAPALM_SLOW_PERCENT: [i64; 4] = [3, 5, 7, 9];
const NAPALM_DAMAGE_BASE: i64 = 5;
const NAPALM_DAMAGE_PER_RANK: i64 = 5;
const NAPALM_MINIMUM_HIT: i64 = 12 * WHOLE;

const UNTOUCHABLE_ABILITY: &str = "enchantress_untouchable";
const UNTOUCHABLE_PERCENT: [i64; 4] = [40, 70, 100, 130];
const UNTOUCHABLE_TICKS: i64 = 4 * TICKS;

#[derive(Default)]
pub struct State {
    tracked: BTreeMap<usize, [bool; DEBUFF_KINDS]>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { tracked } = self;
        tracked.remove(&unit);
    }
}

fn state<'s>(g: &'s mut Game<'_>) -> &'s mut State {
    &mut g.r.m.stack_spells
}

fn enemy_unit(g: &Game, source: usize, unit: usize) -> bool {
    g.alive(unit) && !g.is_structure(unit) && g.hostile(g.owner(source), g.owner(unit)) && g.status_left(unit, "spell_immunity") <= 0
}

fn debuff_on(g: &mut Game, unit: usize, which: usize, amount: i64, ticks: i64) {
    let debuff = &DEBUFFS[which];
    if g.counter(unit, debuff.amount) != amount {
        move_stat(g, unit, debuff.stat, debuff.amount, amount);
    }
    let due = g.ticks() + ticks;
    g.set_counter(unit, debuff.due, due);
    state(g).tracked.entry(unit).or_default()[which] = true;
}

fn debuff_off(g: &mut Game, unit: usize, debuff: &Debuff) {
    move_stat(g, unit, debuff.stat, debuff.amount, 0);
    g.set_counter(unit, debuff.due, 0);
}

fn expire_debuffs(g: &mut Game) {
    if state(g).tracked.is_empty() {
        return;
    }
    let now = g.ticks();
    let mut tracked = std::mem::take(&mut state(g).tracked);
    tracked.retain(|&unit, row| {
        for (on, debuff) in row.iter_mut().zip(&DEBUFFS) {
            if *on && (now >= g.counter(unit, debuff.due) || !g.alive(unit)) {
                debuff_off(g, unit, debuff);
                *on = false;
            }
        }
        row.contains(&true)
    });
    state(g).tracked = tracked;
}

fn sticky_napalm(g: &mut Game, caster: usize) {
    let Some(percent) = ranked(&NAPALM_SLOW_PERCENT, g.rank_of(caster, NAPALM_ABILITY)) else { return };
    let (x, y) = g.cast_point(caster);
    let now = g.ticks();
    for unit in g.units_near(x, y, milli(NAPALM_RADIUS)) {
        if unit == caster || !enemy_unit(g, caster, unit) {
            continue;
        }
        let earlier = if g.counter(unit, "napalm_due") > now { g.counter(unit, "napalm_stacks") } else { 0 };
        let stacks = (earlier + 1).min(NAPALM_MAX_STACKS);
        g.set_counter(unit, "napalm_stacks", stacks);
        g.set_counter(unit, "napalm_due", now + NAPALM_TICKS);
        g.set_counter(unit, "napalm_source", caster as i64);
        debuff_on(g, unit, NAPALM_SLOW, -percent * stacks, NAPALM_TICKS);
    }
}

fn napalm_hit(g: &mut Game, attacker: Option<usize>, victim: usize, dealt: i64) {
    let Some(attacker) = attacker else { return };
    if dealt <= NAPALM_MINIMUM_HIT || g.counter(victim, "napalm_due") <= g.ticks() || g.counter(victim, "napalm_source") != attacker as i64 {
        return;
    }
    let rank = g.rank_of(attacker, NAPALM_ABILITY);
    if rank == 0 || !g.alive(attacker) {
        return;
    }
    let full = (NAPALM_DAMAGE_BASE + NAPALM_DAMAGE_PER_RANK * rank) * g.counter(victim, "napalm_stacks");
    let amount = if g.is_attributed(victim) { full } else { full.div_euclid(2) };
    if amount > 0 {
        g.spell_damage(attacker, victim, amount, MAGICAL);
    }
}

fn untouchable(g: &mut Game, owner: usize, source: usize) {
    if !g.alive(owner) || g.status_left(owner, "break") > 0 {
        return;
    }
    let Some(percent) = ranked(&UNTOUCHABLE_PERCENT, g.rank_of(owner, UNTOUCHABLE_ABILITY)) else { return };
    if enemy_unit(g, owner, source) {
        debuff_on(g, source, UNTOUCHABLE, -percent, UNTOUCHABLE_TICKS);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability == NAPALM_ABILITY {
        sticky_napalm(g, caster);
    }
    if let Some(target) = g.cast_target(caster) {
        untouchable(g, target, caster);
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let attacker = usize::try_from(hit.attacker).ok();
    let victim = hit.victim as usize;
    napalm_hit(g, attacker, victim, i64::from(hit.dealt));
    if let Some(attacker) = attacker {
        untouchable(g, victim, attacker);
    }
}

pub fn on_tick(g: &mut Game) {
    expire_debuffs(g);
}

#[cfg(test)]
mod tests {
    use jayzee_engine::status::stat;

    use super::super::trigger_spells::rig::{Rig, TILE};
    use super::*;

    #[test]
    fn attacking_an_untouchable_hero_slows_the_attacker_for_four_seconds() {
        let mut rig = Rig::new("enchantress", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, UNTOUCHABLE_ABILITY, 1);
        let base = stat(&rig.w, foe, S_ATTACK_SPEED);
        let hit = rig.hit(foe, hero, 5, true);
        on_hit(&mut rig.game(), &hit);
        on_hit(&mut rig.game(), &hit);
        assert_eq!(stat(&rig.w, foe, S_ATTACK_SPEED) - base, -40, "the slow does not stack");
        rig.w.ticks += UNTOUCHABLE_TICKS as u32;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, foe, S_ATTACK_SPEED), base);
    }

    #[test]
    fn napalm_stacks_slow_and_add_damage_to_the_hits_of_its_caster() {
        let mut rig = Rig::new("batrider", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, NAPALM_ABILITY, 1);
        rig.toughen(foe);
        let (x, y) = rig.game().cast_point(hero);
        assert!(rig.w.set_position(foe, x as i32, y as i32));
        let base = stat(&rig.w, foe, S_SPEED_PCT);
        on_cast(&mut rig.game(), hero, NAPALM_ABILITY);
        on_cast(&mut rig.game(), hero, NAPALM_ABILITY);
        assert_eq!(stat(&rig.w, foe, S_SPEED_PCT) - base, -6, "two stacks of three percent");
        rig.toughen(foe);
        rig.w.magic_keep[foe] = 100;
        let light = rig.hit(hero, foe, 12, true);
        on_hit(&mut rig.game(), &light);
        assert_eq!(rig.w.hp[foe], 2000 * TILE, "a hit of twelve is too light");
        let heavy = rig.hit(hero, foe, 13, true);
        on_hit(&mut rig.game(), &heavy);
        assert_eq!(rig.w.hp[foe], 1980 * TILE, "ten damage for each stack");
    }
}
