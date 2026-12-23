use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Death, Game, TICKS, WHOLE};
use super::spell_lib::{dispel_negative, enemies_around, enemy_of, heal_percent, held, heroes, rank_of, scepter, slot_of, targetable_enemy};

const PHYSICAL: i64 = 1;
const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const PHYSICAL_SPELL_ATTACK: i64 = 33;
const MAX_HIT: i64 = 32_767;
const S_DAMAGE: usize = 0;
const S_ATTACK_SPEED: usize = 12;
const S_SPEED_PCT: usize = 19;
const S_ARMOR_X100: usize = 26;

#[derive(Default)]
pub struct State {
    hungry: BTreeMap<usize, usize>,
    pub(super) atrophy: BTreeMap<usize, Vec<i64>>,
    missing: BTreeSet<usize>,
    sleepers: BTreeSet<usize>,
    frozen: BTreeSet<usize>,
    shielded: BTreeSet<usize>,
    borrowing: BTreeSet<usize>,
    ruptured: BTreeSet<usize>,
    tracked: BTreeSet<usize>,
    gripping: BTreeSet<usize>,
    gooed: BTreeSet<usize>,
    fluxed: BTreeSet<usize>,
    firing: BTreeSet<usize>,
    trails: BTreeMap<usize, Vec<(i64, i64)>>,
    pits: Vec<Pit>,
    boosted: BTreeSet<usize>,
    wraiths: Vec<Wraith>,
    lassoed: BTreeSet<usize>,
    axes: Vec<AxePair>,
    rifts: Vec<Rift>,
    raging: BTreeSet<usize>,
    splits: Vec<Split>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State {
            hungry,
            atrophy,
            missing,
            sleepers,
            frozen,
            shielded,
            borrowing,
            ruptured,
            tracked,
            gripping,
            gooed,
            fluxed,
            firing,
            trails,
            pits,
            boosted,
            wraiths,
            lassoed,
            axes,
            rifts,
            raging,
            splits,
        } = self;
        for units in [missing, sleepers, frozen, shielded, borrowing, ruptured, tracked, gripping, gooed, fluxed, firing, boosted, lassoed, raging] {
            units.remove(&unit);
        }
        atrophy.remove(&unit);
        trails.remove(&unit);
        hungry.retain(|&held, other| held != unit && *other != unit);
        pits.retain(|pit| pit.caster != unit);
        for pit in pits {
            pit.hit.remove(&unit);
        }
        wraiths.retain(|wraith| wraith.caster != unit);
        axes.retain(|pair| pair.caster != unit);
        for pair in axes {
            pair.hit.remove(&unit);
        }
        rifts.retain(|rift| rift.caster != unit);
        splits.retain(|split| split.caster != unit);
        for split in splits {
            split.units.retain(|&part| part != unit);
        }
    }
}

fn state<'g>(g: &'g mut Game<'_>) -> &'g mut State {
    &mut g.r.m.trigger_spells_a_b
}

fn ids(set: &BTreeSet<usize>) -> Vec<usize> {
    set.iter().copied().collect()
}

fn by_rank<T: Copy>(row: &[T], rank: i64) -> T {
    row[(rank.clamp(1, row.len() as i64) - 1) as usize]
}

fn immune(g: &Game, unit: usize) -> bool {
    held(g, unit, "spell_immunity")
}

fn aimed_enemy(g: &Game, caster: usize) -> Option<usize> {
    let target = g.cast_target(caster);
    if targetable_enemy(g, caster, target) { target } else { None }
}

fn source_in(g: &Game, unit: usize, counter: &str) -> Option<usize> {
    usize::try_from(g.counter(unit, counter) - 1).ok()
}

fn alive_source(g: &Game, unit: usize, counter: &str) -> Option<usize> {
    source_in(g, unit, counter).filter(|&source| g.alive(source))
}

const MANA_VOID: &str = "antimage_mana_void";
const MANA_VOID_RADIUS_MILLI: i64 = 8_203;
const MANA_VOID_BASE_HUNDREDTHS: i64 = 35;
const MANA_VOID_PER_RANK_HUNDREDTHS: i64 = 25;

fn mana_void(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, MANA_VOID);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let missing = g.max_mana(target) - g.mana(target);
    let damage = MAX_HIT.min(((MANA_VOID_BASE_HUNDREDTHS + MANA_VOID_PER_RANK_HUNDREDTHS * rank) * missing).div_euclid(100));
    if damage <= 0 {
        return;
    }
    let (x, y) = g.position(target);
    g.spell_damage(caster, target, damage, MAGICAL);
    for unit in enemies_around(g, caster, x, y, MANA_VOID_RADIUS_MILLI) {
        if unit != target && !immune(g, unit) {
            g.spell_damage(caster, unit, damage, MAGICAL);
        }
    }
}

const DEATH_COIL: &str = "abaddon_death_coil";
const DEATH_COIL_HEAL: [i64; 4] = [100, 150, 200, 250];
const DEATH_COIL_COST: [i64; 4] = [75, 100, 125, 150];

fn death_coil(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, DEATH_COIL);
    let Some(target) = g.cast_target(caster) else { return };
    if rank == 0 || !g.alive(target) {
        return;
    }
    let left = g.hp(caster) - by_rank(&DEATH_COIL_COST, rank) * WHOLE;
    g.set_hp(caster, left.max(WHOLE));
    if !enemy_of(g, caster, target) && target != caster {
        let healed = g.hp(target) + by_rank(&DEATH_COIL_HEAL, rank) * WHOLE;
        g.set_hp(target, healed);
    }
}

const BATTLE_HUNGER_TICKS: i64 = 10 * TICKS;
const BATTLE_HUNGER_SPEED_PERCENT: i64 = 12;
const BATTLE_HUNGER_MAX_STACKS: i64 = 6;

fn sync_hunger_speed(g: &mut Game, axe: usize) {
    let afflicted = state(g).hungry.values().filter(|&&source| source == axe).count() as i64;
    let speed = afflicted.min(BATTLE_HUNGER_MAX_STACKS) * BATTLE_HUNGER_SPEED_PERCENT;
    let have = g.counter(axe, "hunger_speed");
    g.add_stat(axe, S_SPEED_PCT, speed - have);
    g.set_counter(axe, "hunger_speed", speed);
}

fn end_hunger(g: &mut Game, unit: usize) {
    let source = state(g).hungry.remove(&unit);
    g.set_counter(unit, "hunger_source", 0);
    g.set_counter(unit, "hunger_due", 0);
    if let Some(source) = source {
        sync_hunger_speed(g, source);
    }
}

fn battle_hunger(g: &mut Game, caster: usize) {
    let Some(target) = aimed_enemy(g, caster) else { return };
    let previous = state(g).hungry.insert(target, caster);
    g.set_counter(target, "hunger_source", caster as i64 + 1);
    let due = g.ticks() + BATTLE_HUNGER_TICKS;
    g.set_counter(target, "hunger_due", due);
    sync_hunger_speed(g, caster);
    if let Some(previous) = previous.filter(|&previous| previous != caster) {
        sync_hunger_speed(g, previous);
    }
}

fn expire_hunger(g: &mut Game) {
    let afflicted: Vec<usize> = state(g).hungry.keys().copied().collect();
    for unit in afflicted {
        if g.ticks() >= g.counter(unit, "hunger_due") || !g.alive(unit) {
            end_hunger(g, unit);
        }
    }
}

fn hunger_died(g: &mut Game, victim: usize, killer: Option<usize>) {
    if state(g).hungry.contains_key(&victim) {
        end_hunger(g, victim);
    }
    let Some(killer) = killer else { return };
    if state(g).hungry.contains_key(&killer) {
        g.clear_dots(killer);
        g.clear_status(killer, "slow");
        end_hunger(g, killer);
    }
}

const ATROPHY: &str = "abyssal_underlord_atrophy_aura";
const ATROPHY_RADIUS_MILLI: i64 = 14_063;
const ATROPHY_STACK_DAMAGE: i64 = 5;
const ATROPHY_SECONDS: [i64; 4] = [30, 35, 40, 45];
const ATROPHY_HERO_SECONDS: i64 = 30;

fn apply_atrophy(g: &mut Game, unit: usize, stacks: i64) {
    let damage = stacks * ATROPHY_STACK_DAMAGE;
    let have = g.counter(unit, "atrophy_damage");
    g.add_stat(unit, S_DAMAGE, damage - have);
    g.set_counter(unit, "atrophy_damage", damage);
    g.set_counter(unit, "atrophy_count", stacks);
}

fn atrophy_kill(g: &mut Game, victim: usize) {
    let (x, y) = g.position(victim);
    let owner = g.owner(victim);
    for unit in g.units_near(x, y, milli(ATROPHY_RADIUS_MILLI)) {
        if unit == victim || !g.is_hero(unit) || !g.alive(unit) || !g.hostile(g.owner(unit), owner) {
            continue;
        }
        let rank = rank_of(g, unit, ATROPHY);
        if rank <= 0 {
            continue;
        }
        let seconds = if g.is_hero(victim) { ATROPHY_HERO_SECONDS } else { by_rank(&ATROPHY_SECONDS, rank) };
        let due = g.ticks() + seconds * TICKS;
        let dues = state(g).atrophy.entry(unit).or_default();
        dues.push(due);
        let stacks = dues.len() as i64;
        apply_atrophy(g, unit, stacks);
    }
}

fn expire_atrophy(g: &mut Game) {
    let now = g.ticks();
    let mut atrophy = std::mem::take(&mut state(g).atrophy);
    atrophy.retain(|&unit, dues| {
        let before = dues.len();
        dues.retain(|&due| due > now);
        if dues.len() != before {
            apply_atrophy(g, unit, dues.len() as i64);
        }
        !dues.is_empty()
    });
    state(g).atrophy = atrophy;
}

const HAZE: &str = "brewmaster_drunken_haze";
const HAZE_PERCENT: [i64; 4] = [45, 55, 65, 75];
const HAZE_TICKS: i64 = 128;
const HAZE_RADIUS_MILLI: i64 = 3_125;
const BITE: &str = "broodmother_incapacitating_bite";
const BITE_PERCENT: [i64; 4] = [30, 40, 50, 60];
const BITE_TICKS: i64 = 32;

fn set_miss(g: &mut Game, unit: usize, percent: i64, ticks: i64) {
    let chance = (percent * WHOLE).div_euclid(100);
    let now = g.ticks();
    let due = g.counter(unit, "miss_due");
    if chance > g.counter(unit, "miss_q16") || now >= due {
        g.set_counter(unit, "miss_q16", chance);
    }
    g.set_counter(unit, "miss_due", due.max(now + ticks));
    state(g).missing.insert(unit);
}

fn expire_miss(g: &mut Game) {
    for unit in ids(&state(g).missing) {
        if g.ticks() >= g.counter(unit, "miss_due") || !g.alive(unit) {
            g.set_counter(unit, "miss_q16", 0);
            g.set_counter(unit, "miss_due", 0);
            state(g).missing.remove(&unit);
        }
    }
}

fn drunken_haze(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, HAZE);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let percent = by_rank(&HAZE_PERCENT, rank);
    let (x, y) = g.position(target);
    set_miss(g, target, percent, HAZE_TICKS);
    for unit in enemies_around(g, caster, x, y, HAZE_RADIUS_MILLI) {
        if !immune(g, unit) {
            set_miss(g, unit, percent, HAZE_TICKS);
        }
    }
}

fn bite_proc(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, BITE);
    let target = g.strike_of(caster).target;
    if rank == 0 || !targetable_enemy(g, caster, target) {
        return;
    }
    if let Some(target) = target {
        set_miss(g, target, by_rank(&BITE_PERCENT, rank), BITE_TICKS);
    }
}

const BLOODRAGE: &str = "bloodseeker_bloodrage";
const BLOODRAGE_PERCENT: [i64; 4] = [19, 21, 23, 25];
const BLOODRAGE_TICKS: [i64; 4] = [144, 160, 176, 192];

fn bloodrage(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, BLOODRAGE).min(BLOODRAGE_PERCENT.len() as i64);
    let target = g.cast_target(caster).unwrap_or(caster);
    if rank == 0 || !g.alive(target) {
        return;
    }
    g.set_counter(target, "rage_rank", rank);
    g.set_counter(target, "rage_source", caster as i64 + 1);
    let due = g.ticks() + by_rank(&BLOODRAGE_TICKS, rank);
    g.set_counter(target, "rage_due", due);
}

fn raged(g: &Game, unit: usize) -> bool {
    g.counter(unit, "rage_due") > g.ticks()
}

fn rage_died(g: &mut Game, victim: usize, killer: Option<usize>) {
    if raged(g, victim) {
        let percent = by_rank(&BLOODRAGE_PERCENT, g.counter(victim, "rage_rank"));
        if let Some(source) = source_in(g, victim, "rage_source") {
            heal_percent(g, source, percent);
        }
    }
    if let Some(killer) = killer.filter(|&killer| raged(g, killer)) {
        let percent = by_rank(&BLOODRAGE_PERCENT, g.counter(killer, "rage_rank"));
        heal_percent(g, killer, percent);
    }
}

const NIGHTMARE: &str = "bane_nightmare";
const NIGHTMARE_TICKS: [i64; 4] = [64, 80, 96, 112];
const NIGHTMARE_PER_SECOND: i64 = 20;

fn start_sleep(g: &mut Game, unit: usize, source: usize, rank: i64) {
    let ticks = by_rank(&NIGHTMARE_TICKS, rank);
    let now = g.ticks();
    g.apply_status(unit, "stun", ticks);
    g.set_counter(unit, "nightmare_source", source as i64 + 1);
    g.set_counter(unit, "nightmare_rank", rank);
    g.set_counter(unit, "nightmare_due", now + ticks);
    g.set_counter(unit, "nightmare_next", now + TICKS);
    state(g).sleepers.insert(unit);
}

fn end_sleep(g: &mut Game, unit: usize) {
    g.set_counter(unit, "nightmare_due", 0);
    state(g).sleepers.remove(&unit);
}

fn nightmare(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, NIGHTMARE).min(NIGHTMARE_TICKS.len() as i64);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank != 0 {
        start_sleep(g, target, caster, rank);
    }
}

fn pulse_sleepers(g: &mut Game) {
    for unit in ids(&state(g).sleepers) {
        let now = g.ticks();
        if !g.alive(unit) || now >= g.counter(unit, "nightmare_due") {
            end_sleep(g, unit);
        } else if now >= g.counter(unit, "nightmare_next") {
            g.set_counter(unit, "nightmare_next", now + TICKS);
            if let Some(source) = alive_source(g, unit, "nightmare_source") {
                g.spell_damage(source, unit, NIGHTMARE_PER_SECOND, PURE);
            }
        }
    }
}

fn wake_sleeper(g: &mut Game, attacker: usize, victim: usize) {
    if !state(g).sleepers.contains(&victim) {
        return;
    }
    let source = source_in(g, victim, "nightmare_source");
    if source == Some(attacker) {
        return;
    }
    let rank = g.counter(victim, "nightmare_rank");
    g.clear_status(victim, "stun");
    end_sleep(g, victim);
    let Some(source) = source else { return };
    if g.alive(attacker) && enemy_of(g, victim, attacker) && !immune(g, attacker) && g.alive(source) {
        start_sleep(g, attacker, source, rank);
    }
}

const COLD_FEET: &str = "ancient_apparition_cold_feet";
const COLD_FEET_RADIUS_MILLI: i64 = 11_953;
const COLD_FEET_WAIT: i64 = 62;
const COLD_FEET_STUN: [i64; 4] = [20, 32, 44, 56];

fn cold_feet(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, COLD_FEET).min(COLD_FEET_STUN.len() as i64);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let (x, y) = g.position(target);
    g.set_counter(target, "feet_x", x);
    g.set_counter(target, "feet_y", y);
    g.set_counter(target, "feet_rank", rank);
    let due = g.ticks() + COLD_FEET_WAIT;
    g.set_counter(target, "feet_due", due);
    state(g).frozen.insert(target);
}

fn check_feet(g: &mut Game) {
    for unit in ids(&state(g).frozen) {
        let (mark_x, mark_y) = (g.counter(unit, "feet_x"), g.counter(unit, "feet_y"));
        let escaped = !g.alive(unit) || !g.within(unit, mark_x, mark_y, COLD_FEET_RADIUS_MILLI);
        if !escaped && g.ticks() < g.counter(unit, "feet_due") {
            continue;
        }
        if !escaped {
            let stun = by_rank(&COLD_FEET_STUN, g.counter(unit, "feet_rank"));
            g.apply_status(unit, "stun", stun);
        }
        g.set_counter(unit, "feet_due", 0);
        state(g).frozen.remove(&unit);
    }
}

const APHOTIC: &str = "abaddon_aphotic_shield";
const APHOTIC_AMOUNT: [i64; 4] = [110, 140, 170, 200];
const APHOTIC_RADIUS_MILLI: i64 = 10_938;
const APHOTIC_TICKS: i64 = 15 * TICKS;

fn aphotic_shield(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, APHOTIC).min(APHOTIC_AMOUNT.len() as i64);
    let Some(target) = g.cast_target(caster) else { return };
    if rank == 0 || !g.alive(target) {
        return;
    }
    dispel_negative(g, target);
    g.set_counter(target, "aphotic_source", caster as i64 + 1);
    g.set_counter(target, "aphotic_rank", rank);
    let due = g.ticks() + APHOTIC_TICKS;
    g.set_counter(target, "aphotic_due", due);
    state(g).shielded.insert(target);
}

fn release_aphotic(g: &mut Game, unit: usize) {
    let amount = by_rank(&APHOTIC_AMOUNT, g.counter(unit, "aphotic_rank"));
    g.set_counter(unit, "aphotic_due", 0);
    state(g).shielded.remove(&unit);
    let Some(source) = alive_source(g, unit, "aphotic_source") else { return };
    let (x, y) = g.position(unit);
    for enemy in enemies_around(g, source, x, y, APHOTIC_RADIUS_MILLI) {
        if !immune(g, enemy) {
            g.spell_damage(source, enemy, amount, MAGICAL);
        }
    }
}

fn watch_aphotic(g: &mut Game) {
    for unit in ids(&state(g).shielded) {
        if !g.alive(unit) || g.ticks() >= g.counter(unit, "aphotic_due") || g.shield_of(unit) <= 0 {
            release_aphotic(g, unit);
        }
    }
}

const BORROWED_TIME: &str = "abaddon_borrowed_time";
const BORROWED_TIME_SECONDS: [i64; 3] = [4, 5, 6];
const BORROWED_TIME_COOLDOWN_SECONDS: [i64; 3] = [60, 50, 40];
const BORROWED_TIME_THRESHOLD: i64 = 400 * WHOLE;

fn borrow_time(g: &mut Game, unit: usize, rank: i64) {
    let ticks = by_rank(&BORROWED_TIME_SECONDS, rank) * TICKS;
    dispel_negative(g, unit);
    g.apply_status(unit, "death_prevention", ticks);
    let due = g.ticks() + ticks;
    g.set_counter(unit, "borrow_due", due);
    state(g).borrowing.insert(unit);
}

fn borrowed_time(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, BORROWED_TIME);
    if rank > 0 {
        borrow_time(g, caster, rank);
    }
}

fn borrowed_hit(g: &mut Game, victim: usize, dealt: i64) {
    if state(g).borrowing.contains(&victim) && g.ticks() < g.counter(victim, "borrow_due") {
        if g.alive(victim) {
            let healed = g.hp(victim) + 2 * dealt;
            g.set_hp(victim, healed);
        }
        return;
    }
    if !g.is_hero(victim) || !g.alive(victim) || g.hp(victim) >= BORROWED_TIME_THRESHOLD {
        return;
    }
    let Some(slot) = slot_of(g, victim, BORROWED_TIME) else { return };
    if held(g, victim, "break") || g.unit_cooldown(victim, slot) > 0 {
        return;
    }
    let rank = g.skill_rank(victim, slot);
    if rank == 0 {
        return;
    }
    g.set_ability_cooldown(victim, slot, by_rank(&BORROWED_TIME_COOLDOWN_SECONDS, rank) * TICKS);
    borrow_time(g, victim, rank);
}

fn expire_borrowing(g: &mut Game) {
    for unit in ids(&state(g).borrowing) {
        if g.ticks() >= g.counter(unit, "borrow_due") || !g.alive(unit) {
            g.set_counter(unit, "borrow_due", 0);
            state(g).borrowing.remove(&unit);
        }
    }
}

const RUPTURE: &str = "bloodseeker_rupture";
const RUPTURE_PERCENT: [i64; 3] = [20, 40, 60];
const RUPTURE_TICKS: i64 = 12 * TICKS;
const RUPTURE_CHARGE_TICKS: i64 = 640;
const MILLI_PER_WAR3_UNIT: f64 = 15.625;

fn rupture(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, RUPTURE).min(RUPTURE_PERCENT.len() as i64);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let now = g.ticks();
    let (x, y) = g.position(target);
    g.set_counter(target, "rupture_x", x);
    g.set_counter(target, "rupture_y", y);
    g.set_counter(target, "rupture_rank", rank);
    g.set_counter(target, "rupture_source", caster as i64 + 1);
    g.set_counter(target, "rupture_carry", 0);
    g.set_counter(target, "rupture_due", now + RUPTURE_TICKS);
    state(g).ruptured.insert(target);
    if !scepter(g, caster) {
        return;
    }
    if let Some(slot) = slot_of(g, caster, RUPTURE) {
        if now >= g.counter(caster, "rupture_charge_at") {
            g.set_counter(caster, "rupture_charge_at", now + RUPTURE_CHARGE_TICKS);
            g.set_ability_cooldown(caster, slot, 0);
        }
    }
}

fn rupture_thousandths(dx: i64, dy: i64, rank: i64) -> i64 {
    let moved_milli = (((dx * dx + dy * dy) as f64).sqrt() * 1000.0 / WHOLE as f64).floor();
    (moved_milli * by_rank(&RUPTURE_PERCENT, rank) as f64 / (MILLI_PER_WAR3_UNIT * 100.0) * 1000.0).floor() as i64
}

fn pulse_rupture(g: &mut Game) {
    for unit in ids(&state(g).ruptured) {
        if !g.alive(unit) || g.ticks() >= g.counter(unit, "rupture_due") {
            g.set_counter(unit, "rupture_due", 0);
            state(g).ruptured.remove(&unit);
            continue;
        }
        let (x, y) = g.position(unit);
        let (dx, dy) = (x - g.counter(unit, "rupture_x"), y - g.counter(unit, "rupture_y"));
        g.set_counter(unit, "rupture_x", x);
        g.set_counter(unit, "rupture_y", y);
        if dx == 0 && dy == 0 {
            continue;
        }
        let carry = g.counter(unit, "rupture_carry") + rupture_thousandths(dx, dy, g.counter(unit, "rupture_rank"));
        let whole = carry.div_euclid(1000);
        g.set_counter(unit, "rupture_carry", carry - whole * 1000);
        if whole > 0 {
            if let Some(source) = alive_source(g, unit, "rupture_source") {
                g.spell_damage(source, unit, whole.min(MAX_HIT), PURE);
            }
        }
    }
}

const TRACK: &str = "bounty_hunter_track";
const TRACK_TICKS: i64 = 30 * TICKS;
const TRACK_OWN_GOLD: [i64; 3] = [200, 275, 350];
const TRACK_ALLY_GOLD: [i64; 3] = [40, 80, 120];
const TRACK_RADIUS_MILLI: i64 = 14_844;
const TRACK_SPEED_PERCENT: i64 = 20;
const TRACK_PERIOD: i64 = 8;

fn track(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, TRACK).min(TRACK_OWN_GOLD.len() as i64);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    g.set_counter(target, "track_source", caster as i64 + 1);
    g.set_counter(target, "track_rank", rank);
    let due = g.ticks() + TRACK_TICKS;
    g.set_counter(target, "track_due", due);
    state(g).tracked.insert(target);
}

fn pulse_track(g: &mut Game) {
    for unit in ids(&state(g).tracked) {
        let source = source_in(g, unit, "track_source");
        let live = g.alive(unit) && g.counter(unit, "track_due") > g.ticks();
        let (x, y) = if g.alive(unit) { g.position(unit) } else { (0, 0) };
        if let Some(source) = source {
            for hero in heroes(g) {
                if !g.alive(hero) || enemy_of(g, source, hero) || hero == unit {
                    continue;
                }
                let want = if live && g.within(hero, x, y, TRACK_RADIUS_MILLI) { TRACK_SPEED_PERCENT } else { 0 };
                let have = g.counter(hero, "track_speed");
                if want != have {
                    g.add_stat(hero, S_SPEED_PCT, want - have);
                    g.set_counter(hero, "track_speed", want);
                }
            }
        }
        if !live {
            state(g).tracked.remove(&unit);
        }
    }
}

fn track_died(g: &mut Game, victim: usize) {
    if g.counter(victim, "track_due") <= g.ticks() {
        return;
    }
    let source = source_in(g, victim, "track_source");
    let rank = g.counter(victim, "track_rank");
    g.set_counter(victim, "track_due", 0);
    let Some(source) = source else { return };
    if rank == 0 {
        return;
    }
    g.cmd_add_gold(g.owner(source), by_rank(&TRACK_OWN_GOLD, rank));
    let (x, y) = g.position(victim);
    for unit in g.units_near(x, y, milli(TRACK_RADIUS_MILLI)) {
        if unit != source && g.alive(unit) && g.is_hero(unit) && !enemy_of(g, source, unit) {
            g.cmd_add_gold(g.owner(unit), by_rank(&TRACK_ALLY_GOLD, rank));
        }
    }
}

const BRISTLEBACK: &str = "bristleback_bristleback";
const QUILL_SPRAY: &str = "bristleback_quill_spray";
const BRISTLE_BACK_PERCENT: [i64; 4] = [16, 24, 32, 40];
const BRISTLE_SIDE_PERCENT: [i64; 4] = [8, 12, 16, 20];
const BRISTLE_BACK_TURNS: i64 = 12_743;
const BRISTLE_SIDE_TURNS: i64 = 20_024;
const BRISTLE_TRIGGER: i64 = 230 * WHOLE;
const BRISTLE_IGNORED_HIT: i64 = 5 * WHOLE;
const QUILL_RADIUS_MILLI: i64 = 10_156;
const QUILL_STACK: i64 = 25;
const QUILL_STACK_TICKS: i64 = 14 * TICKS;
const QUILL_CAP: i64 = 400;

fn turn_gap(a: i64, b: i64) -> i64 {
    let gap = (a - b).abs() % WHOLE;
    if gap > WHOLE / 2 { WHOLE - gap } else { gap }
}

fn quill_pass(g: &mut Game, owner: usize, stacks_only: bool) {
    let mut rank = rank_of(g, owner, QUILL_SPRAY);
    if rank == 0 {
        rank = rank_of(g, owner, BRISTLEBACK);
    }
    if rank == 0 {
        return;
    }
    let (x, y) = g.position(owner);
    for unit in enemies_around(g, owner, x, y, QUILL_RADIUS_MILLI) {
        if immune(g, unit) {
            continue;
        }
        let now = g.ticks();
        let stacked = if g.counter(unit, "quill_due") > now { g.counter(unit, "quill_stack") } else { 0 };
        let base = 20 * rank;
        let total = QUILL_CAP.min(base + stacked);
        let damage = if stacks_only { total - base } else { total };
        if damage > 0 {
            g.spell_damage(owner, unit, damage, PHYSICAL);
        }
        g.set_counter(unit, "quill_stack", QUILL_CAP.min(stacked + QUILL_STACK));
        g.set_counter(unit, "quill_due", now + QUILL_STACK_TICKS);
    }
}

fn bristleback_hit(g: &mut Game, attacker: usize, victim: usize, dealt: i64) {
    if dealt <= BRISTLE_IGNORED_HIT || !g.is_hero(victim) || !g.alive(victim) || g.counter(victim, "bristle_off") > g.ticks() {
        return;
    }
    let rank = rank_of(g, victim, BRISTLEBACK);
    if rank == 0 || held(g, victim, "break") {
        return;
    }
    let (ax, ay) = g.position(attacker);
    let (vx, vy) = g.position(victim);
    let Some(toward) = g.bearing(vx - ax, vy - ay) else { return };
    let gap = turn_gap(g.unit_heading(victim), toward);
    if gap <= BRISTLE_BACK_TURNS {
        let back = (dealt * by_rank(&BRISTLE_BACK_PERCENT, rank)).div_euclid(100);
        let healed = g.hp(victim) + back;
        g.set_hp(victim, healed);
        let taken = g.counter(victim, "bristle_acc") + dealt - back;
        if taken > BRISTLE_TRIGGER {
            g.set_counter(victim, "bristle_acc", 0);
            quill_pass(g, victim, false);
        } else {
            g.set_counter(victim, "bristle_acc", taken);
        }
    } else if gap <= BRISTLE_SIDE_TURNS {
        let healed = g.hp(victim) + (dealt * by_rank(&BRISTLE_SIDE_PERCENT, rank)).div_euclid(100);
        g.set_hp(victim, healed);
    }
}

const TEMPEST: &str = "arc_warden_tempest_double";
const TEMPEST_LIFE: i64 = 320;
const TEMPEST_OFFSET_MILLI: i64 = 3_000;

fn tempest_double(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, TEMPEST);
    if rank == 0 {
        return;
    }
    let lost = 45 - 15 * rank;
    let kept = (g.mana(caster) * (100 - lost)).div_euclid(100);
    g.set_mana(caster, kept);
    let (x, y) = g.position(caster);
    let Some(copy) = g.spawn_image(caster, x + milli(TEMPEST_OFFSET_MILLI), y, TEMPEST_LIFE, 100, 100) else { return };
    for row in g.unit_abilities(caster) {
        let rank = g.skill_rank(caster, row.slot);
        g.set_skill_rank(copy, row.slot, rank);
    }
    for row in g.unit_items(caster) {
        g.cmd_give_item(copy, &row.name, row.count);
    }
}

const FIENDS_GRIP: &str = "bane_fiend_s_grip";
const FIENDS_GRIP_PERCENT: i64 = 5;
const FIENDS_GRIP_SECONDS: i64 = 5;
const FIENDS_GRIP_SCEPTER_EXTRA: [i64; 3] = [55, 60, 55];

fn fiends_grip(g: &mut Game, caster: usize) {
    let Some(target) = aimed_enemy(g, caster) else { return };
    let rank = rank_of(g, caster, FIENDS_GRIP).min(3);
    let now = g.ticks();
    g.apply_status(target, "revealed", FIENDS_GRIP_SECONDS * TICKS);
    g.set_counter(caster, "grip_rank", rank);
    g.set_counter(caster, "grip_target", target as i64 + 1);
    g.set_counter(caster, "grip_left", FIENDS_GRIP_SECONDS);
    g.set_counter(caster, "grip_next", now + TICKS);
    state(g).gripping.insert(caster);
}

fn gripped_target(g: &Game, caster: usize) -> Option<usize> {
    let target = alive_source(g, caster, "grip_target")?;
    (g.alive(caster) && g.counter(caster, "grip_left") > 0 && held(g, target, "stun")).then_some(target)
}

fn pulse_grips(g: &mut Game) {
    for caster in ids(&state(g).gripping) {
        let Some(target) = gripped_target(g, caster) else {
            g.set_counter(caster, "grip_left", 0);
            state(g).gripping.remove(&caster);
            continue;
        };
        let now = g.ticks();
        if now < g.counter(caster, "grip_next") {
            continue;
        }
        g.set_counter(caster, "grip_next", now + TICKS);
        let left = g.counter(caster, "grip_left") - 1;
        g.set_counter(caster, "grip_left", left);
        let held_mana = g.mana(target);
        let moved = held_mana.min((g.max_mana(target) * FIENDS_GRIP_PERCENT).div_euclid(100));
        g.set_mana(target, held_mana - moved);
        let gained = g.mana(caster) + moved;
        g.set_mana(caster, gained);
        if scepter(g, caster) {
            let extra = by_rank(&FIENDS_GRIP_SCEPTER_EXTRA, g.counter(caster, "grip_rank"));
            g.spell_damage(caster, target, extra, MAGICAL);
        }
    }
}

const GOO: &str = "bristleback_viscous_nasal_goo";
const GOO_TICKS: i64 = 80;
const GOO_MAX_STACKS: i64 = 4;
const GOO_SCEPTER_MILLI: i64 = 10_938;

fn set_goo_armor(g: &mut Game, unit: usize, hundredths: i64) {
    let have = g.counter(unit, "goo_armor");
    g.add_stat(unit, S_ARMOR_X100, hundredths - have);
    g.set_counter(unit, "goo_armor", hundredths);
}

fn goo_one(g: &mut Game, rank: i64, target: usize) {
    let now = g.ticks();
    let before = if g.counter(target, "goo_due") > now { g.counter(target, "goo_stacks") } else { 0 };
    let stacks = (before + 1).min(GOO_MAX_STACKS);
    g.set_counter(target, "goo_stacks", stacks);
    g.set_counter(target, "goo_due", now + GOO_TICKS);
    g.apply_slow(target, GOO_TICKS, (WHOLE * (100 - (20 + 3 * rank * stacks))).div_euclid(100));
    set_goo_armor(g, target, -(100 + 40 * (rank - 1)) * stacks);
    state(g).gooed.insert(target);
}

fn viscous_nasal_goo(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, GOO).min(4);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    goo_one(g, rank, target);
    if !scepter(g, caster) {
        return;
    }
    let (x, y) = g.position(caster);
    for unit in enemies_around(g, caster, x, y, GOO_SCEPTER_MILLI) {
        if unit != target && !immune(g, unit) {
            goo_one(g, rank, unit);
        }
    }
}

fn expire_goo(g: &mut Game) {
    for unit in ids(&state(g).gooed) {
        if g.ticks() >= g.counter(unit, "goo_due") || !g.alive(unit) {
            set_goo_armor(g, unit, 0);
            g.set_counter(unit, "goo_stacks", 0);
            g.set_counter(unit, "goo_due", 0);
            state(g).gooed.remove(&unit);
        }
    }
}

const FLUX: &str = "arc_warden_flux";
const FLUX_TICKS: i64 = 96;
const FLUX_PERIOD: i64 = 8;
const FLUX_ALONE_MILLI: i64 = 3_906;
const FLUX_SLOW_MUL: i64 = 32_768;

fn flux(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, FLUX).min(4);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let now = g.ticks();
    g.set_counter(target, "flux_source", caster as i64 + 1);
    g.set_counter(target, "flux_rank", rank);
    g.set_counter(target, "flux_due", now + FLUX_TICKS);
    g.set_counter(target, "flux_next", now);
    state(g).fluxed.insert(target);
}

fn flux_alone(g: &Game, caster: usize, unit: usize) -> bool {
    let (x, y) = g.position(unit);
    enemies_around(g, caster, x, y, FLUX_ALONE_MILLI).into_iter().all(|other| other == unit)
}

fn pulse_flux(g: &mut Game) {
    for unit in ids(&state(g).fluxed) {
        let now = g.ticks();
        let source = alive_source(g, unit, "flux_source").filter(|_| g.alive(unit) && now < g.counter(unit, "flux_due"));
        let Some(source) = source else {
            g.set_counter(unit, "flux_due", 0);
            state(g).fluxed.remove(&unit);
            continue;
        };
        if now < g.counter(unit, "flux_next") {
            continue;
        }
        g.set_counter(unit, "flux_next", now + FLUX_PERIOD);
        if flux_alone(g, source, unit) {
            g.apply_slow(unit, FLUX_PERIOD + 4, FLUX_SLOW_MUL);
            let damage = (15 * g.counter(unit, "flux_rank")).div_euclid(2);
            g.spell_damage(source, unit, damage, MAGICAL);
        }
    }
}

const FIREFLY: &str = "batrider_firefly";
const FIREFLY_TICKS: i64 = 288;
const FIREFLY_STEP_MILLI: i64 = 1_953;
const FIREFLY_RADIUS_MILLI: i64 = 3_516;
const FIREFLY_PERIOD: i64 = 8;
const FIREFLY_TRAIL_CAP: usize = 24;

fn firefly(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, FIREFLY).min(4);
    if rank == 0 {
        return;
    }
    let now = g.ticks();
    let here = g.position(caster);
    state(g).trails.insert(caster, vec![here]);
    g.set_counter(caster, "firefly_rank", rank);
    g.set_counter(caster, "firefly_due", now + FIREFLY_TICKS);
    g.set_counter(caster, "firefly_next", now + FIREFLY_PERIOD);
    state(g).firing.insert(caster);
}

fn burn_trail(g: &mut Game, caster: usize, trail: &[(i64, i64)]) {
    let damage = 10 * g.counter(caster, "firefly_rank") - 5;
    let mut burnt = BTreeSet::new();
    for &(x, y) in trail {
        for unit in enemies_around(g, caster, x, y, FIREFLY_RADIUS_MILLI) {
            if !burnt.contains(&unit) && !immune(g, unit) {
                burnt.insert(unit);
                g.spell_damage(caster, unit, damage, MAGICAL);
            }
        }
    }
}

fn run_firefly(g: &mut Game) {
    for caster in ids(&state(g).firing) {
        let now = g.ticks();
        if !g.alive(caster) || now >= g.counter(caster, "firefly_due") {
            g.set_counter(caster, "firefly_due", 0);
            state(g).firing.remove(&caster);
            state(g).trails.remove(&caster);
            continue;
        }
        let mut trail = state(g).trails.remove(&caster).unwrap_or_default();
        if trail.last().is_none_or(|&(x, y)| !g.within(caster, x, y, FIREFLY_STEP_MILLI)) {
            trail.push(g.position(caster));
            if trail.len() > FIREFLY_TRAIL_CAP {
                trail.remove(0);
            }
        }
        if now >= g.counter(caster, "firefly_next") {
            g.set_counter(caster, "firefly_next", now + FIREFLY_PERIOD);
            burn_trail(g, caster, &trail);
        }
        state(g).trails.insert(caster, trail);
    }
}

const THUNDER_CLAP: &str = "brewmaster_thunder_clap";
const THUNDER_CLAP_RADIUS_MILLI: i64 = 6_250;
const THUNDER_CLAP_TICKS: i64 = 128;
const THUNDER_CLAP_SLOW_MUL: [i64; 4] = [49_152, 42_598, 36_045, 29_491];

fn thunder_clap(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, THUNDER_CLAP);
    if rank == 0 {
        return;
    }
    let (x, y) = g.position(caster);
    for unit in enemies_around(g, caster, x, y, THUNDER_CLAP_RADIUS_MILLI) {
        if !g.is_hero(unit) && !immune(g, unit) {
            g.apply_slow(unit, THUNDER_CLAP_TICKS, by_rank(&THUNDER_CLAP_SLOW_MUL, rank));
        }
    }
}

const PIT: &str = "abyssal_underlord_pit_of_malice";
const PIT_RADIUS_MILLI: i64 = 4_688;
const PIT_TICKS: i64 = 112;
const PIT_DAMAGE: i64 = 100;
const PIT_ROOT: [i64; 4] = [16, 24, 32, 40];

struct Pit {
    caster: usize,
    rank: i64,
    x: i64,
    y: i64,
    due: i64,
    hit: BTreeSet<usize>,
}

fn pit_of_malice(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, PIT);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let due = g.ticks() + PIT_TICKS;
    state(g).pits.push(Pit { caster, rank, x, y, due, hit: BTreeSet::new() });
}

fn step_pit(g: &mut Game, pit: &mut Pit) -> bool {
    if !g.alive(pit.caster) {
        return false;
    }
    for unit in g.units_near(pit.x, pit.y, milli(PIT_RADIUS_MILLI)) {
        if pit.hit.contains(&unit) || !g.alive(unit) || !enemy_of(g, pit.caster, unit) || g.is_structure(unit) || immune(g, unit) {
            continue;
        }
        pit.hit.insert(unit);
        g.spell_damage(pit.caster, unit, PIT_DAMAGE, MAGICAL);
        g.apply_status(unit, "root", by_rank(&PIT_ROOT, pit.rank));
    }
    g.ticks() < pit.due
}

fn run_pits(g: &mut Game) {
    let mut pits = std::mem::take(&mut state(g).pits);
    pits.retain_mut(|pit| step_pit(g, pit));
    state(g).pits = pits;
}

const BACKSTAB: &str = "bounty_hunter_wind_walk";
const BACKSTAB_TICKS: [i64; 4] = [320, 400, 480, 560];
const BACKSTAB_PER_RANK: i64 = 30;

fn backstab(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, BACKSTAB).min(BACKSTAB_TICKS.len() as i64);
    if rank == 0 {
        return;
    }
    let until = g.ticks() + by_rank(&BACKSTAB_TICKS, rank);
    g.set_counter(caster, "backstab_until", until);
    g.set_counter(caster, "backstab_rank", rank);
}

fn backstab_hit(g: &mut Game, attacker: usize, victim: usize) {
    if g.counter(attacker, "backstab_until") <= g.ticks() || !g.alive(victim) || g.is_structure(victim) || !enemy_of(g, attacker, victim) {
        return;
    }
    let rank = g.counter(attacker, "backstab_rank");
    g.set_counter(attacker, "backstab_until", 0);
    g.spell_damage(attacker, victim, BACKSTAB_PER_RANK * rank, PHYSICAL);
}

const SPIDERLINGS: &str = "broodmother_spawn_spiderlings";
const SPIDERLING_KIND: &str = "broodmother_spiderling";
const SPIDER_MARK_TICKS: i64 = 96;
const SPIDERLING_LIFE: i64 = 960;

fn spawn_spiderlings(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster) else { return };
    if !g.alive(target) || !enemy_of(g, caster, target) {
        return;
    }
    g.set_counter(target, "spider_by", caster as i64 + 1);
    let due = g.ticks() + SPIDER_MARK_TICKS;
    g.set_counter(target, "spider_due", due);
}

fn spiderlings_died(g: &mut Game, victim: usize) {
    if g.counter(victim, "spider_due") <= g.ticks() {
        return;
    }
    let owner = source_in(g, victim, "spider_by");
    g.set_counter(victim, "spider_due", 0);
    let Some(owner) = owner else { return };
    let rank = rank_of(g, owner, SPIDERLINGS).clamp(1, 4);
    let (x, y) = g.position(victim);
    let Some(kind) = g.unit_index(SPIDERLING_KIND) else { return };
    for _ in 0..rank {
        g.timed_spawn(owner, kind, SPIDERLING_LIFE, x, y);
    }
}

const FROSTMOURNE: &str = "abaddon_frostmourne";
const FROSTMOURNE_ATTACK_SPEED: [i64; 4] = [10, 20, 30, 40];
const FROSTMOURNE_SPEED_PERCENT: i64 = 15;
const FROSTMOURNE_TICKS: i64 = 40;

fn set_frost_boost(g: &mut Game, unit: usize, attack: i64, speed: i64) {
    let (had_attack, had_speed) = (g.counter(unit, "frost_attack"), g.counter(unit, "frost_speed"));
    g.add_stat(unit, S_ATTACK_SPEED, attack - had_attack);
    g.add_stat(unit, S_SPEED_PCT, speed - had_speed);
    g.set_counter(unit, "frost_attack", attack);
    g.set_counter(unit, "frost_speed", speed);
}

fn frostmourne_proc(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, FROSTMOURNE).min(FROSTMOURNE_ATTACK_SPEED.len() as i64);
    let Some(target) = g.strike_of(caster).target else { return };
    if rank == 0 || !g.alive(target) {
        return;
    }
    let due = g.ticks() + FROSTMOURNE_TICKS;
    g.set_counter(target, "frost_mark_due", due);
    g.set_counter(target, "frost_mark_rank", rank);
}

fn frostmourne_hit(g: &mut Game, attacker: usize, victim: usize) {
    if g.counter(victim, "frost_mark_due") <= g.ticks() || !enemy_of(g, attacker, victim) || !g.alive(attacker) {
        return;
    }
    let rank = g.counter(victim, "frost_mark_rank");
    set_frost_boost(g, attacker, by_rank(&FROSTMOURNE_ATTACK_SPEED, rank), FROSTMOURNE_SPEED_PERCENT);
    let due = g.ticks() + FROSTMOURNE_TICKS;
    g.set_counter(attacker, "frost_boost_due", due);
    state(g).boosted.insert(attacker);
}

fn expire_frost_boost(g: &mut Game) {
    for unit in ids(&state(g).boosted) {
        if g.ticks() >= g.counter(unit, "frost_boost_due") || !g.alive(unit) {
            set_frost_boost(g, unit, 0, 0);
            g.set_counter(unit, "frost_boost_due", 0);
            state(g).boosted.remove(&unit);
        }
    }
}

const SPARK_WRAITH: &str = "arc_warden_spark_wraith";
const SPARK_WRAITH_WAIT: i64 = 48;
const SPARK_WRAITH_LIFE: i64 = 800;
const SPARK_WRAITH_RADIUS_MILLI: i64 = 6_250;
const SPARK_WRAITH_PERIOD: i64 = 4;

struct Wraith {
    caster: usize,
    rank: i64,
    x: i64,
    y: i64,
    ready: i64,
    due: i64,
}

fn spark_wraith(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, SPARK_WRAITH).min(4);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let now = g.ticks();
    state(g).wraiths.push(Wraith { caster, rank, x, y, ready: now + SPARK_WRAITH_WAIT, due: now + SPARK_WRAITH_LIFE });
}

fn step_wraith(g: &mut Game, wraith: &Wraith) -> bool {
    let now = g.ticks();
    if !g.alive(wraith.caster) || now >= wraith.due {
        return false;
    }
    if now < wraith.ready || now % SPARK_WRAITH_PERIOD != 0 {
        return true;
    }
    for unit in enemies_around(g, wraith.caster, wraith.x, wraith.y, SPARK_WRAITH_RADIUS_MILLI) {
        if !immune(g, unit) {
            g.spell_damage(wraith.caster, unit, 100 + 50 * wraith.rank, MAGICAL);
            return false;
        }
    }
    true
}

fn run_wraiths(g: &mut Game) {
    let mut wraiths = std::mem::take(&mut state(g).wraiths);
    wraiths.retain(|wraith| step_wraith(g, wraith));
    state(g).wraiths = wraiths;
}

const CHILLING_TOUCH: &str = "ancient_apparition_chilling_touch";
const CHILLING_TOUCH_RADIUS_MILLI: i64 = 8_203;
const CHILLING_TOUCH_DAMAGE: [i64; 4] = [50, 60, 70, 80];
const CHILLING_TOUCH_CHARGES: [i64; 4] = [3, 4, 5, 6];
const CHILLING_TOUCH_TICKS: i64 = 480;

fn chilling_touch(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, CHILLING_TOUCH);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    for unit in g.units_near(x, y, milli(CHILLING_TOUCH_RADIUS_MILLI)) {
        if g.alive(unit) && g.is_hero(unit) && !enemy_of(g, caster, unit) {
            g.set_counter(unit, "chill_charges", by_rank(&CHILLING_TOUCH_CHARGES, rank));
            g.set_counter(unit, "chill_damage", by_rank(&CHILLING_TOUCH_DAMAGE, rank));
            let due = g.ticks() + CHILLING_TOUCH_TICKS;
            g.set_counter(unit, "chill_due", due);
        }
    }
}

fn chill_hit(g: &mut Game, attacker: usize, victim: usize) {
    let now = g.ticks();
    if g.counter(attacker, "chill_due") <= now || g.counter(attacker, "chill_charges") <= 0 {
        return;
    }
    if !enemy_of(g, attacker, victim) || g.is_structure(victim) || g.counter(victim, "chill_guard") == now {
        return;
    }
    let charges = g.counter(attacker, "chill_charges") - 1;
    g.set_counter(attacker, "chill_charges", charges);
    g.set_counter(victim, "chill_guard", now + 1);
    let damage = g.counter(attacker, "chill_damage");
    g.spell_damage(attacker, victim, damage, MAGICAL);
}

const LASSO: &str = "batrider_flaming_lasso";
const LASSO_TICKS: [i64; 3] = [48, 56, 64];
const LASSO_LEASH_MILLI: i64 = 7_813;
const LASSO_STEP: i64 = 4;

fn flaming_lasso(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, LASSO);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let ticks = by_rank(&LASSO_TICKS, rank);
    g.set_counter(caster, "lasso_target", target as i64 + 1);
    let due = g.ticks() + ticks;
    g.set_counter(caster, "lasso_due", due);
    g.apply_status(target, "disarm", ticks);
    state(g).lassoed.insert(caster);
}

fn run_lasso(g: &mut Game) {
    for caster in ids(&state(g).lassoed) {
        let now = g.ticks();
        let target = alive_source(g, caster, "lasso_target").filter(|_| g.alive(caster) && now < g.counter(caster, "lasso_due"));
        let Some(target) = target else {
            g.set_counter(caster, "lasso_due", 0);
            state(g).lassoed.remove(&caster);
            continue;
        };
        if now % LASSO_STEP == 0 {
            let (x, y) = g.position(caster);
            if !g.within(target, x, y, LASSO_LEASH_MILLI) {
                g.teleport(target, x, y);
            }
        }
    }
}

const SHURIKEN: &str = "bounty_hunter_shuriken_toss";
const SHURIKEN_REACH_MILLI: i64 = 14_063;

fn shuriken_toss(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, SHURIKEN).min(4);
    let Some(target) = aimed_enemy(g, caster) else { return };
    let now = g.ticks();
    if rank == 0 || g.counter(target, "track_due") <= now {
        return;
    }
    let (x, y) = g.position(target);
    for unit in enemies_around(g, caster, x, y, SHURIKEN_REACH_MILLI) {
        if unit != target && g.counter(unit, "track_due") > now && g.is_hero(unit) && !immune(g, unit) {
            g.spell_damage(caster, unit, 75 * (rank + 1), MAGICAL);
        }
    }
}

const WILD_AXES: &str = "beastmaster_wild_axes";
const WILD_AXES_RADIUS_MILLI: i64 = 2_344;
const WILD_AXES_HALF: i64 = 24;
const WILD_AXES_TOTAL: i64 = 2 * WILD_AXES_HALF;
const WILD_AXES_SIDE_MILLI: i64 = 4_688;
const WILD_AXES_BEND: [f64; WILD_AXES_TOTAL as usize + 1] = [
    0.0, 0.06540312923014306, 0.13052619222005157, 0.19509032201612825,
    0.25881904510252074, 0.3214394653031616, 0.3826834323650898, 0.4422886902190013,
    0.49999999999999994, 0.5555702330196022, 0.6087614290087207, 0.6593458151000688,
    0.7071067811865475, 0.7518398074789773, 0.7933533402912352, 0.8314696123025452,
    0.8660254037844386, 0.8968727415326884, 0.9238795325112867, 0.9469301294951056,
    0.9659258262890683, 0.9807852804032304, 0.9914448613738104, 0.9978589232386035,
    1.0, 0.9978589232386035, 0.9914448613738105, 0.9807852804032304,
    0.9659258262890683, 0.9469301294951057, 0.9238795325112867, 0.8968727415326884,
    0.8660254037844387, 0.8314696123025455, 0.7933533402912352, 0.7518398074789774,
    0.7071067811865476, 0.659345815100069, 0.6087614290087209, 0.5555702330196022,
    0.49999999999999994, 0.4422886902190013, 0.3826834323650899, 0.32143946530316175,
    0.258819045102521, 0.1950903220161286, 0.13052619222005157, 0.06540312923014312,
    1.2246467991473532e-16,
];

struct AxePair {
    caster: usize,
    rank: i64,
    from: (i64, i64),
    to: (i64, i64),
    side: (f64, f64),
    born: i64,
    hit: BTreeSet<usize>,
}

fn wild_axes(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, WILD_AXES).min(4);
    if rank == 0 {
        return;
    }
    let to = g.cast_point(caster);
    let from = g.position(caster);
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = ((dx * dx + dy * dy) as f64).sqrt();
    if length == 0.0 {
        return;
    }
    let side = milli(WILD_AXES_SIDE_MILLI) as f64;
    let side = (-dy as f64 / length * side, dx as f64 / length * side);
    let born = g.ticks();
    state(g).axes.push(AxePair { caster, rank, from, to, side, born, hit: BTreeSet::new() });
}

fn axe_point(pair: &AxePair, age: i64, home: (i64, i64), sign: f64) -> (i64, i64) {
    let bend = WILD_AXES_BEND[age.clamp(0, WILD_AXES_TOTAL) as usize];
    let (start, end, share) = if age > WILD_AXES_HALF {
        (pair.to, home, (age - WILD_AXES_HALF) as f64 / WILD_AXES_HALF as f64)
    } else {
        (pair.from, pair.to, age as f64 / WILD_AXES_HALF as f64)
    };
    let x = start.0 as f64 + (end.0 - start.0) as f64 * share + pair.side.0 * sign * bend;
    let y = start.1 as f64 + (end.1 - start.1) as f64 * share + pair.side.1 * sign * bend;
    (x.floor() as i64, y.floor() as i64)
}

fn step_axes(g: &mut Game, pair: &mut AxePair) -> bool {
    let age = g.ticks() - pair.born;
    if age > WILD_AXES_TOTAL {
        return false;
    }
    for sign in [1.0, -1.0] {
        if !g.alive(pair.caster) {
            return false;
        }
        if age % 2 != 0 {
            continue;
        }
        let home = g.position(pair.caster);
        let (x, y) = axe_point(pair, age, home, sign);
        for unit in enemies_around(g, pair.caster, x, y, WILD_AXES_RADIUS_MILLI) {
            if !pair.hit.contains(&unit) && !immune(g, unit) {
                pair.hit.insert(unit);
                g.spell_damage(pair.caster, unit, 40 + 30 * pair.rank, PHYSICAL_SPELL_ATTACK);
            }
        }
    }
    true
}

fn run_axes(g: &mut Game) {
    let mut axes = std::mem::take(&mut state(g).axes);
    axes.retain_mut(|pair| step_axes(g, pair));
    state(g).axes = axes;
}

const DARK_RIFT: &str = "abyssal_underlord_dark_rift";
const DARK_RIFT_REACH_MILLI: i64 = 7_422;

struct Rift {
    caster: usize,
    from: (i64, i64),
    to: (i64, i64),
    due: i64,
}

fn dark_rift(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, DARK_RIFT).min(3);
    if rank == 0 {
        return;
    }
    let to = match g.cast_target(caster) {
        Some(target) if g.alive(target) => g.position(target),
        _ => g.cast_point(caster),
    };
    let from = g.position(caster);
    let due = g.ticks() + (7 - rank) * TICKS - 1;
    state(g).rifts.push(Rift { caster, from, to, due });
}

fn step_rift(g: &mut Game, rift: &Rift) -> bool {
    if !g.alive(rift.caster) {
        return false;
    }
    if g.ticks() < rift.due {
        return g.channel_left(rift.caster) > 0;
    }
    for unit in g.units_near(rift.from.0, rift.from.1, milli(DARK_RIFT_REACH_MILLI)) {
        if unit != rift.caster && g.alive(unit) && g.is_hero(unit) && !enemy_of(g, rift.caster, unit) {
            g.teleport(unit, rift.to.0, rift.to.1);
        }
    }
    false
}

fn run_rifts(g: &mut Game) {
    let mut rifts = std::mem::take(&mut state(g).rifts);
    rifts.retain(|rift| step_rift(g, rift));
    state(g).rifts = rifts;
}

const CHEMICAL_RAGE: &str = "alchemist_chemical_rage";
const CHEMICAL_RAGE_PERIODS: [i64; 3] = [22, 19, 16];
const CHEMICAL_RAGE_TICKS: i64 = 400;

fn chemical_rage(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, CHEMICAL_RAGE);
    if rank == 0 {
        return;
    }
    if g.counter(caster, "rage_period") == 0 {
        let before = g.w.period.get(caster).copied().map_or(0, i64::from);
        g.set_base_period(caster, by_rank(&CHEMICAL_RAGE_PERIODS, rank));
        g.set_counter(caster, "rage_period", before);
    }
    let due = g.ticks() + CHEMICAL_RAGE_TICKS;
    g.set_counter(caster, "alch_rage_due", due);
    state(g).raging.insert(caster);
}

fn expire_rage(g: &mut Game) {
    for unit in ids(&state(g).raging) {
        if g.ticks() >= g.counter(unit, "alch_rage_due") || !g.alive(unit) {
            if g.alive(unit) {
                let period = g.counter(unit, "rage_period");
                g.set_base_period(unit, period);
            }
            g.set_counter(unit, "rage_period", 0);
            g.set_counter(unit, "alch_rage_due", 0);
            state(g).raging.remove(&unit);
        }
    }
}

const PRIMAL_SPLIT: &str = "brewmaster_primal_split";
const PRIMAL_SPLIT_TICKS: [i64; 3] = [240, 272, 304];
const PRIMAL_SPLIT_ELEMENTS: [(&str, i64, i64); 3] = [("earth", -3_000, 0), ("storm", 0, 3_000), ("fire", 3_000, 0)];

struct Split {
    caster: usize,
    units: Vec<usize>,
    x: i64,
    y: i64,
    due: i64,
}

fn primal_split(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, PRIMAL_SPLIT).min(3);
    if rank == 0 {
        return;
    }
    let ticks = by_rank(&PRIMAL_SPLIT_TICKS, rank);
    let (x, y) = g.position(caster);
    let mut units = Vec::with_capacity(PRIMAL_SPLIT_ELEMENTS.len());
    for (element, off_x, off_y) in PRIMAL_SPLIT_ELEMENTS {
        let Some(kind) = g.unit_index(&format!("brewmaster_{element}_{rank}")) else { continue };
        units.extend(g.timed_spawn(caster, kind, ticks, x + milli(off_x), y + milli(off_y)));
    }
    if units.is_empty() {
        return;
    }
    g.hide_unit(caster);
    let due = g.ticks() + ticks;
    state(g).splits.push(Split { caster, units, x, y, due });
}

fn step_split(g: &mut Game, split: &mut Split) -> bool {
    let mut standing = false;
    for &unit in &split.units {
        if g.alive(unit) {
            standing = true;
            (split.x, split.y) = g.position(unit);
        }
    }
    if standing && g.ticks() < split.due {
        return true;
    }
    g.unhide_unit(split.caster, split.x, split.y);
    false
}

fn run_splits(g: &mut Game) {
    let mut splits = std::mem::take(&mut state(g).splits);
    splits.retain_mut(|split| step_split(g, split));
    state(g).splits = splits;
}

const CALL_OF_THE_WILD: &str = "beastmaster_call_of_the_wild";
const HAWK_LIFE: i64 = 960;

fn call_of_the_wild(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, CALL_OF_THE_WILD).min(4);
    if rank == 0 {
        return;
    }
    let (x, y) = g.position(caster);
    if let Some(kind) = g.unit_index(&format!("beastmaster_hawk_{rank}")) {
        g.timed_spawn(caster, kind, HAWK_LIFE, x, y);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        MANA_VOID => mana_void(g, caster),
        DEATH_COIL => death_coil(g, caster),
        "axe_battle_hunger" => battle_hunger(g, caster),
        HAZE => drunken_haze(g, caster),
        BLOODRAGE => bloodrage(g, caster),
        NIGHTMARE => nightmare(g, caster),
        COLD_FEET => cold_feet(g, caster),
        APHOTIC => aphotic_shield(g, caster),
        BORROWED_TIME => borrowed_time(g, caster),
        RUPTURE => rupture(g, caster),
        TRACK => track(g, caster),
        QUILL_SPRAY => quill_pass(g, caster, true),
        TEMPEST => tempest_double(g, caster),
        FIENDS_GRIP => fiends_grip(g, caster),
        GOO => viscous_nasal_goo(g, caster),
        FLUX => flux(g, caster),
        FIREFLY => firefly(g, caster),
        THUNDER_CLAP => thunder_clap(g, caster),
        PIT => pit_of_malice(g, caster),
        BACKSTAB => backstab(g, caster),
        SPIDERLINGS => spawn_spiderlings(g, caster),
        SPARK_WRAITH => spark_wraith(g, caster),
        CHILLING_TOUCH => chilling_touch(g, caster),
        LASSO => flaming_lasso(g, caster),
        SHURIKEN => shuriken_toss(g, caster),
        WILD_AXES => wild_axes(g, caster),
        DARK_RIFT => dark_rift(g, caster),
        CHEMICAL_RAGE => chemical_rage(g, caster),
        PRIMAL_SPLIT => primal_split(g, caster),
        CALL_OF_THE_WILD => call_of_the_wild(g, caster),
        _ => {}
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let victim = hit.victim as usize;
    let dealt = i64::from(hit.dealt);
    let attacker = usize::try_from(hit.attacker).ok();
    if let Some(attacker) = attacker {
        wake_sleeper(g, attacker, victim);
        frostmourne_hit(g, attacker, victim);
        chill_hit(g, attacker, victim);
        backstab_hit(g, attacker, victim);
    }
    borrowed_hit(g, victim, dealt);
    if let Some(attacker) = attacker {
        bristleback_hit(g, attacker, victim, dealt);
    }
}

pub fn on_proc(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        BITE => bite_proc(g, caster),
        FROSTMOURNE => frostmourne_proc(g, caster),
        _ => {}
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    hunger_died(g, d.victim, d.killer);
    atrophy_kill(g, d.victim);
    spiderlings_died(g, d.victim);
    rage_died(g, d.victim, d.killer);
    track_died(g, d.victim);
}

pub fn on_tick(g: &mut Game) {
    expire_hunger(g);
    expire_atrophy(g);
    expire_miss(g);
    pulse_sleepers(g);
    check_feet(g);
    watch_aphotic(g);
    expire_borrowing(g);
    pulse_rupture(g);
    pulse_grips(g);
    expire_goo(g);
    pulse_flux(g);
    run_firefly(g);
    run_pits(g);
    if g.ticks() % TRACK_PERIOD == 0 {
        pulse_track(g);
    }
    expire_frost_boost(g);
    run_wraiths(g);
    run_lasso(g);
    run_axes(g);
    run_rifts(g);
    expire_rage(g);
    run_splits(g);
}

#[cfg(test)]
mod tests {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;
    use jayzee_engine::hits::HitRecord;
    use jayzee_engine::world::EngineWorld;

    use super::*;
    use crate::games::moba::aegis;
    use crate::games::moba::rules::{MobaRules, Pack};
    use crate::games::moba::spells::field::Field;
    use crate::games::moba::store::catalog_index_of;
    use crate::games::moba::witness::MOBA;
    use crate::shell::seam::Engine;

    const PLAYER: u8 = 0;

    fn with_game(run: impl FnOnce(&mut Game)) {
        let mut world: EngineWorld = load_native(MOBA.image, MOBA.rules, 1024).expect("moba loads");
        let mut rules = MobaRules::default();
        run(&mut Game { w: &mut world, r: &mut rules });
    }

    fn enemy_player(g: &Game) -> u8 {
        (0..16).find(|&player| g.hostile(PLAYER, player)).expect("a hostile player")
    }

    fn base(g: &Game) -> (i64, i64) {
        let (x, y) = g.w.base_of(PLAYER).expect("the player has a base");
        (i64::from(x), i64::from(y))
    }

    fn hero(g: &mut Game, player: u8, kind: &str, cells: i64) -> usize {
        let (x, y) = base(g);
        let unit = g.spawn(player, kind, x + cells * WHOLE, y).expect("the hero spawns");
        g.enroll(unit, x + cells * WHOLE, y);
        unit
    }

    fn learn(g: &mut Game, unit: usize, ability: &str) {
        let slot = slot_of(g, unit, ability).expect("the hero has the ability");
        g.set_skill_rank(unit, slot, 1);
        assert_eq!(rank_of(g, unit, ability), 1);
    }

    fn hit(attacker: usize, victim: usize, whole: i64) -> HitRecord {
        HitRecord { attacker: attacker as i32, victim: victim as u32, dealt: (whole * WHOLE) as i32, attack: true }
    }

    #[test]
    fn a_hero_returns_from_primal_split_with_the_health_it_had() {
        const SETTLE_TICKS: i64 = 4;
        for (pack, brewer, other) in [(Pack::Moba, "brewmaster", "axe"), (Pack::Bota, "willie", "lankdad")] {
            let mut f = Field::in_pack(pack, brewer, other);
            f.learn(PRIMAL_SPLIT, 1);
            let (hero, foe) = (f.caster, f.foe);
            assert!(f.w.remove_unit(foe));
            let run = |f: &mut Field, ticks: i64| {
                for _ in 0..ticks {
                    Engine::tick(&mut f.w, &[]).expect("tick");
                    f.r.on_tick(&mut f.w);
                }
            };
            run(&mut f, SETTLE_TICKS);
            let full = f.w.hp_max[hero];
            on_cast(&mut f.game(), hero, PRIMAL_SPLIT);
            run(&mut f, SETTLE_TICKS);
            assert_eq!(f.w.alive[hero], 0, "{brewer} is split");
            run(&mut f, PRIMAL_SPLIT_TICKS[0] + SETTLE_TICKS);
            assert_ne!(f.w.alive[hero], 0, "{brewer} is back");
            assert_eq!(f.w.hp_max[hero], full, "{brewer}");
        }
    }

    fn split_brewmaster(live: bool) -> Field {
        let mut f = Field::in_pack(Pack::Moba, "brewmaster", "axe");
        f.r.live = live;
        f.learn(PRIMAL_SPLIT, 1);
        let (hero, foe) = (f.caster, f.foe);
        assert!(f.w.remove_unit(foe));
        let aegis = catalog_index_of(&f.w, "aegis").expect("the catalogue has the aegis");
        assert!(f.w.grant_item(hero, aegis, 1));
        run_ticks(&mut f, 4);
        on_cast(&mut f.game(), hero, PRIMAL_SPLIT);
        run_ticks(&mut f, 1);
        assert_eq!(f.w.alive[hero], 0, "the hero is split");
        f
    }

    fn run_ticks(f: &mut Field, ticks: i64) {
        for _ in 0..ticks {
            Engine::tick(&mut f.w, &[]).expect("tick");
            f.r.on_tick(&mut f.w);
        }
    }

    fn holds_aegis(f: &mut Field) -> bool {
        let hero = f.caster;
        f.game().unit_items(hero).iter().any(|row| row.name == "aegis" && row.count > 0)
    }

    #[test]
    fn a_split_hero_of_a_live_match_has_not_died_and_comes_back_once() {
        let mut f = split_brewmaster(true);
        let (hero, foe) = (f.caster, f.foe);
        let (mut returns, mut stood) = (0, false);
        for _ in 0..PRIMAL_SPLIT_TICKS[0] + 4 {
            assert!(holds_aegis(&mut f), "the aegis is kept");
            assert!(!aegis::reincarnating(&f.game(), hero));
            assert_eq!(f.w.attributed.waiting[hero], 0, "no respawn starts");
            run_ticks(&mut f, 1);
            let stands = f.w.alive[hero] != 0;
            returns += u32::from(stands && !stood);
            stood = stands;
        }
        assert!(stood && returns == 1, "the hero came back {returns} times");
        assert_eq!((f.w.unit_deaths[hero], f.w.unit_kills[foe]), (0, 0));
        assert_eq!(f.game().counter(hero, "st_time_dead"), 0);
        assert!(!f.r.died_at.contains_key(&hero) && f.r.hidden.is_empty());
        f.w.hp[hero] = 0;
        f.w.alive[hero] = 0;
        run_ticks(&mut f, 1);
        assert!(aegis::reincarnating(&f.game(), hero), "a real death afterwards spends the aegis");
    }

    #[test]
    fn a_split_hero_returns_unharmed_when_all_its_elements_fall() {
        let mut f = split_brewmaster(true);
        let hero = f.caster;
        let elements = state(&mut f.game()).splits[0].units.clone();
        for unit in elements {
            assert!(f.w.remove_unit(unit));
        }
        run_ticks(&mut f, 1);
        assert_ne!(f.w.alive[hero], 0);
        assert!(holds_aegis(&mut f) && f.r.hidden.is_empty() && !f.r.died_at.contains_key(&hero));
    }

    #[test]
    fn a_split_hero_of_a_recording_still_counts_as_fallen() {
        let mut f = split_brewmaster(false);
        let hero = f.caster;
        assert!(!holds_aegis(&mut f) && aegis::reincarnating(&f.game(), hero));
    }

    #[test]
    fn damage_heals_abaddon_while_borrowed_time_runs() {
        with_game(|g| {
            let abaddon = hero(g, PLAYER, "abaddon", 3);
            learn(g, abaddon, BORROWED_TIME);
            on_cast(g, abaddon, BORROWED_TIME);
            assert!(g.w.set_health(abaddon, (100 * WHOLE) as i32, (2000 * WHOLE) as i32));
            on_hit(g, &hit(abaddon, abaddon, 30));
            assert_eq!(g.hp(abaddon), 160 * WHOLE, "a hit of 30 gives back twice its damage");
        });
    }

    #[test]
    fn a_hit_below_four_hundred_life_starts_borrowed_time_by_itself_and_spends_its_cooldown() {
        with_game(|g| {
            let abaddon = hero(g, PLAYER, "abaddon", 3);
            learn(g, abaddon, BORROWED_TIME);
            let slot = slot_of(g, abaddon, BORROWED_TIME).expect("slot");
            g.set_hp(abaddon, 399 * WHOLE);
            on_hit(g, &hit(abaddon, abaddon, 1));
            assert!(held(g, abaddon, "death_prevention"));
            assert_eq!(g.unit_cooldown(abaddon, slot), 60 * TICKS);
        });
    }

    #[test]
    fn a_hit_by_another_unit_wakes_the_sleeper_and_passes_the_nightmare_on() {
        with_game(|g| {
            let foe = enemy_player(g);
            let bane = hero(g, PLAYER, "bane", 3);
            let friend = hero(g, PLAYER, "axe", 4);
            let sleeper = hero(g, foe, "sven", 5);
            start_sleep(g, sleeper, bane, 1);
            on_hit(g, &hit(bane, sleeper, 20));
            assert!(held(g, sleeper, "stun"), "the caster's own damage does not wake it");
            on_hit(g, &hit(friend, sleeper, 20));
            assert!(!held(g, sleeper, "stun"));
            assert!(held(g, friend, "stun"));
        });
    }

    #[test]
    fn each_enemy_death_in_range_adds_five_damage_to_the_atrophy_aura_owner() {
        with_game(|g| {
            let foe = enemy_player(g);
            let lord = hero(g, PLAYER, "abyssal_underlord", 3);
            learn(g, lord, ATROPHY);
            let victim = hero(g, foe, "sven", 5);
            let death = Death { victim, victim_player: foe, killer: Some(lord), killer_player: Some(PLAYER), bounty: 0, killer_attributed: true };
            on_died(g, &death);
            on_died(g, &death);
            assert_eq!(g.counter(lord, "atrophy_damage"), 10);
        });
    }

    #[test]
    fn the_death_of_a_marked_unit_leaves_a_spiderling_of_the_marking_player() {
        with_game(|g| {
            let foe = enemy_player(g);
            let mother = hero(g, PLAYER, "broodmother", 3);
            let victim = hero(g, foe, "sven", 5);
            let due = g.ticks() + SPIDER_MARK_TICKS;
            g.set_counter(victim, "spider_by", mother as i64 + 1);
            g.set_counter(victim, "spider_due", due);
            let before = g.units(Some(PLAYER)).len();
            on_died(g, &Death { victim, victim_player: foe, killer: None, killer_player: None, bounty: 0, killer_attributed: false });
            assert_eq!(g.units(Some(PLAYER)).len(), before + 1);
        });
    }

    #[test]
    fn quills_add_twenty_five_damage_per_earlier_spray_and_stop_at_the_cap() {
        with_game(|g| {
            let foe = enemy_player(g);
            let bristle = hero(g, PLAYER, "bristleback", 3);
            learn(g, bristle, QUILL_SPRAY);
            let victim = hero(g, foe, "sven", 5);
            let life = (2000 * WHOLE) as i32;
            assert!(g.w.set_health(victim, life, life));
            on_cast(g, bristle, QUILL_SPRAY);
            assert_eq!(g.counter(victim, "quill_stack"), QUILL_STACK);
            for _ in 0..30 {
                assert!(g.w.set_health(victim, life, life));
                on_cast(g, bristle, QUILL_SPRAY);
            }
            assert_eq!(g.counter(victim, "quill_stack"), QUILL_CAP);
        });
    }

    #[test]
    fn rupture_turns_a_hundred_war3_units_of_walking_into_twenty_damage_at_rank_one() {
        let hundred_units = (100.0 * MILLI_PER_WAR3_UNIT * WHOLE as f64 / 1000.0) as i64;
        let thousandths = rupture_thousandths(hundred_units, 0, 1);
        assert!((19_900..=20_000).contains(&thousandths), "{thousandths}");
    }

    #[test]
    fn wild_axes_part_on_the_way_out_meet_at_the_point_and_come_home() {
        let pair = AxePair { caster: 0, rank: 1, from: (0, 0), to: (10 * WHOLE, 0), side: (0.0, WHOLE as f64), born: 0, hit: BTreeSet::new() };
        let home = (WHOLE, WHOLE);
        assert_eq!(axe_point(&pair, 0, home, 1.0), (0, 0));
        assert_eq!(axe_point(&pair, WILD_AXES_HALF, home, 1.0), (10 * WHOLE, WHOLE));
        assert_eq!(axe_point(&pair, WILD_AXES_HALF, home, -1.0), (10 * WHOLE, -WHOLE));
        assert_eq!(axe_point(&pair, WILD_AXES_TOTAL, home, 1.0), home);
    }
}
