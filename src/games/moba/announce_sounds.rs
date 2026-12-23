use std::collections::BTreeMap;

use super::ability_fx;
use super::game::{Game, TICKS};

const SOUNDS: [(&str, &str); 24] = [
    ("aegis_acquired", "aegis_acquired"),
    ("barracks_destroyed", "barracks_destroyed"),
    ("buyback", "buyback"),
    ("courier_killed", "courier_killed"),
    ("courier_purchased", "courier_purchased"),
    ("dominating", "dominating"),
    ("double_kill", "double_kill"),
    ("first_blood", "firstblood"),
    ("godlike", "godlike"),
    ("holyshit", "holyshit"),
    ("horn", "horn"),
    ("killing_spree", "killing_spree"),
    ("megakill", "megakill"),
    ("monsterkill", "monsterkill"),
    ("rampage", "rampage"),
    ("respawn", "respawn"),
    ("roshan_slain", "roshan_slain"),
    ("rune", "rune"),
    ("tower_denied", "tower_denied"),
    ("tower_destroyed", "tower_destroyed"),
    ("triple_kill", "triple_kill"),
    ("ultrakill", "ultrakill"),
    ("unstoppable", "unstoppable"),
    ("wickedsick", "wickedsick"),
];
const HIT_FLESH: [&str; 3] = ["hit_flesh_1", "hit_flesh_2", "hit_flesh_3"];
const HIT_METAL: [&str; 2] = ["hit_metal_1", "hit_metal_2"];
const CAST_ARCANE: [&str; 2] = ["cast_arcane_1", "cast_arcane_2"];
const CAST_FIRE: [&str; 1] = ["cast_fire_1"];
const CAST_NATURE: [&str; 1] = ["cast_nature_1"];
const DEATH: [&str; 2] = ["death_1", "death_2"];
const HIT_GAP: i64 = TICKS / 4;

#[derive(Default)]
pub struct State {
    last_hit: BTreeMap<usize, i64>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { last_hit } = self;
        last_hit.remove(&unit);
    }
}

pub fn name_of(event: &str) -> Option<&'static str> {
    SOUNDS.iter().find(|s| s.0 == event).map(|s| s.1)
}

fn cast_family(school: &str) -> &'static [&'static str] {
    match school {
        "fire" => &CAST_FIRE,
        "nature" | "earth" | "wind" | "poison" => &CAST_NATURE,
        _ => &CAST_ARCANE,
    }
}

fn pick(family: &[&'static str], turn: i64) -> &'static str {
    let at = turn.rem_euclid(family.len().max(1) as i64);
    usize::try_from(at).ok().and_then(|i| family.get(i)).copied().unwrap_or("")
}

pub fn play(g: &mut Game, event: &str, player: Option<u8>) -> bool {
    let Some(name) = name_of(event) else { return false };
    g.sound(name, player);
    true
}

pub fn sound(g: &mut Game, name: &str, player: Option<u8>) {
    g.sound(name, player);
}

pub fn hit(g: &mut Game, attacker: i32, victim: usize) {
    let Ok(attacker) = usize::try_from(attacker) else { return };
    if !g.is_hero(attacker) {
        return;
    }
    let now = g.ticks();
    let last = &mut g.r.m.announce_sounds.last_hit;
    if last.get(&attacker).is_some_and(|&before| now - before < HIT_GAP) {
        return;
    }
    last.insert(attacker, now);
    let family: &[&'static str] = if g.is_structure(victim) { &HIT_METAL } else { &HIT_FLESH };
    let owner = g.owner(attacker);
    g.sound_from(victim, pick(family, now + attacker as i64), Some(owner));
}

pub fn cast(g: &mut Game, caster: usize, ability: &str) {
    let Some(school) = ability_fx::school_of(ability) else { return };
    if !g.is_hero(caster) {
        return;
    }
    let (turn, owner) = (g.ticks() + caster as i64, g.owner(caster));
    g.sound_from(caster, pick(cast_family(school), turn), Some(owner));
}

pub fn death(g: &mut Game, victim: usize) {
    let turn = g.ticks();
    g.sound_from(victim, pick(&DEATH, turn), None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::game::Out;
    use crate::games::moba::stats::fixture;

    fn sounds(g: &Game) -> Vec<(Option<u8>, String)> {
        g.r.out
            .iter()
            .filter_map(|out| match out {
                Out::Sound { to, name, .. } => Some((*to, name.clone())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_hero_hears_at_most_one_hit_every_quarter_second() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (hero, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        hit(g, hero as i32, victim);
        hit(g, hero as i32, victim);
        hit(g, -1, victim);
        let heard = sounds(g);
        assert_eq!(heard.len(), 1);
        assert_eq!(heard[0].0, Some(0));
        assert!(heard[0].1.starts_with("hit_flesh_"));
    }

    #[test]
    fn a_blow_and_a_death_sound_from_where_they_happen() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (hero, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        hit(g, hero as i32, victim);
        death(g, victim);
        let there = g.position(victim);
        assert_ne!(there, g.position(hero));
        let places: Vec<_> = g.r.out.iter().filter_map(|out| if let Out::Sound { at, .. } = out { Some(*at) } else { None }).collect();
        assert_eq!(places, [Some(there), Some(there)]);
    }

    #[test]
    fn a_cast_sounds_by_its_school() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        cast(g, hero, "lina_dragon_slave");
        cast(g, hero, "no_such_ability");
        assert_eq!(sounds(g), [(Some(0), "cast_fire_1".to_owned())]);
        assert!(!play(g, "no_such_event", None));
        assert!(play(g, "tower_destroyed", None));
        assert!(play(g, "first_blood", None));
        assert_eq!(sounds(g).last().map(|s| s.1.as_str()), Some("firstblood"));
    }
}
