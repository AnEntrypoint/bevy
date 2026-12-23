pub const MAIN_SLOTS: usize = 6;
pub const BACKPACK_SLOTS: usize = 3;
pub const NEUTRAL_SLOT: usize = MAIN_SLOTS + BACKPACK_SLOTS;
pub const INV_SLOTS: usize = NEUTRAL_SLOT + 1;
pub const STASH_SLOTS: usize = NEUTRAL_SLOT;

pub const ITEM_COMPONENTS: usize = 6;
pub const ITEM_STAT_COUNT: usize = 48;
pub const ITEM_FLAG_CONSUMABLE: u16 = 1;
pub const ITEM_FLAG_NEUTRAL: u16 = 2;
pub const ITEM_FLAG_NO_DROP: u16 = 32;
pub const ITEM_FLAG_MASK: u16 = 63;
pub const NEUTRAL_TIERS: u8 = 5;

pub const FILTER_MASSIVE: u32 = 1 << 8;

use super::data::types::Item;
use super::fixed;
use super::refusal::Refusal;
use super::shared_speed::{self, BestPerFamily};
use super::spell::{self, S_ARMOR_X100, S_ATTACK_SPEED, S_CDR, S_CLEAVE, S_CLEAVE_RADIUS, S_CLEAVE_W0, S_CLEAVE_W1, S_BASH_CHANCE, S_BASH_TICKS, S_SPEED_PCT, S_CRIT_CHANCE, S_CRIT_MULT, S_DAMAGE, S_EVASION, S_HEALTH, S_HEALTH_REGEN, S_LIFESTEAL, S_MAGIC_RESIST, S_SPEED, S_SPELL_AMP, S_SPELL_LIFESTEAL, S_STATUS_RESIST, S_SLOT_13, S_SLOT_15};
use super::world::EngineWorld;

pub type ItemTotals = [i32; ITEM_STAT_COUNT];
pub type Bank = [(u32, u32); INV_SLOTS];

const ITEM_SMODS: [(usize, usize); 24] = [
    (STAT_SLOT_0, S_ARMOR_X100),
    (STAT_DAMAGE, S_DAMAGE),
    (STAT_MOVE_SPEED, S_SPEED),
    (STAT_ATTACK_SPEED, S_ATTACK_SPEED),
    (STAT_MAGIC_RESIST, S_MAGIC_RESIST),
    (STAT_EVASION, S_EVASION),
    (STAT_SPELL_AMP, S_SPELL_AMP),
    (STAT_LIFESTEAL, S_LIFESTEAL),
    (STAT_SPELL_LIFESTEAL, S_SPELL_LIFESTEAL),
    (STAT_STATUS_RESIST, S_STATUS_RESIST),
    (STAT_COOLDOWN_REDUCTION, S_CDR),
    (STAT_HEALTH, S_HEALTH),
    (STAT_SLOT_3, S_SLOT_15),
    (STAT_HEALTH_REGEN, S_HEALTH_REGEN),
    (STAT_SLOT_10, S_SLOT_13),
    (STAT_CRIT_CHANCE, S_CRIT_CHANCE),
    (STAT_CRIT_MULTIPLIER, S_CRIT_MULT),
    (STAT_CLEAVE, S_CLEAVE),
    (STAT_CLEAVE_DISTANCE, S_CLEAVE_RADIUS),
    (STAT_CLEAVE_START_WIDTH, S_CLEAVE_W0),
    (STAT_CLEAVE_END_WIDTH, S_CLEAVE_W1),
    (STAT_BASH_CHANCE, S_BASH_CHANCE),
    (STAT_BASH_DURATION, S_BASH_TICKS),
    (STAT_SPEED_PCT, S_SPEED_PCT),
];

pub fn slot_active(slot: usize) -> bool {
    slot < MAIN_SLOTS || slot == NEUTRAL_SLOT
}

pub fn catalog_index(kind: u32, items: usize) -> Option<usize> {
    (kind != 0 && (kind as usize) <= items).then(|| kind as usize - 1)
}

pub fn item_def(w: &EngineWorld, kind: u32) -> Option<Item> {
    catalog_index(kind, w.cat.items.len()).map(|k| w.cat.items[k])
}

pub fn touch(w: &mut EngineWorld, i: usize) {
    if let Some(c) = w.changed_at.get_mut(i) {
        *c = w.ticks.wrapping_add(1);
    }
}

pub fn inventory_slot(w: &EngineWorld, unit: usize, slot: usize) -> (u32, u32) {
    if unit >= w.cap || slot >= INV_SLOTS {
        return (0, 0);
    }
    let at = unit * INV_SLOTS + slot;
    (w.inv_kind[at], w.inv_count[at])
}

pub fn inventory_count(w: &EngineWorld, unit: usize, kind: u32) -> u32 {
    if kind == 0 {
        return 0;
    }
    (0..INV_SLOTS)
        .map(|s| inventory_slot(w, unit, s))
        .filter(|&(k, _)| k == kind)
        .fold(0u32, |sum, (_, c)| sum.saturating_add(c))
}

pub fn bump_item_gen(w: &mut EngineWorld, unit: usize) {
    if let Some(g) = w.item_gen.get_mut(unit) {
        *g = g.wrapping_add(1);
    }
    w.item_generation_total = w.item_generation_total.wrapping_add(1);
}

pub fn item_generation(w: &EngineWorld, unit: usize) -> u32 {
    w.item_gen.get(unit).copied().unwrap_or(0)
}

pub fn stash_slot(w: &EngineWorld, unit: usize, slot: usize) -> (u32, u32) {
    if unit >= w.cap || slot >= STASH_SLOTS {
        return (0, 0);
    }
    let at = unit * INV_SLOTS + slot;
    (w.stash_kind[at], w.stash_count[at])
}

pub fn item_owner(w: &EngineWorld, unit: usize, slot: usize) -> Option<usize> {
    if unit >= w.cap || slot >= INV_SLOTS {
        return None;
    }
    let at = unit * INV_SLOTS + slot;
    if w.inv_count[at] == 0 {
        return None;
    }
    match w.inv_owner[at] {
        0 => (unit < w.n).then(|| w.player[unit] as usize),
        p => Some(p as usize - 1),
    }
}

pub fn item_lock_left(w: &EngineWorld, unit: usize, slot: usize) -> u32 {
    if unit >= w.cap || slot >= INV_SLOTS {
        return 0;
    }
    let at = unit * INV_SLOTS + slot;
    if w.inv_count[at] == 0 || w.item_lock_kind[at] != w.inv_kind[at] {
        return 0;
    }
    w.item_lock_until[at].saturating_sub(w.ticks)
}

pub fn item_totals(w: &EngineWorld, unit: usize) -> ItemTotals {
    let mut sum = [0i32; ITEM_STAT_COUNT];
    if unit >= w.cap {
        return sum;
    }
    let base = unit * INV_SLOTS;
    let mut shared = BestPerFamily::default();
    for slot in (0..INV_SLOTS).filter(|&s| slot_active(s)) {
        if w.inv_count[base + slot] == 0 {
            continue;
        }
        if let Some(mut def) = item_def(w, w.inv_kind[base + slot]) {
            if let Some(family) = speed_family(w, &def) {
                shared.offer(family, def.stats[STAT_MOVE_SPEED], def.stats[STAT_SPEED_PCT]);
                def.stats[STAT_MOVE_SPEED] = 0;
                def.stats[STAT_SPEED_PCT] = 0;
            }
            for (k, (total, stat)) in sum.iter_mut().zip(def.stats).enumerate() {
                let best = k < 64 && (w.cat.tune.best_only >> k) & 1 != 0;
                *total = if best { (*total).max(stat) } else { total.saturating_add(stat) };
            }
        }
    }
    sum[STAT_MOVE_SPEED] = sum[STAT_MOVE_SPEED].saturating_add(shared.flat());
    sum[STAT_SPEED_PCT] = sum[STAT_SPEED_PCT].saturating_add(shared.percent());
    sum
}

fn speed_family(w: &EngineWorld, def: &Item) -> Option<usize> {
    let gives_speed = def.stats[STAT_MOVE_SPEED] != 0 || def.stats[STAT_SPEED_PCT] != 0;
    if gives_speed { shared_speed::family_of(w.cat.name(def.name)) } else { None }
}

pub fn item_stat(w: &EngineWorld, unit: usize, stat: usize) -> i32 {
    if unit >= w.cap {
        return 0;
    }
    if shared_speed::is_speed(stat) {
        return item_totals(w, unit)[stat];
    }
    let best = (w.cat.tune.best_only >> stat) & 1 != 0;
    let base = unit * INV_SLOTS;
    let mut total = 0i32;
    for slot in (0..INV_SLOTS).filter(|&s| slot_active(s)) {
        if w.inv_count[base + slot] == 0 {
            continue;
        }
        if let Some(def) = item_def(w, w.inv_kind[base + slot]) {
            let value = def.stats[stat];
            total = if best { total.max(value) } else { total.saturating_add(value) };
        }
    }
    total
}

pub fn item_bonus(w: &EngineWorld, unit: usize, stat: &str) -> i32 {
    ITEM_STATS.iter().position(|&n| n == stat).map_or(0, |k| item_totals(w, unit)[k])
}

fn held_kinds(w: &EngineWorld, unit: usize) -> [u32; INV_SLOTS] {
    let mut held = [0u32; INV_SLOTS];
    if unit < w.cap {
        held.copy_from_slice(&w.inv_kind[unit * INV_SLOTS..(unit + 1) * INV_SLOTS]);
    }
    held
}

fn drop_stale_owners(w: &mut EngineWorld, unit: usize, before: &[u32; INV_SLOTS]) {
    if unit >= w.cap {
        return;
    }
    for (slot, was) in before.iter().enumerate() {
        let at = unit * INV_SLOTS + slot;
        if w.inv_kind[at] != *was || w.inv_count[at] == 0 {
            w.inv_owner[at] = 0;
        }
    }
}

pub fn inventory_add(w: &mut EngineWorld, unit: usize, kind: u32, count: u32, attributed: bool) -> bool {
    if kind == 0 || count == 0 || unit >= w.cap {
        return false;
    }
    let base = unit * INV_SLOTS;
    let neutral = item_def(w, kind).is_some_and(|d| d.flags & ITEM_FLAG_NEUTRAL != 0);
    let slot = if neutral {
        (w.inv_count[base + NEUTRAL_SLOT] == 0).then_some(NEUTRAL_SLOT)
    } else {
        (0..MAIN_SLOTS)
            .find(|&s| w.inv_kind[base + s] == kind)
            .or_else(|| (0..MAIN_SLOTS).find(|&s| w.inv_count[base + s] == 0))
    };
    let Some(s) = slot else {
        return false;
    };
    change_items(w, unit, attributed, |w| {
        w.inv_kind[base + s] = kind;
        w.inv_count[base + s] = w.inv_count[base + s].saturating_add(count);
    });
    true
}

pub fn inventory_remove(w: &mut EngineWorld, unit: usize, kind: u32, count: u32, attributed: bool) -> bool {
    if kind == 0 || count == 0 || unit >= w.cap || inventory_count(w, unit, kind) < count {
        return false;
    }
    let base = unit * INV_SLOTS;
    change_items(w, unit, attributed, |w| {
        let mut left = count;
        for at in base..base + INV_SLOTS {
            if left == 0 {
                break;
            }
            if w.inv_kind[at] != kind {
                continue;
            }
            let take = left.min(w.inv_count[at]);
            w.inv_count[at] -= take;
            left -= take;
            if w.inv_count[at] == 0 {
                w.inv_kind[at] = 0;
            }
        }
    });
    true
}

pub fn set_item_owner(w: &mut EngineWorld, unit: usize, slot: usize, player: usize) -> Result<(), Refusal> {
    if unit >= w.cap || slot >= INV_SLOTS || w.inv_count[unit * INV_SLOTS + slot] == 0 {
        return Err(Refusal::NoItem);
    }
    if player >= super::world::MAX_PLAYERS {
        return Err(Refusal::NoItem);
    }
    w.inv_owner[unit * INV_SLOTS + slot] = player as u8 + 1;
    bump_item_gen(w, unit);
    touch(w, unit);
    Ok(())
}

pub fn replace_item(w: &mut EngineWorld, unit: usize, slot: usize, kind: u32, count: u32, attributed: bool) -> Result<(), Refusal> {
    if unit >= w.cap || slot >= INV_SLOTS || kind == 0 || count == 0 {
        return Err(Refusal::NoItem);
    }
    let at = unit * INV_SLOTS + slot;
    let Some(def) = item_def(w, kind) else {
        return Err(Refusal::NoItem);
    };
    if w.inv_count[at] == 0 {
        return Err(Refusal::NoItem);
    }
    if (def.flags & ITEM_FLAG_NEUTRAL != 0) != (slot == NEUTRAL_SLOT) {
        return Err(Refusal::NoSlot);
    }
    let owner = w.inv_owner[at];
    change_items(w, unit, attributed, |w| {
        w.inv_kind[at] = kind;
        w.inv_count[at] = count;
    });
    w.inv_owner[at] = owner;
    touch(w, unit);
    Ok(())
}

pub fn smod_add(w: &mut EngineWorld, i: usize, code: usize, delta: i32) {
    w.spell.smod[i * spell::STAT_COUNT + code] += delta;
    if code == spell::S_RANGE {
        w.range_q[i] += fixed::from_milli(delta);
        w.range_sq[i] = fixed::mul(w.range_q[i], w.range_q[i]);
    }
    touch(w, i);
}

fn apply_item_delta(w: &mut EngineWorld, i: usize, before: &ItemTotals, after: &ItemTotals, attributed: bool) {
    if i >= w.n || before == after {
        return;
    }
    for (stat, code) in ITEM_SMODS {
        let delta = after[stat] - before[stat];
        if delta != 0 && (attributed || stat != STAT_HEALTH) {
            smod_add(w, i, code, delta);
        }
    }
    let d = |stat: usize| after[stat] - before[stat];
    if !attributed {
        let health = fixed::from_int(d(STAT_HEALTH));
        w.hp_max[i] += health;
        w.hp[i] = if health >= 0 { w.hp[i] + health } else { w.hp[i].min(w.hp_max[i]) };
    }
    if d(STAT_ATTACK_RANGE) != 0 {
        w.range_q[i] += fixed::from_milli(d(STAT_ATTACK_RANGE));
        w.range_sq[i] = fixed::mul(w.range_q[i], w.range_q[i]);
    }
    touch(w, i);
}

pub fn change_items<R>(w: &mut EngineWorld, unit: usize, attributed: bool, edit: impl FnOnce(&mut EngineWorld) -> R) -> R {
    let before = item_totals(w, unit);
    let held_before = held_kinds(w, unit);
    let out = edit(w);
    drop_stale_owners(w, unit, &held_before);
    bump_item_gen(w, unit);
    let after = item_totals(w, unit);
    apply_item_delta(w, unit, &before, &after, attributed);
    out
}

pub const STAT_SLOT_0: usize = 0;
pub const STAT_DAMAGE: usize = 1;
pub const STAT_HEALTH: usize = 2;
pub const STAT_SLOT_3: usize = 3;
pub const STAT_MOVE_SPEED: usize = 7;
pub const STAT_ATTACK_SPEED: usize = 8;
pub const STAT_HEALTH_REGEN: usize = 9;
pub const STAT_SLOT_10: usize = 10;
pub const STAT_MAGIC_RESIST: usize = 11;
pub const STAT_EVASION: usize = 12;
pub const STAT_SPELL_AMP: usize = 13;
pub const STAT_LIFESTEAL: usize = 14;
pub const STAT_SPELL_LIFESTEAL: usize = 15;
pub const STAT_ATTACK_RANGE: usize = 17;
pub const STAT_STATUS_RESIST: usize = 18;
pub const STAT_COOLDOWN_REDUCTION: usize = 19;
pub const STAT_CRIT_CHANCE: usize = 22;
pub const STAT_CRIT_MULTIPLIER: usize = 23;
pub const STAT_CLEAVE: usize = 24;
pub const STAT_CLEAVE_DISTANCE: usize = 25;
pub const STAT_CLEAVE_START_WIDTH: usize = 26;
pub const STAT_CLEAVE_END_WIDTH: usize = 27;
pub const STAT_BASH_CHANCE: usize = 28;
pub const STAT_BASH_DURATION: usize = 29;
pub const STAT_SPEED_PCT: usize = 30;
pub const STAT_BASH_DAMAGE: usize = 38;
pub const STAT_BASH_CHANCE_RANGED: usize = 39;
pub const STAT_BASH_COOLDOWN: usize = 40;
pub const STAT_BLOCK_CHANCE: usize = 41;
pub const STAT_BLOCK_AMOUNT: usize = 42;
pub const STAT_SPELL_BLOCK: usize = 43;
pub const STAT_TRUE_STRIKE: usize = 44;
pub const STAT_BLOCK_CHANCE_NONHERO: usize = 45;
pub const STAT_CREEP_DAMAGE_PCT: usize = 46;
pub const STAT_TRUE_SIGHT: usize = 47;

pub const ITEM_STATS: [&str; ITEM_STAT_COUNT] = [
    "armor", "damage", "health", "mana", "strength", "agility", "intelligence", "move_speed", "attack_speed",
    "health_regen", "mana_regen", "magic_resist", "evasion", "spell_amp", "lifesteal", "spell_lifesteal",
    "cast_range", "attack_range", "status_resist", "cooldown_reduction", "gold_per_min", "xp_per_min",
    "crit_chance", "crit_multiplier", "cleave", "cleave_distance", "cleave_start_width", "cleave_end_width",
    "bash_chance", "bash_duration", "speed_pct", "slow_resist", "hp_regen_amp", "mana_regen_amp",
    "mana_cost_reduction", "night_vision", "scepter", "shard", "bash_damage", "bash_chance_ranged", "bash_cooldown",
    "block_chance", "block_amount", "spell_block", "true_strike", "block_chance_nonhero",
    "creep_damage_pct", "true_sight",
];

pub fn item_kind(item: usize) -> u32 {
    item as u32 + 1
}

pub const NO_TAKE: u32 = u32::MAX;
pub const VERDICT_TAKES: usize = ITEM_COMPONENTS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemVerdict {
    Acquire { unit: usize, item: usize, allow: bool, deny: Refusal, debit: i32, takes: [u32; ITEM_COMPONENTS] },
    Release { unit: usize, slot: usize, allow: bool, deny: Refusal, credit: i32 },
    TakeOut { unit: usize, slot: usize, allow: bool, deny: Refusal },
}
