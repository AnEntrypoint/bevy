use std::collections::BTreeMap;

use super::game::{milli, Death, Game, TICKS};

const ITEM: &str = "aegis";
const LEORIC_ABILITY: &str = "skeleton_king_reincarnation_leoric";
const LEORIC_COOLDOWN_TICKS: [i64; 3] = [4160, 2560, 960];
const LEORIC_MANA: i64 = 160;
const LEORIC_DELAY_TICKS: i64 = 3 * TICKS;
const LEORIC_SLOW_RADIUS_MILLI: i64 = 14063;
const LEORIC_SLOW_TICKS: i64 = 5 * TICKS;
const LEORIC_SLOW_MULTIPLIER: i64 = 16384;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Leoric {
    slot: usize,
    mana_after: i64,
    cooldown_after: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pending {
    due_tick: i64,
    x: i64,
    y: i64,
    leoric: Option<Leoric>,
}

#[derive(Default)]
pub struct State {
    pending: BTreeMap<usize, Pending>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { pending } = self;
        pending.remove(&unit);
    }
}

pub fn reincarnating(g: &Game, unit: usize) -> bool {
    g.r.m.aegis.pending.contains_key(&unit)
}

fn charged_slot(g: &Game, unit: usize) -> Option<usize> {
    g.unit_items(unit).into_iter().find(|row| row.name == ITEM && row.count > 0).map(|row| row.slot)
}

fn leoric_return(g: &mut Game, unit: usize) -> Option<Leoric> {
    if g.status_left(unit, "break") > 0 {
        return None;
    }
    let row = g.unit_abilities(unit).into_iter().find(|row| row.name == LEORIC_ABILITY && row.cooldown <= 0)?;
    let rank = g.skill_rank(unit, row.slot);
    let mana = g.mana(unit);
    if rank <= 0 || mana < LEORIC_MANA {
        return None;
    }
    let cooldown = LEORIC_COOLDOWN_TICKS[(rank as usize).min(LEORIC_COOLDOWN_TICKS.len()) - 1];
    g.start_cooldown(unit, row.slot, cooldown);
    Some(Leoric { slot: row.slot, mana_after: mana - LEORIC_MANA, cooldown_after: cooldown - LEORIC_DELAY_TICKS })
}

pub fn on_died(g: &mut Game, d: &Death) {
    let unit = d.victim;
    if !g.is_hero(unit) || reincarnating(g, unit) {
        return;
    }
    let (x, y) = g.position(unit);
    let (delay, leoric) = if let Some(slot) = charged_slot(g, unit) {
        g.consume_item_charge(unit, slot);
        (g.rule("aegis_reincarnate_s") * TICKS, None)
    } else if let Some(leoric) = leoric_return(g, unit) {
        (LEORIC_DELAY_TICKS, Some(leoric))
    } else {
        return;
    };
    let due_tick = g.ticks() + delay;
    g.r.m.aegis.pending.insert(unit, Pending { due_tick, x, y, leoric });
}

fn slow_enemies_around(g: &mut Game, unit: usize, x: i64, y: i64) {
    let owner = g.owner(unit);
    for other in g.units_near(x, y, milli(LEORIC_SLOW_RADIUS_MILLI)) {
        if other != unit && g.alive(other) && !g.is_structure(other) && g.hostile(owner, g.owner(other)) {
            g.apply_slow(other, LEORIC_SLOW_TICKS, LEORIC_SLOW_MULTIPLIER);
        }
    }
}

pub fn on_tick(g: &mut Game) {
    if g.r.m.aegis.pending.is_empty() {
        return;
    }
    let now = g.ticks();
    let waiting: Vec<(usize, Pending)> = g.r.m.aegis.pending.iter().map(|(&unit, &pending)| (unit, pending)).collect();
    for (unit, pending) in waiting {
        if g.alive(unit) {
            g.r.m.aegis.pending.remove(&unit);
        } else if now >= pending.due_tick && g.revive_at(unit, pending.x, pending.y) {
            g.r.m.aegis.pending.remove(&unit);
            if let Some(leoric) = pending.leoric {
                g.set_mana(unit, leoric.mana_after);
                g.start_cooldown(unit, leoric.slot, leoric.cooldown_after);
                slow_enemies_around(g, unit, pending.x, pending.y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn an_aegis_holder_waits_for_its_return_and_loses_the_aegis() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let d = fixture::death(g, hero, None);
        on_died(g, &d);
        assert!(!reincarnating(g, hero), "without an aegis a hero stays dead");
        let index = super::super::store::catalog_index_of(g.w, ITEM).expect("the item exists");
        assert!(g.w.grant_item(hero, index, 1));
        on_died(g, &d);
        assert!(reincarnating(g, hero));
        assert_eq!(charged_slot(g, hero), None);
        let due = g.r.m.aegis.pending[&hero].due_tick;
        assert_eq!(due, g.ticks() + g.rule("aegis_reincarnate_s") * TICKS);
    }

    #[test]
    fn a_hero_already_standing_is_no_longer_returning() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        g.r.m.aegis.pending.insert(hero, Pending { due_tick: i64::MAX, x: 0, y: 0, leoric: None });
        on_tick(g);
        assert!(!reincarnating(g, hero));
    }
}
