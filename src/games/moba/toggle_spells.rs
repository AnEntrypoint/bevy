use std::collections::BTreeMap;

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS, WHOLE};
use super::spells::by_rank;

const MAGICAL: i64 = 2;
const S_ATTACK_SPEED: usize = 12;

const VOODOO: &str = "witch_doctor_voodoo_restoration";
const VOODOO_RADIUS: i64 = 7813;
const VOODOO_HEAL: [i64; 4] = [16, 24, 32, 40];
const VOODOO_DRAIN: [i64; 4] = [8, 12, 16, 20];

const OVERCHARGE: &str = "wisp_overcharge";
const OVERCHARGE_ATTACK_SPEED: [i64; 4] = [40, 50, 60, 70];
const OVERCHARGE_PREVENTION: [i64; 4] = [5, 10, 15, 20];
const OVERCHARGE_DRAIN_PERMILLE: i64 = 45;

const RELOCATE: &str = "wisp_relocate";
const RELOCATE_DELAY: [i64; 3] = [40, 36, 32];
const RELOCATE_STAY: i64 = 12 * TICKS;

const GOLEM: &str = "undying_flesh_golem";
const GOLEM_RADIUS: i64 = 11719;
const GOLEM_DURATION: i64 = 30 * TICKS;
const GOLEM_AMPLIFY: [i64; 3] = [20, 25, 30];
const GOLEM_SLOW: f64 = 20.0;
const GOLEM_REFRESH: i64 = 8;

const SHADOW_WORD: &str = "warlock_shadow_word";
const SHADOW_WORD_SECONDS: i64 = 11;
const SHADOW_WORD_BASE: i64 = 5;
const SHADOW_WORD_PER_RANK: i64 = 10;

#[derive(Clone, Copy, Default)]
pub struct Toggled {
    pub voodoo: bool,
    pub overcharge: bool,
}

pub struct Relocation {
    pub to: (i64, i64),
    pub from: (i64, i64),
    pub go: i64,
    pub back: i64,
    pub there: bool,
}

pub struct ShadowWord {
    pub caster: usize,
    pub target: usize,
    pub amount: i64,
    pub left: i64,
    pub next: i64,
    pub harm: bool,
}

#[derive(Default)]
pub struct State {
    pub toggled: BTreeMap<usize, Toggled>,
    pub relocating: BTreeMap<usize, Relocation>,
    pub golem_next: BTreeMap<usize, i64>,
    pub words: Vec<ShadowWord>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { toggled, relocating, golem_next, words } = self;
        toggled.remove(&unit);
        relocating.remove(&unit);
        golem_next.remove(&unit);
        words.retain(|word| word.caster != unit && word.target != unit);
    }
}

fn toggle(g: &mut Game, caster: usize, on_key: &str, next_key: &str) -> bool {
    if g.counter(caster, on_key) == 1 {
        g.set_counter(caster, on_key, 0);
        return false;
    }
    let next = g.ticks() + TICKS;
    g.set_counter(caster, on_key, 1);
    g.set_counter(caster, next_key, next);
    true
}

fn start_voodoo(g: &mut Game, caster: usize) {
    if g.rank_of(caster, VOODOO) == 0 {
        return;
    }
    if toggle(g, caster, "voodoo_on", "voodoo_next") {
        g.r.m.toggle_spells.toggled.entry(caster).or_default().voodoo = true;
    }
}

fn start_overcharge(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, OVERCHARGE);
    if rank == 0 {
        return;
    }
    if toggle(g, caster, "overcharge_on", "overcharge_next") {
        g.r.m.toggle_spells.toggled.entry(caster).or_default().overcharge = true;
        let speed = by_rank(&OVERCHARGE_ATTACK_SPEED, rank);
        g.add_stat(caster, S_ATTACK_SPEED, speed);
        g.set_counter(caster, "overcharge_speed", speed);
        g.set_damage_reduction(caster, by_rank(&OVERCHARGE_PREVENTION, rank));
    } else {
        let speed = g.counter(caster, "overcharge_speed");
        g.add_stat(caster, S_ATTACK_SPEED, -speed);
        g.set_counter(caster, "overcharge_speed", 0);
        g.set_damage_reduction(caster, 0);
    }
}

fn start_relocate(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, RELOCATE);
    if rank == 0 {
        return;
    }
    let go = g.ticks() + by_rank(&RELOCATE_DELAY, rank);
    let plan = Relocation { to: g.cast_point(caster), from: g.position(caster), go, back: go + RELOCATE_STAY, there: false };
    g.r.m.toggle_spells.relocating.insert(caster, plan);
}

fn start_golem(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, GOLEM);
    if rank == 0 {
        return;
    }
    let now = g.ticks();
    g.set_counter(caster, "golem_until", now + GOLEM_DURATION);
    g.set_counter(caster, "golem_rank", rank);
    g.r.m.toggle_spells.golem_next.insert(caster, now);
}

fn start_shadow_word(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, SHADOW_WORD);
    let Some(target) = g.cast_target(caster) else { return };
    if rank == 0 || !g.alive(target) {
        return;
    }
    let word = ShadowWord {
        caster,
        target,
        amount: SHADOW_WORD_BASE + SHADOW_WORD_PER_RANK * rank,
        left: SHADOW_WORD_SECONDS,
        next: g.ticks() + TICKS,
        harm: g.hostile(g.owner(caster), g.owner(target)),
    };
    g.r.m.toggle_spells.words.push(word);
}

fn pulse_voodoo(g: &mut Game, unit: usize, now: i64) {
    let rank = g.rank_of(unit, VOODOO);
    let drain = by_rank(&VOODOO_DRAIN, rank);
    let mana = g.mana(unit);
    if rank == 0 || mana < drain {
        g.set_counter(unit, "voodoo_on", 0);
        return;
    }
    g.set_mana(unit, mana - drain);
    g.set_counter(unit, "voodoo_next", now + TICKS);
    let (x, y) = g.position(unit);
    let owner = g.owner(unit);
    for ally in g.units_near(x, y, milli(VOODOO_RADIUS)) {
        if g.alive(ally) && !g.is_structure(ally) && !g.hostile(owner, g.owner(ally)) {
            let hp = g.hp(ally) + by_rank(&VOODOO_HEAL, rank) * WHOLE;
            g.set_hp(ally, hp);
        }
    }
}

fn pulse_overcharge(g: &mut Game, unit: usize, now: i64) {
    g.set_counter(unit, "overcharge_next", now + TICKS);
    let hp = g.hp(unit);
    g.set_hp(unit, (hp - hp * OVERCHARGE_DRAIN_PERMILLE / 1000).max(WHOLE));
    let mana = g.mana(unit);
    g.set_mana(unit, mana - mana * OVERCHARGE_DRAIN_PERMILLE / 1000);
}

fn step_toggles(g: &mut Game, now: i64) {
    let toggled: Vec<(usize, Toggled)> = g.r.m.toggle_spells.toggled.iter().map(|(&unit, &held)| (unit, held)).collect();
    for (unit, mut held) in toggled {
        if !g.alive(unit) {
            g.r.m.toggle_spells.toggled.remove(&unit);
            continue;
        }
        if held.voodoo {
            if g.counter(unit, "voodoo_on") != 1 {
                held.voodoo = false;
            } else if now >= g.counter(unit, "voodoo_next") {
                pulse_voodoo(g, unit, now);
            }
        }
        if held.overcharge {
            if g.counter(unit, "overcharge_on") != 1 {
                held.overcharge = false;
            } else if now >= g.counter(unit, "overcharge_next") {
                pulse_overcharge(g, unit, now);
            }
        }
        if held.voodoo || held.overcharge {
            g.r.m.toggle_spells.toggled.insert(unit, held);
        } else {
            g.r.m.toggle_spells.toggled.remove(&unit);
        }
    }
}

fn step_relocate(g: &mut Game, now: i64) {
    if g.r.m.toggle_spells.relocating.is_empty() {
        return;
    }
    let mut kept = BTreeMap::new();
    for (unit, mut plan) in std::mem::take(&mut g.r.m.toggle_spells.relocating) {
        if !g.alive(unit) {
            continue;
        }
        if !plan.there && now >= plan.go {
            g.teleport(unit, plan.to.0, plan.to.1);
            plan.there = true;
        } else if plan.there && now >= plan.back {
            g.teleport(unit, plan.from.0, plan.from.1);
            continue;
        }
        kept.insert(unit, plan);
    }
    g.r.m.toggle_spells.relocating = kept;
}

fn golem_pull(g: &mut Game, unit: usize, now: i64) {
    let (x, y) = g.position(unit);
    let owner = g.owner(unit);
    let amplify = by_rank(&GOLEM_AMPLIFY, g.counter(unit, "golem_rank")) as f64;
    let whole = WHOLE as f64;
    for enemy in g.units_near(x, y, milli(GOLEM_RADIUS)) {
        if !g.alive(enemy) || g.is_structure(enemy) || !g.hostile(owner, g.owner(enemy)) {
            continue;
        }
        let (ex, ey) = g.position(enemy);
        let (dx, dy) = ((ex - x) as f64 / whole, (ey - y) as f64 / whole);
        let near = 1.0 - (dx * dx + dy * dy).sqrt() * 1000.0 / GOLEM_RADIUS as f64;
        if near > 0.0 {
            let keep = (whole * (1.0 - GOLEM_SLOW * near / 100.0)).floor() as i64;
            g.apply_slow(enemy, GOLEM_REFRESH + 2, keep);
            g.set_counter(enemy, "plague_pct", (amplify * near).floor() as i64);
            g.set_counter(enemy, "plague_until", now + GOLEM_REFRESH + 2);
            g.set_counter(enemy, "plague_source", unit as i64);
        }
    }
}

fn step_golems(g: &mut Game, now: i64) {
    let golems: Vec<(usize, i64)> = g.r.m.toggle_spells.golem_next.iter().map(|(&unit, &next)| (unit, next)).collect();
    for (unit, next) in golems {
        if !g.alive(unit) || now >= g.counter(unit, "golem_until") {
            g.r.m.toggle_spells.golem_next.remove(&unit);
        } else if now >= next {
            g.r.m.toggle_spells.golem_next.insert(unit, now + GOLEM_REFRESH);
            golem_pull(g, unit, now);
        }
    }
}

fn step_shadow_words(g: &mut Game, now: i64) {
    if g.r.m.toggle_spells.words.is_empty() {
        return;
    }
    let mut kept = Vec::new();
    for mut word in std::mem::take(&mut g.r.m.toggle_spells.words) {
        if !g.alive(word.target) {
            continue;
        }
        if now >= word.next {
            word.next = now + TICKS;
            word.left -= 1;
            if word.harm {
                g.spell_damage(word.caster, word.target, word.amount, MAGICAL);
            } else {
                let hp = g.hp(word.target) + word.amount * WHOLE;
                g.set_hp(word.target, hp);
            }
        }
        if word.left > 0 {
            kept.push(word);
        }
    }
    g.r.m.toggle_spells.words = kept;
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        VOODOO => start_voodoo(g, caster),
        OVERCHARGE => start_overcharge(g, caster),
        RELOCATE => start_relocate(g, caster),
        GOLEM => start_golem(g, caster),
        SHADOW_WORD => start_shadow_word(g, caster),
        _ => {}
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let victim = hit.victim as usize;
    let pct = g.counter(victim, "plague_pct");
    if pct <= 0 {
        return;
    }
    let now = g.ticks();
    if now >= g.counter(victim, "plague_until") || g.counter(victim, "plague_skip") == now {
        return;
    }
    let extra = (i64::from(hit.dealt) * pct).div_euclid(100 * WHOLE);
    if extra > 0 && g.alive(victim) {
        let source = usize::try_from(hit.attacker).unwrap_or(g.counter(victim, "plague_source") as usize);
        g.set_counter(victim, "plague_skip", now + 1);
        g.spell_damage(source, victim, extra, MAGICAL);
    }
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    step_toggles(g, now);
    step_relocate(g, now);
    step_golems(g, now);
    step_shadow_words(g, now);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn voodoo_restoration_drains_mana_heals_each_second_and_stops_on_a_second_cast() {
        let mut f = Field::duel();
        f.learn(VOODOO, 2);
        let caster = f.caster;
        let full = f.game().max_mana(caster);
        f.game().set_mana(caster, full);
        f.w.hp[caster] = f.w.hp_max[caster] / 2;
        let hurt = f.w.hp[caster];
        on_cast(&mut f.game(), caster, VOODOO);
        f.w.ticks += TICKS as u32;
        on_tick(&mut f.game());
        assert_eq!(f.w.hp[caster] - hurt, 24 * WHOLE as i32);
        assert_eq!(f.game().mana(caster), full - 12);
        on_cast(&mut f.game(), caster, VOODOO);
        f.w.ticks += TICKS as u32;
        on_tick(&mut f.game());
        assert_eq!(f.w.hp[caster] - hurt, 24 * WHOLE as i32, "the second cast turns it off");
        assert!(f.r.m.toggle_spells.toggled.is_empty());
    }

    #[test]
    fn the_plague_adds_its_share_of_a_hit_once() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        let now = f.game().ticks();
        let mut g = f.game();
        g.set_counter(foe, "plague_pct", 20);
        g.set_counter(foe, "plague_until", now + 10);
        g.set_counter(foe, "plague_source", caster as i64);
        let before = f.w.hp[foe];
        let hit = f.attack(100);
        on_hit(&mut f.game(), &hit);
        let after = f.w.hp[foe];
        assert!(after < before, "a fifth of the hit is added");
        f.w.ticks += 1;
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.w.hp[foe], after, "the added damage does not add to itself");
    }

    #[test]
    fn a_relocated_unit_comes_back_after_twelve_seconds() {
        let mut f = Field::duel();
        let caster = f.caster;
        let from = f.game().position(caster);
        let to = (from.0 + 2 * WHOLE, from.1);
        let go = f.game().ticks() + 1;
        f.r.m.toggle_spells.relocating.insert(caster, Relocation { to, from, go, back: go + RELOCATE_STAY, there: false });
        f.w.ticks += 1;
        on_tick(&mut f.game());
        assert!(f.r.m.toggle_spells.relocating.get(&caster).is_some_and(|plan| plan.there));
        f.w.ticks += RELOCATE_STAY as u32;
        on_tick(&mut f.game());
        assert_eq!(f.game().position(caster), from);
        assert!(f.r.m.toggle_spells.relocating.is_empty());
    }
}
