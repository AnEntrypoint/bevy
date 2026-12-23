use std::collections::BTreeMap;

use jayzee_engine::spell::{S_ARMOR_X100, S_ATTACK_SPEED, S_DAMAGE, S_HEALTH, S_HEALTH_REGEN};

use super::game::Game;

const S_MANA_REGEN: usize = 13;
const S_MAX_MANA: usize = 15;

struct Attribute {
    base: &'static str,
    gain: &'static str,
    item: &'static str,
    code: usize,
    counter: &'static str,
}

const ATTRIBUTES: [Attribute; 3] = [
    Attribute { base: "str", gain: "str_gain", item: "strength", code: 22, counter: "attr_str" },
    Attribute { base: "agi", gain: "agi_gain", item: "agility", code: 23, counter: "attr_agi" },
    Attribute { base: "int", gain: "int_gain", item: "intelligence", code: 24, counter: "attr_int" },
];

#[derive(Default)]
pub struct State {
    applied: BTreeMap<(usize, usize), i64>,
    published: BTreeMap<usize, [i64; 3]>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { applied, published } = self;
        published.remove(&unit);
        applied.retain(|&(held, _), _| held != unit);
    }
}

fn unit_attributes(g: &Game, unit: usize) -> [i64; 3] {
    let level = g.level_of(unit);
    ATTRIBUTES.map(|attr| {
        let base = g.attr_field(unit, attr.base).unwrap_or(0);
        let gain = g.attr_field(unit, attr.gain).unwrap_or(0);
        base + gain * level + (g.item_bonus(unit, attr.item) + g.stat_value(unit, attr.code)) * 100
    })
}

fn publish_points(g: &mut Game, unit: usize, values: [i64; 3]) {
    let points = values.map(|value| value.div_euclid(100));
    let seen = g.r.m.heroes.stats.published.insert(unit, points).unwrap_or([-1; 3]);
    for (at, attr) in ATTRIBUTES.iter().enumerate() {
        if seen[at] != points[at] {
            g.set_counter(unit, attr.counter, points[at]);
        }
    }
}

fn set_bonus(g: &mut Game, unit: usize, code: usize, target: i64) {
    let previous = g.r.m.heroes.stats.applied.get(&(unit, code)).copied().unwrap_or(0);
    if target != previous {
        g.cmd_add_stat(unit, code, target - previous);
        g.r.m.heroes.stats.applied.insert((unit, code), target);
    }
}

pub fn forget(g: &mut Game, unit: usize) {
    g.r.m.heroes.stats.applied.retain(|&(holder, _), _| holder != unit);
}

pub fn refresh(g: &mut Game, unit: usize) {
    let [s, a, n] = unit_attributes(g, unit);
    publish_points(g, unit, [s, a, n]);
    let damage_x100 = match g.attr_field(unit, "primary") {
        Some(0) => s,
        Some(1) => a,
        Some(2) => n,
        _ => ((s + a + n) * g.rule("universal_damage_pct")).div_euclid(100),
    };
    let mana_regen = (g.rule("mana_regen_per_attr_c_x100") * n).div_euclid(100);
    let own_mana_regen = g.attr_field(unit, "mana_regen").unwrap_or(0) + mana_regen;
    let raised_mana_regen = (own_mana_regen * g.item_bonus(unit, "mana_regen_amp")).div_euclid(100);
    let mana_default = if g.attr_field(unit, "mana").is_none() { g.rule("mana_base_default") } else { 0 };
    let targets = [
        (S_HEALTH, (g.rule("hp_per_attr_a") * s).div_euclid(100)),
        (S_HEALTH_REGEN, (g.rule("hp_regen_per_attr_a_x100") * s).div_euclid(100)),
        (S_DAMAGE, damage_x100.div_euclid(100)),
        (S_ARMOR_X100, (a * g.rule("armour_per_attr_b_x100")).div_euclid(100) - g.rule("armour_base_penalty_x100")),
        (S_ATTACK_SPEED, a.div_euclid(100)),
        (S_MAX_MANA, mana_default + (g.rule("mana_per_attr_c") * n).div_euclid(100)),
        (S_MANA_REGEN, mana_regen + raised_mana_regen),
    ];
    for (code, target) in targets {
        set_bonus(g, unit, code, target);
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::draft_data::HEROES;

    use super::super::dispatch::apply_queued;
    use super::super::stats::fixture;
    use super::*;

    const HEALTH_BEFORE_STRENGTH: i32 = 150;

    #[test]
    fn every_hero_starts_with_the_same_health_before_its_strength() {
        let (w, _) = fixture::world(&[0]);
        for hero in HEROES {
            let kind = w.cat.unit_index(hero).unwrap_or_else(|| panic!("the catalogue has {hero}"));
            assert_eq!(w.cat.units[kind].health, HEALTH_BEFORE_STRENGTH, "{hero}");
        }
    }

    #[test]
    fn a_void_stone_doubles_what_a_hero_regenerates_itself_and_leaves_flat_mana_alone() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let rate = |g: &mut Game| {
            refresh(g, hero);
            apply_queued(g);
            g.w.unit_mana_regen_x100(hero)
        };
        let own = rate(g);
        assert!(own > 0);
        let give = |g: &mut Game, name: &str| {
            let item = g.w.cat.item_index(name).expect("an item");
            assert!(g.w.grant_item(hero, item, 1));
        };
        give(g, "void_stone");
        assert_eq!(rate(g), 2 * own);
        give(g, "tiara_of_selemene");
        assert_eq!(rate(g), 2 * own + 600);
    }

    #[test]
    fn every_attribute_point_is_worth_its_rule_and_is_applied_once() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let [s, a, n] = unit_attributes(g, hero);
        refresh(g, hero);
        let applied = g.r.m.heroes.stats.applied.clone();
        assert_eq!(applied[&(hero, S_HEALTH)], (g.rule("hp_per_attr_a") * s).div_euclid(100));
        assert_eq!(applied[&(hero, S_ATTACK_SPEED)], a.div_euclid(100));
        assert_eq!(g.counter(hero, "attr_int"), n.div_euclid(100));
        let queued = g.r.queued.len();
        refresh(g, hero);
        assert_eq!(g.r.queued.len(), queued, "an unchanged hero gets no second bonus");
    }
}
