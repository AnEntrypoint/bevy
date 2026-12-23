use std::collections::BTreeMap;

use super::game::{Death, Game};

const SCEPTER_BIT: u32 = 0;
const SHARD_BIT: u32 = 1;
const SCEPTER_ITEMS: [&str; 2] = ["ultimate_scepter", "ultimate_scepter_alchemist"];
const BLESSED: &str = "scepter_blessed";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Carried {
    scepter: bool,
    generation: i64,
}

#[derive(Default)]
pub struct State {
    carried: BTreeMap<usize, Carried>,
    settled: bool,
    total_seen: Option<i64>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { carried, settled: _, total_seen: _ } = self;
        carried.remove(&unit);
    }
}

fn bit_of_used_item(ability: &str) -> Option<u32> {
    match ability {
        "item_ultimate_scepter_2" => Some(SCEPTER_BIT),
        "item_aghanims_shard" => Some(SHARD_BIT),
        _ => None,
    }
}

pub fn on_spawned(g: &mut Game, _unit: usize) {
    g.r.m.upgrades.settled = false;
}

pub fn on_died(g: &mut Game, _d: &Death) {
    g.r.m.upgrades.settled = false;
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if let Some(bit) = bit_of_used_item(ability) {
        g.set_upgrade_bit(caster, bit.into(), true);
    }
}

pub fn on_tick(g: &mut Game) {
    let total = i64::from(g.item_gen_total());
    if g.r.m.upgrades.settled && g.r.m.upgrades.total_seen == Some(total) {
        return;
    }
    g.r.m.upgrades.settled = true;
    g.r.m.upgrades.total_seen = Some(total);
    let before = std::mem::take(&mut g.r.m.upgrades.carried);
    let mut after = BTreeMap::new();
    for unit in g.units(None) {
        let generation = i64::from(g.unit_item_gen(unit));
        let seen = before.get(&unit).copied();
        if let Some(same) = seen.filter(|held| held.generation == generation) {
            after.insert(unit, same);
            continue;
        }
        let scepter = g.unit_items(unit).iter().any(|row| SCEPTER_ITEMS.contains(&row.name.as_str()));
        if scepter != seen.is_some_and(|held| held.scepter) {
            let on = scepter || g.counter(unit, BLESSED) == 1;
            g.set_upgrade_bit(unit, SCEPTER_BIT.into(), on);
        }
        after.insert(unit, Carried { scepter, generation });
    }
    g.r.m.upgrades.carried = after;
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_carried_scepter_lights_its_bit_and_putting_it_down_clears_it() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let index = super::super::store::catalog_index_of(g.w, SCEPTER_ITEMS[0]).expect("the item exists");
        on_tick(g);
        assert_eq!(g.upgrade_bits(hero) & 1, 0);
        assert!(g.w.grant_item(hero, index, 1));
        on_tick(g);
        assert_eq!(g.upgrade_bits(hero) & 1, 1);
        let slot = g.unit_items(hero).into_iter().find(|row| row.name == SCEPTER_ITEMS[0]).expect("the scepter is held").slot;
        g.consume_item_charge(hero, slot);
        on_tick(g);
        assert_eq!(g.upgrade_bits(hero) & 1, 0);
    }

    #[test]
    fn a_consumed_upgrade_stays() {
        assert_eq!(bit_of_used_item("item_ultimate_scepter_2"), Some(SCEPTER_BIT));
        assert_eq!(bit_of_used_item("item_aghanims_shard"), Some(SHARD_BIT));
        assert_eq!(bit_of_used_item("item_ultimate_scepter"), None);
    }
}
