use super::aggro::tick_healing;
use super::inventory::touch;
use super::orders::ORDER_ATTACK_MOVE;
use super::orders::ORDER_HOLD;
use super::projectiles::tick_projectiles;
use super::status::stunned;
use super::timed_life::tick_timed_life;
use super::groups::tick_groups;
use super::world::{EngineWorld, ABILITY_SLOTS, INV_SLOTS};

pub const VIS_PERIOD: u32 = 8;

pub trait TickHooks {
    fn rebucket(&mut self, w: &mut EngineWorld);
    fn refresh_vision(&mut self, w: &mut EngineWorld);
    fn tick_obstacles(&mut self, w: &mut EngineWorld);
    fn tick_respawns(&mut self, w: &mut EngineWorld);
    fn spawn_at(&mut self, w: &mut EngineWorld, unit: usize, kind: u32, player: u8, x: i32, y: i32) -> bool;
    fn tick_spells(&mut self, w: &mut EngineWorld);
    fn advance_order_queue(&mut self, w: &mut EngineWorld);
    fn fire_triggers(&mut self, w: &mut EngineWorld, unit: usize);
    fn tick_swing(&mut self, w: &mut EngineWorld, unit: usize);
    fn regen_health(&mut self, w: &mut EngineWorld, unit: usize);
    fn tick_channel(&mut self, w: &mut EngineWorld, unit: usize);
    fn separate(&mut self, w: &mut EngineWorld, unit: usize);
    fn move_unit(&mut self, w: &mut EngineWorld, unit: usize, before: (i32, i32, i32, i32));
    fn note_idle(&mut self, w: &mut EngineWorld, unit: usize);
    fn attack(&mut self, w: &mut EngineWorld, unit: usize);
    fn fire_destroyed(&mut self, w: &mut EngineWorld);
}

fn tick_cooldowns(w: &mut EngineWorld, i: usize) {
    for slot in 0..ABILITY_SLOTS {
        let idx = i * ABILITY_SLOTS + slot;
        if w.abil_cd[idx] > 0 {
            w.abil_cd[idx] -= 1;
            if w.abil_cd[idx] == 0 {
                w.trig_ready[idx] = 1;
            }
        }
    }
    for key in i * INV_SLOTS..(i + 1) * INV_SLOTS {
        w.item_cd[key] = (w.item_cd[key] - 1).max(0);
    }
}

fn engaged(w: &EngineWorld, i: usize) -> bool {
    w.hold_override[i] == 1 && w.order_kind[i] == ORDER_ATTACK_MOVE
}

pub fn tick_with_cadence(w: &mut EngineWorld, hooks: &mut impl TickHooks, run_paths: bool, run_vision: bool) {
    w.in_tick = true;
    hooks.rebucket(w);
    if run_vision && w.fog && w.ticks % VIS_PERIOD == 0 {
        hooks.refresh_vision(w);
    }
    if run_paths {
        let grid = std::mem::take(&mut w.grid);
        w.paths.tick(&grid);
        w.grid = grid;
    }
    w.tick_statuses();
    w.tick_buffs();
    w.tick_healers();
    let mut missiles = std::mem::take(&mut w.missiles);
    tick_projectiles(w, &mut missiles);
    w.missiles = missiles;
    tick_timed_life(w, |w| w.expire_shields());
    hooks.tick_obstacles(w);
    hooks.tick_respawns(w);
    tick_groups(w, |w, i, kind, player, x, y| hooks.spawn_at(w, i, kind, player, x, y));
    hooks.tick_spells(w);
    hooks.advance_order_queue(w);
    for i in 0..w.n {
        if w.alive[i] == 0 {
            continue;
        }
        let before = (w.pos_x[i], w.pos_y[i], w.tgt_x[i], w.tgt_y[i]);
        if w.abil_on {
            tick_cooldowns(w, i);
        }
        hooks.fire_triggers(w, i);
        if w.alive[i] == 0 {
            continue;
        }
        hooks.tick_swing(w, i);
        w.regen_shield(i);
        hooks.regen_health(w, i);
        tick_healing(w, i);
        if w.channel_left[i] > 0 {
            hooks.tick_channel(w, i);
            continue;
        }
        if stunned(w, i) {
            w.vel_x[i] = 0;
            w.vel_y[i] = 0;
            continue;
        }
        if w.order_kind[i] == ORDER_HOLD || engaged(w, i) || (w.swing.busy(i) && w.strike_on_move[i] == 0) {
            hooks.separate(w, i);
        } else {
            hooks.move_unit(w, i, before);
        }
        if (w.pos_x[i], w.pos_y[i], w.tgt_x[i], w.tgt_y[i]) != before {
            touch(w, i);
        }
        hooks.note_idle(w, i);
        hooks.attack(w, i);
    }
    hooks.fire_destroyed(w);
    w.in_tick = false;
    w.ticks = w.ticks.wrapping_add(1);
}

pub fn tick(w: &mut EngineWorld, hooks: &mut impl TickHooks) {
    tick_with_cadence(w, hooks, true, true);
}
