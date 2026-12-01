use super::super::facing::face_target;
use super::super::status::{self, disarmed, stunned};
use super::super::world::EngineWorld;
use super::strike::strike_ready;
use super::swing::{launch_strike, StrikeHook};

pub const WALK_PROBE_CODES: usize = 4;
pub const WALK_LAUNCHED: usize = 0;
pub const WALK_COOLING: usize = 1;
pub const WALK_NOT_COMMANDABLE: usize = 2;
pub const WALK_OUT_OF_ARC: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoTarget,
    Stunned,
    InvalidOrderTarget,
    Cooldown,
}

pub fn record_walk(w: &mut EngineWorld, i: usize, code: usize) {
    w.walk_probe[i][code] = w.walk_probe[i][code].wrapping_add(1);
}

pub fn strikes_on_move(w: &EngineWorld, i: usize) -> bool {
    w.strike_on_move.get(i).is_some_and(|&v| v != 0)
}

pub fn stamp_reach(w: &mut EngineWorld, i: usize, visible: bool, detected: bool) {
    let t = w.strike_target[i];
    if t >= 0 && w.strike_stamp[i].target != t {
        w.strike_stamp[i] = super::super::world::StrikeStamp { target: t, ..super::super::world::StrikeStamp::NONE };
    }
    if w.strike_stamp[i].reach >= 0 || t < 0 || t as usize >= w.n {
        return;
    }
    if strike_ready(w, i, t as usize, visible, detected) {
        w.strike_stamp[i].reach = w.ticks as i32;
    }
}

pub fn commanded_strike(w: &EngineWorld, i: usize, visible: bool, detected: bool) -> Option<usize> {
    if w.damage[i] <= 0 || stunned(w, i) || disarmed(w, i) || w.hold_fire[i] != 0 {
        return None;
    }
    let t = w.strike_target[i];
    if t < 0 || t as usize >= w.n {
        return None;
    }
    let j = t as usize;
    strike_ready(w, i, j, visible, detected).then_some(j)
}

pub fn commanded_strike_index(w: &EngineWorld, i: usize, visible: bool, detected: bool) -> i32 {
    commanded_strike(w, i, visible, detected).map_or(-1, |j| j as i32)
}

pub fn set_strike_target(w: &mut EngineWorld, i: usize, target: i32) -> Result<(), &'static str> {
    if i >= w.n {
        return Err("invalid_unit");
    }
    if target >= w.n as i32 {
        return Err("invalid_target");
    }
    w.strike_target[i] = target.max(-1);
    Ok(())
}

pub fn attack(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize, walking: bool) {
    let target = w.strike_target[i];
    let (visible, detected) = if target >= 0 && (target as usize) < w.n {
        hook.sees(w, i, target as usize)
    } else {
        (false, false)
    };
    stamp_reach(w, i, visible, detected);
    if w.damage[i] <= 0 || stunned(w, i) || disarmed(w, i) {
        return;
    }
    let t = w.strike_target[i];
    let watched = walking && strikes_on_move(w, i) && t >= 0 && (t as usize) < w.n && strike_ready(w, i, t as usize, visible, detected);
    if w.cooldown[i] > 0 {
        w.cooldown[i] -= 1;
        if w.cooldown[i] > 0 {
            if watched {
                record_walk(w, i, WALK_COOLING);
            }
            return;
        }
    }
    let Some(b) = commanded_strike(w, i, visible, detected) else {
        if watched {
            record_walk(w, i, WALK_NOT_COMMANDABLE);
        }
        return;
    };
    if walking && w.strike_on_move[i] == 0 {
        return;
    }
    if !face_target(w, i, b) {
        if watched {
            record_walk(w, i, WALK_OUT_OF_ARC);
        }
        return;
    }
    w.cooldown[i] = status::attack_period(w, i);
    launch_strike(w, hook, i, b, false);
    if watched {
        record_walk(w, i, WALK_LAUNCHED);
    }
}

pub fn order_attack(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize, target: usize) -> Result<(), Refusal> {
    if i >= w.n || w.alive[i] == 0 || target >= w.n || w.alive[target] == 0 {
        return Err(Refusal::NoTarget);
    }
    if stunned(w, i) || disarmed(w, i) {
        return Err(Refusal::Stunned);
    }
    let (visible, detected) = hook.sees(w, i, target);
    if !strike_ready(w, i, target, visible, detected) {
        return Err(Refusal::InvalidOrderTarget);
    }
    if w.cooldown[i] > 1 {
        return Err(Refusal::Cooldown);
    }
    if w.hold_fire[i] != 0 || !face_target(w, i, target) {
        return Ok(());
    }
    w.cooldown[i] = status::attack_period(w, i);
    launch_strike(w, hook, i, target, true);
    Ok(())
}


pub fn attack_chase(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) {
    use super::super::orders::{ORDER_HOLD, ORDER_STOP};
    use super::super::orders::dispatch::approach_to;
    use super::super::status::stunned as is_stunned;
    use super::strike::strike_stop;
    use super::targeting::{can_target, denies};
    let t = w.attack_order[i];
    if t >= 0 && (w.order_kind[i] == ORDER_STOP || w.order_kind[i] == ORDER_HOLD) {
        w.attack_order[i] = -1;
        return;
    }
    if t < 0 {
        return;
    }
    let j = t as usize;
    if j >= w.n || w.alive[j] == 0 {
        w.attack_order[i] = -1;
        return;
    }
    let (visible, detected) = hook.sees(w, i, j);
    if !can_target(w, i, j, visible, detected) && !denies(w, i, j) {
        w.attack_order[i] = -1;
        return;
    }
    if w.hold_fire[i] != 0 || is_stunned(w, i) || w.channel_left[i] > 0 {
        return;
    }
    if strike_ready(w, i, j, visible, detected) {
        w.tgt_x[i] = w.pos_x[i];
        w.tgt_y[i] = w.pos_y[i];
        return;
    }
    if w.swing.busy(i) {
        return;
    }
    let (sx, sy) = strike_stop(w, i, j);
    if w.tgt_x[i] != sx || w.tgt_y[i] != sy {
        approach_to(w, i, sx, sy);
        super::super::inventory::touch(w, i);
    }
}
