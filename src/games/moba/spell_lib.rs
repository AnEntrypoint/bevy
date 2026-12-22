use jayzee_engine::fixed::ONE;

use super::bounty;
use super::game::{milli, Game};

pub use super::game::{direction, TICKS, WHOLE};

pub const SCRIPT_MAGICAL: i64 = 6;
pub const SPELL_MAGICAL: i64 = 38;
pub const S_MAGIC_RESIST: usize = 11;
pub const S_ATTACK_SPEED: usize = 12;

const S_STRENGTH: usize = 22;
const S_AGILITY: usize = 23;
const S_INTELLIGENCE: usize = 24;
const SCAN_CAP: usize = 400;
const SCEPTER_BIT: i64 = 1;
const DISPELLED: [&str; 7] = ["slow", "silence", "root", "taunt", "disarm", "mute", "break"];

struct Attribute {
    base: &'static str,
    gain: &'static str,
    item: &'static str,
    code: usize,
}

const STRENGTH: Attribute = Attribute { base: "str", gain: "str_gain", item: "strength", code: S_STRENGTH };
const AGILITY: Attribute = Attribute { base: "agi", gain: "agi_gain", item: "agility", code: S_AGILITY };
const INTELLIGENCE: Attribute = Attribute { base: "int", gain: "int_gain", item: "intelligence", code: S_INTELLIGENCE };
const BY_PRIMARY: [&Attribute; 3] = [&STRENGTH, &AGILITY, &INTELLIGENCE];

pub struct CastSpec {
    pub casts: &'static [&'static str],
    pub run: fn(&mut Game, usize),
}

pub fn dispatch(g: &mut Game, specs: &[CastSpec], caster: usize, ability: &str) {
    for spec in specs {
        for _ in spec.casts.iter().filter(|cast| **cast == ability) {
            (spec.run)(g, caster);
        }
    }
}

pub fn rank_of(g: &Game, unit: usize, ability: &str) -> i64 {
    g.rank_of(unit, ability)
}

pub fn slot_of(g: &Game, unit: usize, ability: &str) -> Option<usize> {
    g.slot_of(unit, ability)
}

pub fn dispel_negative(g: &mut Game, unit: usize) {
    for status in DISPELLED {
        g.clear_status(unit, status);
    }
    g.clear_dots(unit);
}

pub fn held(g: &Game, unit: usize, status: &str) -> bool {
    g.status_left(unit, status) > 0
}

pub fn enemy_of(g: &Game, unit: usize, other: usize) -> bool {
    g.hostile(g.owner(unit), g.owner(other))
}

pub fn targetable_enemy(g: &Game, caster: usize, target: Option<usize>) -> bool {
    target.is_some_and(|target| g.alive(target) && enemy_of(g, caster, target) && !held(g, target, "spell_immunity"))
}

pub fn enemies_at(g: &Game, caster: usize, x: i64, y: i64, radius_q16: i64) -> Vec<usize> {
    let owner = g.owner(caster);
    let mut found = g.units_near(x, y, radius_q16);
    found.retain(|&unit| unit != caster && g.alive(unit) && g.hostile(owner, g.owner(unit)) && !g.is_structure(unit));
    found
}

pub fn enemies_around(g: &Game, caster: usize, x: i64, y: i64, radius_milli: i64) -> Vec<usize> {
    enemies_at(g, caster, x, y, milli(radius_milli))
}

pub fn max_hp(g: &Game, unit: usize) -> i64 {
    if !g.alive(unit) {
        return g.hp(unit);
    }
    i64::from(g.w.hp_max[unit].max(ONE))
}

pub fn heal_percent(g: &mut Game, unit: usize, percent: i64) {
    if !g.alive(unit) {
        return;
    }
    let most = max_hp(g, unit);
    let healed = most.min(g.hp(unit) + (most * percent).div_euclid(100));
    g.set_hp(unit, healed);
}

pub fn life_percent(g: &Game, unit: usize) -> i64 {
    let most = g.w.hp_max.get(unit).map_or(0, |&hp| i64::from(hp));
    if most <= 0 { 100 } else { (g.hp(unit) * 100).div_euclid(most) }
}

pub fn heroes(g: &mut Game) -> Vec<usize> {
    bounty::heroes_of_every_owner(g)
}

pub fn reset_heroes(g: &mut Game) {
    bounty::forget(g);
}

fn units_with_counter(g: &Game, name: &str, below: usize, wanted: impl Fn(i64) -> bool) -> Vec<usize> {
    let end = below.min(g.unit_count());
    g.w.counters
        .iter()
        .take_while(|((unit, _), _)| *unit < end)
        .filter(|((_, counter), value)| counter == name && wanted(**value))
        .map(|((unit, _), _)| *unit)
        .collect()
}

pub fn counter_units(g: &Game, name: &str) -> Vec<usize> {
    units_with_counter(g, name, SCAN_CAP, |value| value != 0)
}

pub fn counted(g: &Game, name: &str) -> Vec<usize> {
    units_with_counter(g, name, usize::MAX, |value| value > 0)
}

fn attribute_hundredths(g: &Game, unit: usize, attribute: &Attribute) -> i64 {
    let field = |name: &str| g.attr_field(unit, name).unwrap_or(0);
    field(attribute.base) + field(attribute.gain) * g.level_of(unit)
}

fn attribute_of(g: &Game, unit: usize, attribute: &Attribute) -> i64 {
    attribute_hundredths(g, unit, attribute).div_euclid(100) + g.item_bonus(unit, attribute.item) + g.stat_value(unit, attribute.code)
}

pub fn strength_of(g: &Game, unit: usize) -> i64 {
    attribute_of(g, unit, &STRENGTH)
}

pub fn agility_of(g: &Game, unit: usize) -> i64 {
    attribute_of(g, unit, &AGILITY)
}

pub fn main_attribute(g: &Game, unit: usize) -> i64 {
    let primary = g.attr_field(unit, "primary").and_then(|at| usize::try_from(at).ok());
    primary.and_then(|at| BY_PRIMARY.get(at)).map_or(0, |attribute| attribute_of(g, unit, attribute))
}

pub fn scepter(g: &Game, unit: usize) -> bool {
    g.upgrade_bits(unit) & SCEPTER_BIT != 0
}

pub fn unit_index(g: &Game, name: &str) -> Option<usize> {
    g.unit_index(name)
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::*;

    #[test]
    fn enemies_around_are_living_hostile_units_that_are_not_structures() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let (caster, enemy) = (fixture::hero(&w, 0), fixture::hero(&w, 1));
        let tower = fixture::of_kind(&w, "tower", 1)[0];
        fixture::stand_beside(&mut w, enemy, caster);
        fixture::stand_beside(&mut w, tower, caster);
        let mut g = Game { w: &mut w, r: &mut r };
        let (x, y) = g.position(caster);
        assert_eq!(enemies_around(&g, caster, x, y, 1000), [enemy]);
        assert!(targetable_enemy(&g, caster, Some(enemy)));
        assert!(!targetable_enemy(&g, caster, None));
        g.apply_status(enemy, "spell_immunity", 32);
        assert!(!targetable_enemy(&g, caster, Some(enemy)));
        g.w.alive[enemy] = 0;
        assert!(enemies_around(&g, caster, x, y, 1000).is_empty());
    }

    #[test]
    fn a_percent_heal_is_of_the_full_life_and_stops_there() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        w.hp[hero] = w.hp_max[hero] / 2;
        let mut g = Game { w: &mut w, r: &mut r };
        assert_eq!(life_percent(&g, hero), 50);
        let (half, most) = (g.hp(hero), max_hp(&g, hero));
        heal_percent(&mut g, hero, 25);
        assert_eq!(g.hp(hero), half + most * 25 / 100);
        heal_percent(&mut g, hero, 90);
        assert_eq!(g.hp(hero), most);
    }

    #[test]
    fn a_dispel_ends_a_silence_and_leaves_spell_immunity() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let mut g = Game { w: &mut w, r: &mut r };
        g.apply_status(hero, "silence", 64);
        g.apply_status(hero, "spell_immunity", 64);
        dispel_negative(&mut g, hero);
        assert!(!held(&g, hero, "silence"));
        assert!(held(&g, hero, "spell_immunity"));
    }

    #[test]
    fn counted_units_hold_a_positive_counter_and_counter_units_any_but_zero() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        for (unit, value) in [(3, 2), (5, -1), (8, 0), (401, 4)] {
            g.w.counters.insert((unit, "marks".to_owned()), value);
        }
        g.w.counters.insert((4, "other".to_owned()), 9);
        assert_eq!(counter_units(&g, "marks"), [3, 5]);
        let far = if g.unit_count() > 401 { vec![3, 401] } else { vec![3] };
        assert_eq!(counted(&g, "marks"), far);
        g.set_counter(3, "marks", 0);
        assert_eq!(counter_units(&g, "marks"), [5]);
    }

    #[test]
    fn a_hero_main_attribute_is_the_one_its_kind_names() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let g = Game { w: &mut w, r: &mut r };
        let expected = match g.attr_field(hero, "primary") {
            Some(0) => strength_of(&g, hero),
            Some(1) => agility_of(&g, hero),
            _ => attribute_of(&g, hero, &INTELLIGENCE),
        };
        assert!(expected > 0);
        assert_eq!(main_attribute(&g, hero), expected);
    }
}
