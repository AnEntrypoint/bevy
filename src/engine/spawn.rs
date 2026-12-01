use super::aggro::aggro_clear;
use super::chase::chase_clear;
use super::combat::swing::ORDERED;
use super::combat::targeting::LAYER_GROUND;
use super::data::types::Unit;
use super::fixed;
use super::inventory::{bump_item_gen, touch};
use super::orders::ORDER_MOVE;
use super::refusal::Refusal;
use super::spell::{DOT_SLOTS, STAT_COUNT, TMOD_SLOTS, APPLIED};
use super::status::SLOW_NONE;
use super::world::STATUS_KINDS;
use super::waypoints::waypoint_clear;
use super::world::{EngineWorld, StrikeStamp, ABILITY_SLOTS, BUFF_SLOTS, DEFAULT_PERCENT, INV_SLOTS, KIND_ACTOR, MAX_PLAYERS};

pub const KIND_MINERAL: u8 = 1;
pub const KIND_GEYSER: u8 = 2;

pub trait SpawnHooks {
    fn refresh_passives(&mut self, w: &mut EngineWorld, unit: usize);
}

pub fn classify(def: &Unit) -> u8 {
    match def.resource_kind {
        1 => KIND_MINERAL,
        2 => KIND_GEYSER,
        _ => KIND_ACTOR,
    }
}

pub fn fits(w: &mut EngineWorld, kind: u32, x: i32, y: i32) -> bool {
    let Some(def) = w.cat.units.get(kind as usize).copied() else {
        return false;
    };
    if !def.is_air() && !w.grid.walkable(fixed::to_int(x), fixed::to_int(y)) {
        return false;
    }
    if !w.cell_has_room(x, y) {
        w.stats.last_refusal = Refusal::CellFull;
        return false;
    }
    true
}

pub fn spawn_for(w: &mut EngineWorld, hooks: &mut impl SpawnHooks, player: u8, kind: u32, x: i32, y: i32) -> Option<usize> {
    if w.head >= w.cap || !fits(w, kind, x, y) {
        return None;
    }
    let i = w.head;
    w.head += 1;
    w.n = w.head;
    init_slot(w, hooks, i, player, kind, x, y);
    Some(i)
}

pub fn spawn_at(w: &mut EngineWorld, hooks: &mut impl SpawnHooks, index: usize, kind: u32, player: u8, x: i32, y: i32) -> bool {
    if index >= w.cap || w.alive[index] != 0 || !fits(w, kind, x, y) {
        return false;
    }
    if index >= w.head {
        w.head = index + 1;
        w.n = w.head;
    }
    init_slot(w, hooks, index, player, kind, x, y);
    true
}

pub fn clear_statuses(w: &mut EngineWorld, i: usize) {
    for k in 0..STATUS_KINDS {
        w.status_left[i * STATUS_KINDS + k] = 0;
    }
    w.slow_mul[i] = SLOW_NONE;
}

pub fn clear_timed(w: &mut EngineWorld, i: usize) {
    for k in i * TMOD_SLOTS..(i + 1) * TMOD_SLOTS {
        if w.spell.tmod_code[k] >= 0 {
            let code = w.spell.tmod_code[k] as usize;
            w.spell.smod[i * STAT_COUNT + code] -= w.spell.tmod_amt[k];
        }
        w.spell.tmod_code[k] = -1;
        w.spell.tmod_amt[k] = 0;
        w.spell.tmod_left[k] = 0;
    }
    for k in i * DOT_SLOTS..(i + 1) * DOT_SLOTS {
        w.spell.dot_left[k] = 0;
        w.spell.dot_src[k] = -1;
    }
}

pub fn clear_spell_unit(w: &mut EngineWorld, i: usize) {
    w.spell.upg[i] = 0;
    w.spell.smod[i * STAT_COUNT..(i + 1) * STAT_COUNT].fill(0);
    w.spell.applied[i * ABILITY_SLOTS * APPLIED..(i + 1) * ABILITY_SLOTS * APPLIED].fill(0);
    clear_timed(w, i);
    w.spell.ill_out[i] = 0;
    w.spell.ill_in[i] = 0;
    w.spell.taunter[i] = -1;
    w.spell.hex_speed[i] = 0;
    w.spell.hits_taken[i] = 0;
    w.spell.hits_made[i] = 0;
    w.spell.disp_left[i] = 0;
    w.spell.charge_n[i * ABILITY_SLOTS..(i + 1) * ABILITY_SLOTS].fill(-1);
    w.spell.charge_t[i * ABILITY_SLOTS..(i + 1) * ABILITY_SLOTS].fill(0);
}

fn inventory_clear(w: &mut EngineWorld, unit: usize) {
    let base = unit * INV_SLOTS;
    for at in base..base + INV_SLOTS {
        w.inv_kind[at] = 0;
        w.inv_count[at] = 0;
        w.item_cd[at] = 0;
    }
    bump_item_gen(w, unit);
}

fn stash_clear(w: &mut EngineWorld, unit: usize) {
    let base = unit * INV_SLOTS;
    for at in base..base + INV_SLOTS {
        w.stash_kind[at] = 0;
        w.stash_count[at] = 0;
    }
    bump_item_gen(w, unit);
}

fn init_slot(w: &mut EngineWorld, hooks: &mut impl SpawnHooks, i: usize, player: u8, kind: u32, x: i32, y: i32) {
    let ty = kind as usize;
    let def = w.cat.units[ty];
    w.pos_x[i] = x;
    w.pos_y[i] = y;
    w.tgt_x[i] = x;
    w.tgt_y[i] = y;
    w.groups.clear(i);
    aggro_clear(w, i);
    waypoint_clear(w, i);
    chase_clear(w, i);
    w.expiry.expires[i] = 0;
    w.order_memory.clear(i);
    w.order_queue.clear(i);
    clear_spell_unit(w, i);
    w.vel_x[i] = 0;
    w.vel_y[i] = 0;
    w.hp[i] = fixed::from_int(def.health);
    w.hp_max[i] = w.hp[i];
    w.shield[i] = fixed::from_int(def.shield);
    w.shield_max[i] = w.shield[i];
    w.shield_timed[i] = 0;
    w.shield_until[i] = 0;
    w.shield_lock[i] = 0;
    w.heavy_hit[i] = 0;
    w.radius[i] = fixed::from_milli(def.radius);
    w.speed[i] = fixed::from_milli(def.speed);
    w.armor[i] = fixed::from_int(def.armor);
    if def.has_weapon() {
        w.damage[i] = fixed::from_int(def.weapon_damage);
        w.range_q[i] = fixed::from_milli(def.weapon_range);
        w.period[i] = def.weapon_period.max(1);
    } else {
        w.damage[i] = 0;
        w.range_q[i] = 0;
        w.period[i] = 1;
    }
    w.range_sq[i] = fixed::mul(w.range_q[i], w.range_q[i]);
    w.cooldown[i] = 0;
    w.sight_cells[i] = fixed::round(fixed::from_milli(def.sight)).max(0);
    w.player[i] = player;
    w.alive[i] = 1;
    inventory_clear(w, i);
    stash_clear(w, i);
    w.xp_total[i] = 0;
    w.unit_kills[i] = 0;
    w.unit_deaths[i] = 0;
    w.unit_credits[i] = 0;
    w.strike_target[i] = -1;
    w.attack_order[i] = -1;
    for u in 0..w.n {
        if w.attack_order[u] == i as i32 {
            w.attack_order[u] = -1;
        }
    }
    w.swing_target[i] = -1;
    w.swing_left[i] = 0;
    w.swing.clear(i);
    for u in 0..w.n {
        let t = w.swing_target[u];
        if t >= 0 && ((t & !ORDERED) as usize) == i && ((t & !ORDERED) as usize) < w.n {
            w.swing_target[u] = -1;
            w.swing_left[u] = 0;
            w.swing.point[u] = 0;
        }
    }
    w.armour_scale[i] = fixed::ONE;
    w.speed_floor[i] = 0;
    w.speed_cap[i] = i32::MAX;
    w.miss_chance[i] = 0;
    w.block_until[i] = 0;
    w.magic_keep[i] = 100;
    w.damage_keep[i] = 100;
    w.response_keep[i] = 100;
    w.killer[i] = -1;
    w.hitters.clear(i);
    w.type_of[i] = ty as i32;
    w.filter[i] = def.filter;
    w.response[i] = def.response;
    w.flying[i] = u8::from(def.is_air());
    w.targets[i] = LAYER_GROUND;
    w.kind[i] = classify(&def);
    w.blocked[i] = 0;
    w.routed[i] = 0;
    w.order_kind[i] = ORDER_MOVE;
    w.patrol_x[i] = x;
    w.patrol_y[i] = y;
    w.follow_target[i] = -1;
    w.heading[i] = 0;
    w.turn_step[i] = 0;
    w.hold_fire[i] = 0;
    w.strike_on_move[i] = 0;
    w.strike_stamp[i] = StrikeStamp::NONE;
    w.walk_probe[i] = [0; super::combat::issue::WALK_PROBE_CODES];
    w.unit_scale[i] = DEFAULT_PERCENT;
    w.amount[i] = match w.kind[i] {
        KIND_MINERAL => w.cat.econ.resource_a_per_patch,
        KIND_GEYSER => w.cat.econ.gas_per_geyser,
        _ => 0,
    };
    w.trig_hit[i] = 0;
    w.trig_spawn[i] = 1;
    w.last_hit[i] = w.ticks;
    w.bash_ready[i] = 0;
    w.trig_idle[i] = 0;
    for slot in 0..ABILITY_SLOTS {
        w.trig_ready[i * ABILITY_SLOTS + slot] = 0;
    }
    for k in 0..BUFF_SLOTS {
        w.buff_kind[i * BUFF_SLOTS + k] = -1;
    }
    clear_statuses(w, i);
    for slot in 0..ABILITY_SLOTS {
        w.abil_idx[i * ABILITY_SLOTS + slot] = -1;
        w.abil_cd[i * ABILITY_SLOTS + slot] = 0;
        w.abil_rank[i * ABILITY_SLOTS + slot] = 0;
    }
    for slot in 0..(def.abil_count as usize).min(ABILITY_SLOTS) {
        if let Some(&ai) = w.cat.uabl.get(def.abil_first as usize + slot) {
            w.abil_idx[i * ABILITY_SLOTS + slot] = i32::from(ai);
            w.abil_cd[i * ABILITY_SLOTS + slot] = w.cat.abilities.get(ai as usize).map_or(0, |a| a.initial_cooldown);
            w.abil_on = true;
        }
    }
    w.energy[i] = 0;
    hooks.refresh_passives(w, i);
    if (player as usize) < MAX_PLAYERS {
        w.has_seer[player as usize] = true;
    }
    touch(w, i);
    super::buckets::bucket_add(w, i);
}
