use std::collections::BTreeSet;

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS, WHOLE};
use super::spell_lib::held;
use super::spells::by_rank;

const PHYSICAL: i64 = 1;
const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const REFERENCE_UNITS_PER_CELL: f64 = 64.0;
const S_ARMOR: usize = 1;
const S_MAGIC_RESIST: usize = 11;
const S_ATTACK_SPEED: usize = 12;

const DESOLATE: &str = "spectre_desolate";
const DESOLATE_RADIUS: i64 = 4297;
const DESOLATE_DAMAGE_PER_RANK: i64 = 15;
const DESOLATE_COOLDOWN: i64 = 5;

const DISPERSION: &str = "spectre_dispersion";
const DISPERSION_RADIUS: i64 = 16016;
const DISPERSION_BASE_PCT: i64 = 10;
const DISPERSION_PCT_PER_RANK: i64 = 2;
const DISPERSION_FULL_UNTIL: f64 = 300.0;
const DISPERSION_NONE_FROM: f64 = 1000.0;
const DISPERSION_EDGE: f64 = 25.0;
const DISPERSION_SMALLEST: i64 = 2;
const DISPERSION_LARGEST: i64 = 9000;

const FURY_SWIPES: &str = "ursa_fury_swipes";
const FURY_WINDOW: i64 = 12 * TICKS;
const FURY_BASE: i64 = 10;
const FURY_PER_RANK: i64 = 5;

const ENRAGE: &str = "ursa_enrage";
const ENRAGE_DURATION: i64 = 4 * TICKS;
const ENRAGE_MULTIPLIER_BASE: i64 = 125;
const ENRAGE_MULTIPLIER_PER_RANK: i64 = 15;

const FERVOR: &str = "troll_warlord_fervor";
const FERVOR_MAX_STACKS: i64 = 4;
const FERVOR_BASE: i64 = 15;
const FERVOR_PER_RANK: i64 = 5;
const FERVOR_COOLDOWN: i64 = 6;

const OVERLOAD: &str = "storm_spirit_overload";
const OVERLOAD_RADIUS: i64 = 4688;
const OVERLOAD_DAMAGE_BASE: i64 = 10;
const OVERLOAD_DAMAGE_PER_RANK: i64 = 20;
const OVERLOAD_SLOW_TICKS: i64 = 10;
const OVERLOAD_MOVE_KEEP: i64 = 13107;
const OVERLOAD_ATTACK_SPEED_CUT: i64 = -50;

const CLOAK: &str = "visage_gravekeeper_s_cloak";
const CLOAK_LAYERS: i64 = 4;
const CLOAK_RECOVER: i64 = 4 * TICKS;
const CLOAK_ARMOR: [i64; 4] = [4, 8, 16, 20];
const CLOAK_RESIST: [i64; 4] = [12, 24, 48, 64];

const REFRACTION: &str = "templar_assassin_refraction";
const REFRACTION_DURATION: i64 = 17 * TICKS;
const REFRACTION_BONUS: [i64; 4] = [20, 40, 60, 80];

const BEETLES: [&str; 4] = ["weaver_beetle_1", "weaver_beetle_2", "weaver_beetle_3", "weaver_beetle_4"];

const KRAKEN_SHELL: &str = "tidehunter_kraken_shell";
const KRAKEN_BLOCK: [i64; 4] = [12, 24, 36, 48];

const LIVING_ARMOR: &str = "treant_living_armor";
const LIVING_ARMOR_BLOCK: [i64; 4] = [20, 40, 60, 80];
const LIVING_ARMOR_HITS: [i64; 4] = [4, 5, 6, 7];
const LIVING_ARMOR_DURATION: i64 = 15 * TICKS;

const SIEGE: &str = "winter_wyvern_arctic_siege";
const SIEGE_DURATION: i64 = 6 * TICKS;
const SIEGE_SLOW_PCT: [i64; 4] = [25, 30, 35, 40];
const SIEGE_SLOW_TICKS: i64 = 4 * TICKS;
const SIEGE_BURN_PCT: i64 = 8;
const SIEGE_BURN_PULSES: i64 = 5;

#[derive(Default)]
pub struct State {
    pub overloaded: BTreeSet<usize>,
    pub cloaked: BTreeSet<usize>,
    pub sieging: BTreeSet<usize>,
    pub burning: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { overloaded, cloaked, sieging, burning } = self;
        for units in [overloaded, cloaked, sieging, burning] {
            units.remove(&unit);
        }
    }
}

fn desolate_hit(g: &mut Game, attacker: usize, victim: usize) {
    let rank = g.rank_of(attacker, DESOLATE);
    if rank == 0 || held(g, attacker, "break") {
        return;
    }
    let now = g.ticks();
    if g.counter(attacker, "desolate_ready") > now {
        return;
    }
    let (x, y) = g.position(victim);
    let owner = g.owner(victim);
    for unit in g.units_near(x, y, milli(DESOLATE_RADIUS)) {
        if unit != victim && g.alive(unit) && !g.is_structure(unit) && !g.hostile(owner, g.owner(unit)) {
            return;
        }
    }
    g.set_counter(attacker, "desolate_ready", now + DESOLATE_COOLDOWN);
    g.spell_damage(attacker, victim, DESOLATE_DAMAGE_PER_RANK * rank, MAGICAL);
}

fn reference_distance(g: &Game, a: usize, b: usize) -> f64 {
    let (ax, ay) = g.position(a);
    let (bx, by) = g.position(b);
    let (dx, dy) = ((ax - bx) as f64 / WHOLE as f64, (ay - by) as f64 / WHOLE as f64);
    (dx * dx + dy * dy).sqrt() * REFERENCE_UNITS_PER_CELL
}

fn dispersion_share(reach: f64) -> f64 {
    if reach < DISPERSION_FULL_UNTIL {
        1.0
    } else if reach < DISPERSION_NONE_FROM {
        (DISPERSION_NONE_FROM - reach) / (DISPERSION_NONE_FROM - DISPERSION_FULL_UNTIL)
    } else {
        0.0
    }
}

fn dispersion_hit(g: &mut Game, victim: usize, dealt: i64) {
    if !g.is_attributed(victim) {
        return;
    }
    let rank = g.rank_of(victim, DISPERSION);
    if rank == 0 || held(g, victim, "break") {
        return;
    }
    if dealt <= DISPERSION_SMALLEST * WHOLE || dealt >= DISPERSION_LARGEST * WHOLE {
        return;
    }
    let returned = dealt as f64 / WHOLE as f64 * (DISPERSION_BASE_PCT + DISPERSION_PCT_PER_RANK * rank) as f64 / 100.0;
    if returned <= 1.0 {
        return;
    }
    if g.alive(victim) {
        let hp = g.hp(victim) + (returned * WHOLE as f64).floor() as i64;
        g.set_hp(victim, hp);
    }
    let (x, y) = g.position(victim);
    let owner = g.owner(victim);
    for unit in g.units_near(x, y, milli(DISPERSION_RADIUS)) {
        if unit == victim || !g.alive(unit) || g.is_structure(unit) || !g.hostile(owner, g.owner(unit)) {
            continue;
        }
        let share = dispersion_share(reference_distance(g, victim, unit) - DISPERSION_EDGE);
        let amount = (returned * share).floor() as i64;
        if amount > 0 {
            g.spell_damage(victim, unit, amount, PURE);
        }
    }
}

fn start_enrage(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, ENRAGE);
    if rank == 0 {
        return;
    }
    let until = g.ticks() + ENRAGE_DURATION;
    g.set_counter(caster, "enrage_until", until);
    g.set_counter(caster, "enrage_rank", rank);
}

fn fury_swipes_hit(g: &mut Game, attacker: usize, victim: usize) {
    let rank = g.rank_of(attacker, FURY_SWIPES);
    if rank == 0 || held(g, attacker, "break") {
        return;
    }
    let now = g.ticks();
    let owner = g.owner(attacker);
    let (total_key, due_key) = (format!("fury_total_{owner}"), format!("fury_due_{owner}"));
    let kept = if g.counter(victim, &due_key) < now { 0 } else { g.counter(victim, &total_key) };
    let total = kept + FURY_BASE + FURY_PER_RANK * rank;
    g.set_counter(victim, &total_key, total);
    g.set_counter(victim, &due_key, now + FURY_WINDOW);
    let percent = if g.counter(attacker, "enrage_until") > now {
        ENRAGE_MULTIPLIER_BASE + ENRAGE_MULTIPLIER_PER_RANK * g.counter(attacker, "enrage_rank")
    } else {
        100
    };
    g.spell_damage(attacker, victim, total * percent / 100, PHYSICAL);
}

fn fervor_hit(g: &mut Game, attacker: usize, victim: usize) {
    let rank = g.rank_of(attacker, FERVOR);
    if rank == 0 {
        return;
    }
    let now = g.ticks();
    if g.counter(attacker, "fervor_ready") > now {
        return;
    }
    let mut stacks = if g.counter(attacker, "fervor_set") == 0 || g.counter(attacker, "fervor_target") != victim as i64 {
        g.set_counter(attacker, "fervor_set", 1);
        g.set_counter(attacker, "fervor_target", victim as i64);
        1
    } else {
        (g.counter(attacker, "fervor_stacks") + 1).min(FERVOR_MAX_STACKS)
    };
    if held(g, attacker, "break") {
        stacks = 0;
    }
    let bonus = (FERVOR_BASE + FERVOR_PER_RANK * rank) * stacks;
    let previous = g.counter(attacker, "fervor_bonus");
    g.add_stat(attacker, S_ATTACK_SPEED, bonus - previous);
    g.set_counter(attacker, "fervor_bonus", bonus);
    g.set_counter(attacker, "fervor_stacks", stacks);
    g.set_counter(attacker, "fervor_ready", now + FERVOR_COOLDOWN);
}

fn charge_overload(g: &mut Game, caster: usize) {
    if g.rank_of(caster, OVERLOAD) == 0 || held(g, caster, "break") {
        return;
    }
    g.set_counter(caster, "overload_charged", 1);
}

fn overload_hit(g: &mut Game, attacker: usize, victim: usize) {
    if g.counter(attacker, "overload_charged") == 0 {
        return;
    }
    let rank = g.rank_of(attacker, OVERLOAD);
    if rank == 0 || held(g, attacker, "break") {
        return;
    }
    g.set_counter(attacker, "overload_charged", 0);
    let (x, y) = g.position(victim);
    let owner = g.owner(attacker);
    let now = g.ticks();
    for unit in g.units_near(x, y, milli(OVERLOAD_RADIUS)) {
        if !g.alive(unit) || g.is_structure(unit) || !g.hostile(owner, g.owner(unit)) {
            continue;
        }
        g.spell_damage(attacker, unit, OVERLOAD_DAMAGE_BASE + OVERLOAD_DAMAGE_PER_RANK * rank, MAGICAL);
        if g.alive(unit) && !held(g, unit, "spell_immunity") {
            g.apply_slow(unit, OVERLOAD_SLOW_TICKS, OVERLOAD_MOVE_KEEP);
            if g.counter(unit, "overload_due") == 0 {
                g.add_stat(unit, S_ATTACK_SPEED, OVERLOAD_ATTACK_SPEED_CUT);
            }
            g.set_counter(unit, "overload_due", now + OVERLOAD_SLOW_TICKS);
            g.r.m.attack_spells.overloaded.insert(unit);
        }
    }
}

fn expire_overload(g: &mut Game) {
    let now = g.ticks();
    for unit in snapshot(&g.r.m.attack_spells.overloaded) {
        let due = g.counter(unit, "overload_due");
        if due != 0 && now < due && g.alive(unit) {
            continue;
        }
        if due != 0 {
            g.add_stat(unit, S_ATTACK_SPEED, -OVERLOAD_ATTACK_SPEED_CUT);
            g.set_counter(unit, "overload_due", 0);
        }
        g.r.m.attack_spells.overloaded.remove(&unit);
    }
}

fn cloak_hit(g: &mut Game, victim: usize) {
    if !g.is_attributed(victim) {
        return;
    }
    let rank = g.rank_of(victim, CLOAK);
    if rank == 0 {
        return;
    }
    let lost = g.counter(victim, "cloak_lost");
    if lost >= CLOAK_LAYERS {
        return;
    }
    let armor = by_rank(&CLOAK_ARMOR, rank) / CLOAK_LAYERS;
    let resist = by_rank(&CLOAK_RESIST, rank) / CLOAK_LAYERS;
    g.add_stat(victim, S_ARMOR, -armor);
    g.add_stat(victim, S_MAGIC_RESIST, -resist);
    let due = g.ticks() + CLOAK_RECOVER;
    g.set_counter(victim, "cloak_lost", lost + 1);
    g.set_counter(victim, "cloak_armor", armor);
    g.set_counter(victim, "cloak_resist", resist);
    g.set_counter(victim, "cloak_due", due);
    g.r.m.attack_spells.cloaked.insert(victim);
}

fn recover_cloak(g: &mut Game) {
    let now = g.ticks();
    for unit in snapshot(&g.r.m.attack_spells.cloaked) {
        let lost = g.counter(unit, "cloak_lost");
        if lost == 0 {
            g.r.m.attack_spells.cloaked.remove(&unit);
        } else if now >= g.counter(unit, "cloak_due") {
            let (armor, resist) = (g.counter(unit, "cloak_armor"), g.counter(unit, "cloak_resist"));
            g.add_stat(unit, S_ARMOR, armor);
            g.add_stat(unit, S_MAGIC_RESIST, resist);
            g.set_counter(unit, "cloak_lost", lost - 1);
            g.set_counter(unit, "cloak_due", now + CLOAK_RECOVER);
        }
    }
}

fn start_refraction(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, REFRACTION);
    if rank == 0 {
        return;
    }
    let until = g.ticks() + REFRACTION_DURATION;
    g.set_counter(caster, "refr_hits", rank + 2);
    g.set_counter(caster, "refr_attacks", rank + 2);
    g.set_counter(caster, "refr_bonus", by_rank(&REFRACTION_BONUS, rank));
    g.set_counter(caster, "refr_until", until);
}

fn give_back(g: &mut Game, victim: usize, amount: i64) {
    if g.alive(victim) {
        let hp = g.hp(victim) + amount;
        g.set_hp(victim, hp);
    }
}

fn refraction_absorb(g: &mut Game, victim: usize, dealt: i64) {
    let hits = g.counter(victim, "refr_hits");
    if hits <= 0 || g.ticks() >= g.counter(victim, "refr_until") {
        return;
    }
    g.set_counter(victim, "refr_hits", hits - 1);
    give_back(g, victim, dealt);
}

fn refraction_strike(g: &mut Game, attacker: usize, victim: usize) {
    let attacks = g.counter(attacker, "refr_attacks");
    if attacks <= 0 || g.ticks() >= g.counter(attacker, "refr_until") {
        return;
    }
    g.set_counter(attacker, "refr_attacks", attacks - 1);
    let bonus = g.counter(attacker, "refr_bonus");
    g.spell_damage(attacker, victim, bonus, PHYSICAL);
}

fn kraken_shell_hit(g: &mut Game, victim: usize, dealt: i64) {
    if !g.is_attributed(victim) {
        return;
    }
    let rank = g.rank_of(victim, KRAKEN_SHELL);
    if rank == 0 {
        return;
    }
    let block = dealt.min(by_rank(&KRAKEN_BLOCK, rank) * WHOLE);
    g.set_counter(victim, "kraken_blocked", block);
    give_back(g, victim, block);
}

fn start_living_armor(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, LIVING_ARMOR);
    if rank == 0 {
        return;
    }
    let target = match g.cast_target(caster) {
        Some(target) if g.alive(target) => target,
        _ => caster,
    };
    let until = g.ticks() + LIVING_ARMOR_DURATION;
    g.set_counter(target, "la_hits", by_rank(&LIVING_ARMOR_HITS, rank));
    g.set_counter(target, "la_block", by_rank(&LIVING_ARMOR_BLOCK, rank));
    g.set_counter(target, "la_until", until);
}

fn living_armor_hit(g: &mut Game, victim: usize, dealt: i64) {
    let hits = g.counter(victim, "la_hits");
    if hits <= 0 || g.ticks() >= g.counter(victim, "la_until") {
        return;
    }
    g.set_counter(victim, "la_hits", hits - 1);
    let block = dealt.min(g.counter(victim, "la_block") * WHOLE);
    give_back(g, victim, block);
}

fn start_siege(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, SIEGE);
    if rank == 0 {
        return;
    }
    let until = g.ticks() + SIEGE_DURATION;
    g.set_counter(caster, "siege_until", until);
    g.set_counter(caster, "siege_rank", rank);
    g.set_flying(caster, true);
    g.r.m.attack_spells.sieging.insert(caster);
}

fn siege_hit(g: &mut Game, attacker: usize, victim: usize) {
    let now = g.ticks();
    if now >= g.counter(attacker, "siege_until") || g.is_structure(victim) {
        return;
    }
    let slow = by_rank(&SIEGE_SLOW_PCT, g.counter(attacker, "siege_rank"));
    g.apply_slow(victim, SIEGE_SLOW_TICKS, WHOLE * (100 - slow) / 100);
    g.set_counter(victim, "burn_left", SIEGE_BURN_PULSES);
    g.set_counter(victim, "burn_source", attacker as i64);
    g.set_counter(victim, "burn_next", now + TICKS);
    g.r.m.attack_spells.burning.insert(victim);
}

fn step_siege(g: &mut Game) {
    let now = g.ticks();
    for unit in snapshot(&g.r.m.attack_spells.sieging) {
        let alive = g.alive(unit);
        if !alive || now >= g.counter(unit, "siege_until") {
            g.r.m.attack_spells.sieging.remove(&unit);
            g.set_counter(unit, "siege_until", 0);
            if alive {
                g.set_flying(unit, false);
            }
        }
    }
    for unit in snapshot(&g.r.m.attack_spells.burning) {
        let left = g.counter(unit, "burn_left");
        if !g.alive(unit) || left <= 0 {
            g.r.m.attack_spells.burning.remove(&unit);
        } else if now >= g.counter(unit, "burn_next") {
            g.set_counter(unit, "burn_left", left - 1);
            g.set_counter(unit, "burn_next", now + TICKS);
            let source = g.counter(unit, "burn_source") as usize;
            let amount = g.hp(unit) * SIEGE_BURN_PCT / (100 * WHOLE);
            g.spell_damage(source, unit, amount, MAGICAL);
        }
    }
}

fn snapshot(units: &BTreeSet<usize>) -> Vec<usize> {
    units.iter().copied().collect()
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        "storm_spirit_ball_lightning" | "storm_spirit_static_remnant" | "storm_spirit_electric_vortex" => charge_overload(g, caster),
        ENRAGE => start_enrage(g, caster),
        REFRACTION => start_refraction(g, caster),
        LIVING_ARMOR => start_living_armor(g, caster),
        SIEGE => start_siege(g, caster),
        _ => {}
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let victim = hit.victim as usize;
    let dealt = i64::from(hit.dealt);
    dispersion_hit(g, victim, dealt);
    refraction_absorb(g, victim, dealt);
    living_armor_hit(g, victim, dealt);
    cloak_hit(g, victim);
    let Ok(attacker) = usize::try_from(hit.attacker) else { return };
    if !hit.attack || !g.alive(attacker) || !g.alive(victim) {
        return;
    }
    if BEETLES.contains(&g.unit_kind(attacker).as_str()) {
        g.spell_damage(attacker, attacker, 1, PURE);
    }
    refraction_strike(g, attacker, victim);
    kraken_shell_hit(g, victim, dealt);
    siege_hit(g, attacker, victim);
    desolate_hit(g, attacker, victim);
    fury_swipes_hit(g, attacker, victim);
    overload_hit(g, attacker, victim);
    fervor_hit(g, attacker, victim);
}

pub fn on_tick(g: &mut Game) {
    expire_overload(g);
    recover_cloak(g);
    step_siege(g);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn fury_swipes_grow_with_each_hit_and_start_over_after_twelve_seconds() {
        let mut f = Field::duel();
        f.learn(FURY_SWIPES, 1);
        let (caster, foe) = (f.caster, f.foe);
        let owner = f.game().owner(caster);
        let key = format!("fury_total_{owner}");
        let hit = f.attack(1);
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.game().counter(foe, &key), 15);
        f.heal_to_full(foe);
        let before = f.w.hp[foe];
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.game().counter(foe, &key), 30);
        assert!(f.w.hp[foe] < before, "the stacks deal damage");
        f.w.ticks += FURY_WINDOW as u32 + 1;
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.game().counter(foe, &key), 15);
    }

    #[test]
    fn fervor_stacks_to_four_on_one_target_and_break_takes_the_speed_away() {
        let mut f = Field::duel();
        f.learn(FERVOR, 1);
        let caster = f.caster;
        let base = f.game().stat_value(caster, S_ATTACK_SPEED);
        let hit = f.attack(1);
        for _ in 0..6 {
            let foe = f.foe;
            f.heal_to_full(foe);
            on_hit(&mut f.game(), &hit);
            f.w.ticks += FERVOR_COOLDOWN as u32;
        }
        assert_eq!(f.game().stat_value(caster, S_ATTACK_SPEED) - base, 80);
        f.game().apply_status(caster, "break", 100);
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.game().stat_value(caster, S_ATTACK_SPEED), base);
    }

    #[test]
    fn refraction_gives_back_the_damage_of_its_counted_hits() {
        let mut f = Field::duel();
        let foe = f.foe;
        let until = f.game().ticks() + 100;
        f.game().set_counter(foe, "refr_hits", 1);
        f.game().set_counter(foe, "refr_until", until);
        let half = f.w.hp_max[foe] / 2;
        f.w.hp[foe] = half;
        let hit = HitRecord { attacker: -1, victim: foe as u32, dealt: 5 * WHOLE as i32, attack: false };
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.w.hp[foe], half + 5 * WHOLE as i32);
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.w.hp[foe], half + 5 * WHOLE as i32, "the count is used up");
    }

    #[test]
    fn a_cloak_loses_a_layer_per_hit_and_regains_one_every_four_seconds() {
        let mut f = Field::duel();
        let foe = f.foe;
        f.teach(foe, CLOAK, 4);
        let base = f.game().stat_value(foe, S_ARMOR);
        let hit = HitRecord { attacker: -1, victim: foe as u32, dealt: 1, attack: false };
        for _ in 0..6 {
            on_hit(&mut f.game(), &hit);
        }
        assert_eq!(f.game().stat_value(foe, S_ARMOR), base - 20, "four layers of five armour and no more");
        for _ in 0..4 {
            f.w.ticks += CLOAK_RECOVER as u32;
            on_tick(&mut f.game());
        }
        assert_eq!(f.game().stat_value(foe, S_ARMOR), base);
        assert_eq!(f.game().counter(foe, "cloak_lost"), 0);
    }
}
