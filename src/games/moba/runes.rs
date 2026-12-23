use std::collections::BTreeMap;

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS};

const S_DAMAGE: usize = 0;
const S_MANA_REGEN: usize = 13;
const S_HEALTH_REGEN: usize = 14;
const IMAGE_RING_MILLI: i64 = 1600;
const IMAGE_SIDES: [(i64, i64); 2] = [(1, 0), (-1, 0)];
const KINDS: i64 = 5;

pub const ILLUSION: i64 = 1;
pub const HASTE: i64 = 2;
pub const DOUBLE_DAMAGE: i64 = 3;
pub const REGENERATION: i64 = 4;
pub const INVISIBILITY: i64 = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Held {
    undo: BTreeMap<usize, i64>,
    haste: Option<i64>,
    double: Option<i64>,
    regen: Option<i64>,
    invisible: Option<i64>,
}

#[derive(Default)]
pub struct State {
    held: BTreeMap<usize, Held>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { held } = self;
        held.remove(&unit);
    }
}

pub fn next_kind(previous: i64, roll_zero_to: &mut dyn FnMut(i64) -> i64) -> i64 {
    let mut kind = roll_zero_to(KINDS - 1) + 1;
    while kind == previous {
        kind = roll_zero_to(KINDS - 1) + 1;
    }
    kind
}

fn add_stat(g: &mut Game, unit: usize, code: usize, delta: i64) {
    if delta == 0 {
        return;
    }
    g.cmd_add_stat(unit, code, delta);
    *g.r.m.runes.held.entry(unit).or_default().undo.entry(code).or_insert(0) += delta;
}

fn spawn_illusions(g: &mut Game, unit: usize) {
    let (x, y) = g.position(unit);
    let ring = milli(IMAGE_RING_MILLI);
    let life = g.rule("rune_illusion_s") * TICKS;
    let (out, inc) = (g.rule("rune_illusion_out_pct"), g.rule("rune_illusion_in_pct"));
    for n in 0..g.rule("rune_illusion_count") {
        let (dx, dy) = IMAGE_SIDES[(n % 2) as usize];
        g.spawn_image(unit, x + dx * ring, y + dy * ring, life, out, inc);
    }
}

pub fn apply(g: &mut Game, unit: usize, kind: i64, now: i64) {
    super::announce::rune(g, unit, kind);
    match kind {
        ILLUSION => spawn_illusions(g, unit),
        HASTE => {
            let until = now + g.rule("rune_haste_s") * TICKS;
            g.r.m.runes.held.entry(unit).or_default().haste = Some(until);
        }
        DOUBLE_DAMAGE => {
            let running = g.r.m.runes.held.entry(unit).or_default().double.is_some();
            if !running {
                let base = g.attr_field(unit, "damage").unwrap_or(0);
                add_stat(g, unit, S_DAMAGE, base.div_euclid(100));
            }
            let until = now + g.rule("rune_double_damage_s") * TICKS;
            g.r.m.runes.held.entry(unit).or_default().double = Some(until);
        }
        REGENERATION => {
            let seconds = g.rule("rune_regeneration_s").max(1);
            let running = g.r.m.runes.held.entry(unit).or_default().regen.is_some();
            if !running {
                let hp = g.rule("rune_regeneration_hp") * 100 / seconds;
                let mana = g.rule("rune_regeneration_mana") * 100 / seconds;
                add_stat(g, unit, S_HEALTH_REGEN, hp);
                add_stat(g, unit, S_MANA_REGEN, mana);
            }
            g.r.m.runes.held.entry(unit).or_default().regen = Some(now + seconds * TICKS);
        }
        INVISIBILITY => {
            let ticks = g.rule("rune_invisibility_s") * TICKS;
            g.r.m.runes.held.entry(unit).or_default().invisible = Some(now + ticks);
            g.apply_status(unit, "invisibility", ticks);
        }
        _ => {}
    }
}

pub fn haste_speed(g: &Game, unit: usize) -> Option<i64> {
    let until = g.r.m.runes.held.get(&unit)?.haste?;
    if g.ticks() >= until {
        return None;
    }
    Some(g.rule("rune_haste_speed") * g.rule("speed_point_q16"))
}

fn take_back_bonuses_of_ended_effects(g: &mut Game, unit: usize, held: &mut Held) {
    if held.double.is_none() {
        if let Some(delta) = held.undo.remove(&S_DAMAGE) {
            g.cmd_add_stat(unit, S_DAMAGE, -delta);
        }
    }
    if held.regen.is_none() {
        if let Some(delta) = held.undo.remove(&S_HEALTH_REGEN) {
            g.cmd_add_stat(unit, S_HEALTH_REGEN, -delta);
            if let Some(mana) = held.undo.remove(&S_MANA_REGEN) {
                g.cmd_add_stat(unit, S_MANA_REGEN, -mana);
            }
        }
    }
}

fn end_regen_rune(g: &mut Game, unit: usize, now: i64) {
    let Some(held) = g.r.m.runes.held.get_mut(&unit) else { return };
    if held.regen.take().is_some() {
        super::bottle::end_regen(g, unit, now);
    }
}

fn at_full_health_and_mana(g: &Game, unit: usize) -> bool {
    g.hp(unit) >= g.max_hp(unit) && g.mana(unit) >= g.max_mana(unit)
}

pub fn tick(g: &mut Game, now: i64) {
    if g.r.m.runes.held.is_empty() {
        return;
    }
    let units: Vec<usize> = g.r.m.runes.held.keys().copied().collect();
    for unit in units {
        if !g.alive(unit) {
            if let Some(held) = g.r.m.runes.held.get_mut(&unit) {
                held.haste = None;
                held.double = None;
                held.regen = None;
                held.invisible = None;
            }
            continue;
        }
        let unseen = g.status_left(unit, "invisibility") > 0;
        let regen_due = {
            let Some(held) = g.r.m.runes.held.get_mut(&unit) else { continue };
            if held.invisible.is_some_and(|until| now >= until || !unseen) {
                held.invisible = None;
            }
            if held.haste.is_some_and(|until| now >= until) {
                held.haste = None;
            }
            if held.double.is_some_and(|until| now >= until) {
                held.double = None;
            }
            held.regen
        };
        if regen_due.is_some_and(|until| now >= until || at_full_health_and_mana(g, unit)) {
            end_regen_rune(g, unit, now);
        }
        let Some(mut held) = g.r.m.runes.held.remove(&unit) else { continue };
        take_back_bonuses_of_ended_effects(g, unit, &mut held);
        if held.haste.is_some() || held.double.is_some() || held.regen.is_some() || held.invisible.is_some() {
            g.r.m.runes.held.insert(unit, held);
        }
    }
}

pub fn forget(g: &mut Game, unit: usize) {
    g.r.m.runes.held.remove(&unit);
}

fn end_invisibility_rune(g: &mut Game, unit: usize) {
    let Some(held) = g.r.m.runes.held.get_mut(&unit) else { return };
    if held.invisible.take().is_some() {
        g.clear_status(unit, "invisibility");
    }
}

pub fn on_cast(g: &mut Game, caster: usize, _ability: &str) {
    end_invisibility_rune(g, caster);
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    if let Ok(attacker) = usize::try_from(hit.attacker) {
        end_invisibility_rune(g, attacker);
    }
    if hit.attack {
        let now = g.ticks();
        end_regen_rune(g, hit.victim as usize, now);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_power_rune_never_repeats_the_last_one() {
        let mut rolls = [2, 2, 4].into_iter();
        assert_eq!(next_kind(3, &mut |_| rolls.next().expect("a roll")), 5);
        let mut spans = Vec::new();
        assert_eq!(next_kind(-1, &mut |span| { spans.push(span); 0 }), ILLUSION);
        assert_eq!(spans, vec![KINDS - 1]);
    }

    #[test]
    fn haste_holds_its_speed_until_it_runs_out() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let now = g.ticks();
        assert_eq!(haste_speed(g, hero), None);
        apply(g, hero, HASTE, now);
        assert_eq!(haste_speed(g, hero), Some(g.rule("rune_haste_speed") * g.rule("speed_point_q16")));
        tick(g, now + g.rule("rune_haste_s") * TICKS);
        assert_eq!(haste_speed(g, hero), None);
    }

    #[test]
    fn an_attack_ends_the_regeneration_rune_and_takes_its_bonus_back() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (hero, foe) = (fixture::hero(g, 0), fixture::hero(g, 1));
        let now = g.ticks();
        apply(g, hero, REGENERATION, now);
        let given = g.r.m.runes.held[&hero].undo[&S_HEALTH_REGEN];
        assert!(given > 0);
        on_hit(g, &HitRecord { attacker: foe as i32, victim: hero as u32, dealt: 1, attack: false });
        assert!(g.r.m.runes.held[&hero].regen.is_some(), "a spell hit leaves it running");
        on_hit(g, &HitRecord { attacker: foe as i32, victim: hero as u32, dealt: 1, attack: true });
        assert!(g.r.m.runes.held[&hero].regen.is_none());
        tick(g, now);
        assert!(g.r.m.runes.held.is_empty());
    }
}
