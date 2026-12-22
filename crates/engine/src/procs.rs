use super::api_rules::Slot;
use super::combat::strike_damage::roll_pct;
use super::data::types::{Ability, NO_INDEX};
use super::inventory::{item_def, slot_active, INV_SLOTS};
use super::spell::{AbilityExt, FLAG_AURA, FLAG_COUNTED, FLAG_PROC_ATTACK, FLAG_PROC_ATTACKED, SCALED_CHANCE, SCALED_PERIOD, STATUS_BLOCKS_PROCS};
use super::status::{status_flag, status_left};
use super::world::{EngineWorld, ABILITY_SLOTS, STATUS_KINDS};

const PROC_LOG_CAP: usize = 1024;

pub fn proc_blocked(w: &EngineWorld, i: usize) -> bool {
    (0..STATUS_KINDS).any(|k| status_flag(w, k) & STATUS_BLOCKS_PROCS != 0 && status_left(w, i, k) > 0)
}

pub fn cooldown(w: &EngineWorld, slot: Slot) -> i32 {
    match slot {
        Slot::Ability(k) => w.abil_cd[k],
        Slot::Item(k) => w.item_cd[k],
    }
}

pub fn set_cooldown(w: &mut EngineWorld, slot: Slot, ticks: i32) {
    match slot {
        Slot::Ability(k) => w.abil_cd[k] = ticks,
        Slot::Item(k) => w.item_cd[k] = ticks,
    }
}

fn ext_of(w: &EngineWorld, ai: usize) -> AbilityExt {
    w.cat.ext.get(ai).copied().unwrap_or_default()
}

pub fn passive_sources(w: &EngineWorld, owner: usize) -> Vec<(usize, Slot)> {
    let mut out = Vec::new();
    for slot in 0..ABILITY_SLOTS {
        let idx = owner * ABILITY_SLOTS + slot;
        let ai = w.abil_idx[idx];
        if ai >= 0 {
            out.push((ai as usize, Slot::Ability(idx)));
        }
    }
    for slot in (0..INV_SLOTS).filter(|&s| slot_active(s)) {
        let key = owner * INV_SLOTS + slot;
        let def = if w.inv_count[key] > 0 { item_def(w, w.inv_kind[key]) } else { None };
        if let Some(ai) = def.map(|d| d.ability).filter(|&a| a != NO_INDEX) {
            out.push((ai as usize, Slot::Item(key)));
        }
        let proc_only = |a: usize| ext_of(w, a).flags & (FLAG_PROC_ATTACK | FLAG_PROC_ATTACKED) != 0 && ext_of(w, a).flags & FLAG_AURA == 0;
        if let Some(ai) = def.map(|d| d.aura).filter(|&a| a != NO_INDEX && proc_only(a as usize)) {
            out.push((ai as usize, Slot::Item(key)));
        }
    }
    out
}

pub fn run_procs(w: &mut EngineWorld, owner: usize, other: usize, flag: u16, target: i32) {
    if proc_blocked(w, owner) || w.alive[owner] == 0 {
        return;
    }
    for (ai, slot) in passive_sources(w, owner) {
        if cooldown(w, slot) > 0 {
            continue;
        }
        let ext = ext_of(w, ai);
        if ext.flags & flag == 0 {
            continue;
        }
        let ability: Ability = w.cat.abilities[ai];
        let rank = match slot {
            Slot::Ability(idx) => w.abil_rank[idx] as usize,
            Slot::Item(_) => 0,
        };
        if ability.skill.is_some() && rank == 0 {
            continue;
        }
        let fire = if ext.flags & FLAG_COUNTED != 0 {
            let every = w.ability_field(owner, ai, SCALED_PERIOD, ext.period).max(1);
            let counter = if flag == FLAG_PROC_ATTACK { &mut w.spell.hits_made[owner] } else { &mut w.spell.hits_taken[owner] };
            if *counter >= every {
                *counter = 0;
                true
            } else {
                false
            }
        } else {
            let chance = w.ability_field(owner, ai, SCALED_CHANCE, ext.chance);
            roll_pct(w, chance)
        };
        if !fire {
            continue;
        }
        let base_cooldown = ability.skill.map_or(ability.cooldown, |s| s.cooldown[rank.max(1) - 1]);
        let (_, cooldown) = w.cast_costs(owner, ai, 0, base_cooldown);
        set_cooldown(w, slot, cooldown);
        let at = if flag == FLAG_PROC_ATTACKED { owner } else { other };
        let (x, y) = (w.pos_x[at], w.pos_y[at]);
        if w.spell.proc_log.len() < PROC_LOG_CAP {
            w.spell.proc_log.push((owner as u32, ai as u16));
        }
        run_effects(w, owner, ai, x, y, target);
    }
}

pub fn run_effects(w: &mut EngineWorld, caster: usize, ai: usize, x: i32, y: i32, target: i32) {
    if caster < w.n && w.alive[caster] == 0 {
        w.alive[caster] = 1;
        w.apply_effects(caster, ai, x, y, target);
        w.alive[caster] = 0;
    } else {
        w.apply_effects(caster, ai, x, y, target);
    }
}

pub fn tick_item_auras(w: &mut EngineWorld, i: usize) {
    for slot in (0..INV_SLOTS).filter(|&s| slot_active(s)) {
        let key = i * INV_SLOTS + slot;
        if w.inv_count[key] == 0 {
            continue;
        }
        let Some(ai) = item_def(w, w.inv_kind[key]).map(|d| d.aura).filter(|&a| a != NO_INDEX) else { continue };
        let ai = ai as usize;
        let ext = ext_of(w, ai);
        if ext.flags & FLAG_AURA == 0 && ext.flags & (FLAG_PROC_ATTACK | FLAG_PROC_ATTACKED) != 0 {
            continue;
        }
        let period = w.ability_field(i, ai, SCALED_PERIOD, ext.period).max(1);
        if (w.ticks as i32).wrapping_add(i as i32).rem_euclid(period) != 0 {
            continue;
        }
        let (x, y) = (w.pos_x[i], w.pos_y[i]);
        run_effects(w, i, ai, x, y, i as i32);
    }
}

pub fn tick_auras(w: &mut EngineWorld, i: usize) {
    for (ai, slot) in passive_sources(w, i) {
        if cooldown(w, slot) > 0 {
            continue;
        }
        let ext = ext_of(w, ai);
        if ext.flags & FLAG_AURA == 0 {
            continue;
        }
        let ability = w.cat.abilities[ai];
        if let Slot::Ability(idx) = slot {
            if ability.skill.is_some() && w.abil_rank[idx] == 0 {
                continue;
            }
        }
        let period = w.ability_field(i, ai, SCALED_PERIOD, ext.period).max(1);
        set_cooldown(w, slot, period);
        let (x, y) = (w.pos_x[i], w.pos_y[i]);
        run_effects(w, i, ai, x, y, i as i32);
    }
}

pub fn hit_procs(w: &mut EngineWorld, attacker: usize, victim: usize) {
    w.spell.hits_made[attacker] += 1;
    run_procs(w, attacker, victim, FLAG_PROC_ATTACK, victim as i32);
    if w.alive[victim] != 0 {
        w.spell.hits_taken[victim] += 1;
        run_procs(w, victim, attacker, FLAG_PROC_ATTACKED, attacker as i32);
    }
}
