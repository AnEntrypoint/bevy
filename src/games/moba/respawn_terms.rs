use std::collections::{BTreeMap, BTreeSet};

use super::game::{milli, Game, TICKS, WHOLE};

const BLOODSTONE: &str = "bloodstone";
const STORED_CHARGES: &str = "bloodstone_charges";
const SCYTHE: &str = "necrolyte_reapers_scythe";
const SCYTHE_WINDOW_TICKS: i64 = 24;
const SCEPTER_BIT: i64 = 1;

#[derive(Clone, Copy)]
struct Mark {
    level: i64,
    scepter: bool,
    last: i64,
}

#[derive(Default)]
pub struct State {
    marked: BTreeMap<usize, Mark>,
    barred: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { marked, barred } = self;
        marked.remove(&unit);
        barred.remove(&unit);
    }
}

fn holds(g: &Game, unit: usize) -> bool {
    g.unit_items(unit).iter().any(|row| row.name == BLOODSTONE)
}

pub fn charges(g: &mut Game, unit: usize) -> i64 {
    let stored = g.counter(unit, STORED_CHARGES);
    if !holds(g, unit) {
        if stored != 0 {
            g.set_counter(unit, STORED_CHARGES, 0);
        }
        return 0;
    }
    if stored != 0 {
        return stored - 1;
    }
    let first = g.rule("bloodstone_start_charges");
    g.set_counter(unit, STORED_CHARGES, first + 1);
    first
}

fn gain_charge(g: &mut Game, unit: usize) {
    let next = charges(g, unit) + 2;
    g.set_counter(unit, STORED_CHARGES, next);
}

pub fn died(g: &mut Game, victim: usize, killer: Option<usize>) {
    if !g.is_hero(victim) {
        return;
    }
    let victim_player = g.owner(victim);
    let (x, y) = g.position(victim);
    let radius = milli(g.rule("bloodstone_gain_radius_milli"));
    let mut seen = BTreeSet::new();
    for unit in g.units_near(x, y, radius) {
        if unit != victim && g.is_hero(unit) && g.alive(unit) && g.hostile(g.owner(unit), victim_player) && holds(g, unit) {
            seen.insert(unit);
            gain_charge(g, unit);
        }
    }
    let Some(killer) = killer else { return };
    if !seen.contains(&killer) && killer != victim && g.alive(killer) && g.hostile(g.owner(killer), victim_player) && holds(g, killer) {
        gain_charge(g, killer);
    }
}

fn heal_allies(g: &mut Game, unit: usize, charges: i64) {
    let amount = (g.rule("bloodstone_heal") + g.rule("bloodstone_heal_per_charge") * charges) * WHOLE;
    let (x, y) = g.position(unit);
    let side = g.owner(unit);
    let radius = milli(g.rule("bloodstone_heal_radius_milli"));
    for ally in g.units_near(x, y, radius) {
        if ally != unit && g.alive(ally) && !g.is_structure(ally) && !g.hostile(g.owner(ally), side) {
            let healed = g.hp(ally) + amount;
            g.set_hp(ally, healed);
        }
    }
}

pub fn cut(g: &mut Game, unit: usize) -> i64 {
    let held = charges(g, unit);
    if held == 0 && !holds(g, unit) {
        return 0;
    }
    heal_allies(g, unit, held);
    let kept = if held > 1 { (held * g.rule("bloodstone_decay_pct")).div_euclid(100) } else { 0 };
    g.set_counter(unit, STORED_CHARGES, kept + 1);
    held * g.rule("bloodstone_cut_s_per_charge")
}

pub fn trickle(g: &mut Game, unit: usize) {
    if g.ticks() % TICKS != 0 {
        return;
    }
    let held = charges(g, unit);
    if held > 0 {
        let mana = g.mana(unit) + held;
        g.set_mana(unit, mana);
    }
}

pub fn cast(g: &mut Game, caster: usize, ability: &str) {
    if ability != SCYTHE {
        return;
    }
    let Some(target) = g.cast_target(caster) else { return };
    let level = g.rank_of(caster, SCYTHE).max(1);
    let scepter = g.upgrade_bits(caster) & SCEPTER_BIT != 0;
    let last = g.ticks() + SCYTHE_WINDOW_TICKS;
    g.r.m.respawn_terms.marked.insert(target, Mark { level, scepter, last });
}

pub fn added(g: &mut Game, unit: usize) -> i64 {
    let now = g.ticks();
    let state = &mut g.r.m.respawn_terms;
    let struck = state.marked.remove(&unit).filter(|mark| now <= mark.last);
    if struck.is_some_and(|mark| mark.scepter) {
        state.barred.insert(unit);
    } else {
        state.barred.remove(&unit);
    }
    struck.map_or(0, |mark| mark.level * g.rule("scythe_respawn_s_per_level"))
}

pub fn buyback_barred(g: &mut Game, unit: usize) -> bool {
    if !g.r.m.respawn_terms.barred.contains(&unit) {
        return false;
    }
    if g.alive(unit) {
        g.r.m.respawn_terms.barred.remove(&unit);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::*;

    #[test]
    fn a_bloodstone_starts_with_eight_charges_gains_one_a_kill_and_pays_them_back_on_death() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let (holder, victim) = (fixture::hero(&w, 0), fixture::hero(&w, 1));
        let mut g = Game { w: &mut w, r: &mut r };
        assert_eq!(charges(&mut g, holder), 0);
        assert_eq!(cut(&mut g, holder), 0);
        fixture::grant(g.w, holder, BLOODSTONE);
        assert_eq!(charges(&mut g, holder), 8);
        died(&mut g, victim, Some(holder));
        assert_eq!(charges(&mut g, holder), 9);
        assert_eq!(cut(&mut g, holder), 27);
        assert_eq!(charges(&mut g, holder), 6);
    }

    #[test]
    fn a_scythe_death_waits_ten_seconds_a_level_and_a_scepter_bars_the_buyback_until_the_hero_lives() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let mut g = Game { w: &mut w, r: &mut r };
        let last = g.ticks() + SCYTHE_WINDOW_TICKS;
        g.r.m.respawn_terms.marked.insert(hero, Mark { level: 3, scepter: true, last });
        g.w.alive[hero] = 0;
        assert_eq!(added(&mut g, hero), 30);
        assert!(buyback_barred(&mut g, hero));
        assert_eq!(added(&mut g, hero), 0, "the mark is spent");
        assert!(!buyback_barred(&mut g, hero));
        g.r.m.respawn_terms.marked.insert(hero, Mark { level: 3, scepter: true, last });
        assert_eq!(added(&mut g, hero), 30);
        g.w.alive[hero] = 1;
        assert!(!buyback_barred(&mut g, hero));
        g.r.m.respawn_terms.marked.insert(hero, Mark { level: 3, scepter: true, last: last - 1 });
        g.w.ticks = last as u32;
        assert_eq!(added(&mut g, hero), 0, "a death after the window is an ordinary one");
    }
}
