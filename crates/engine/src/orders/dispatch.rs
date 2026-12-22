use super::super::astar;
use super::super::combat::strike::{strike_measure, strike_stop};
use super::super::combat::targeting::{denies, hostile, layer_of};
use super::super::fixed::{self, SHIFT};
use super::super::refusal::Refusal;
use super::super::status::stunned;
use super::super::world::EngineWorld;
use super::super::inventory::touch;
use super::{ORDER_FOLLOW, ORDER_HOLD, ORDER_MOVE, ORDER_PATROL, ORDER_STOP};

pub trait OrderEffects {
    fn interrupt_channel(&mut self, w: &mut EngineWorld, unit: usize);
    fn record(&mut self, w: &mut EngineWorld, unit: usize);
    fn visible(&self, w: &EngineWorld, player_of: u8, unit: usize) -> bool;
    fn order_attack(&mut self, w: &mut EngineWorld, unit: usize, target: usize) -> Result<(), Refusal>;
    fn strikes_on_move(&self, w: &EngineWorld, unit: usize) -> bool;
    fn interrupt_for_move(&mut self, w: &mut EngineWorld, unit: usize);
}

fn cell_of(v: i32) -> i32 {
    fixed::to_int(v)
}

pub fn clamp_to_grid(w: &EngineWorld, x: i32, y: i32) -> (i32, i32) {
    let max_x = fixed::from_int(w.grid.w as i32 - 1);
    let max_y = fixed::from_int(w.grid.h as i32 - 1);
    (x.clamp(0, max_x), y.clamp(0, max_y))
}

pub fn needs_route(w: &EngineWorld, i: usize, x: i32, y: i32) -> bool {
    w.flying[i] == 0 && !astar::line_clear(&w.grid, (cell_of(w.pos_x[i]), cell_of(w.pos_y[i])), (cell_of(x), cell_of(y)))
}

pub fn move_fixed(w: &mut EngineWorld, i: usize, x: i32, y: i32) -> bool {
    if i >= w.n || w.alive[i] == 0 {
        return false;
    }
    let (x, y) = clamp_to_grid(w, x, y);
    w.tgt_x[i] = x;
    w.tgt_y[i] = y;
    touch(w, i);
    true
}

pub fn issue_order_kind(w: &mut EngineWorld, fx: &mut impl OrderEffects, i: usize, kind: u8, x: i32, y: i32) -> Result<(), Refusal> {
    if kind > ORDER_HOLD {
        return Err(Refusal::InvalidOrderKind);
    }
    if i >= w.n || w.alive[i] == 0 {
        return Err(Refusal::NoTarget);
    }
    if stunned(w, i) {
        return Err(Refusal::Stunned);
    }
    let mut rewarm = false;
    match kind {
        ORDER_STOP | ORDER_HOLD => {
            w.tgt_x[i] = w.pos_x[i];
            w.tgt_y[i] = w.pos_y[i];
        }
        _ => {
            let (x, y) = clamp_to_grid(w, x, y);
            if w.flying[i] == 0 && !w.grid.walkable(cell_of(x), cell_of(y)) {
                return Err(Refusal::InvalidOrderTarget);
            }
            if kind == ORDER_PATROL {
                w.patrol_x[i] = w.pos_x[i];
                w.patrol_y[i] = w.pos_y[i];
            }
            w.tgt_x[i] = x;
            w.tgt_y[i] = y;
            rewarm = needs_route(w, i, x, y);
        }
    }
    let moving_stop = matches!(kind, ORDER_STOP | ORDER_PATROL) || (kind == ORDER_MOVE && !fx.strikes_on_move(w, i));
    if moving_stop {
        fx.interrupt_for_move(w, i);
    }
    w.order_kind[i] = kind;
    w.follow_target[i] = -1;
    w.attack_order[i] = -1;
    w.routed[i] = u8::from(rewarm);
    fx.interrupt_channel(w, i);
    touch(w, i);
    fx.record(w, i);
    Ok(())
}

pub fn issue_follow(w: &mut EngineWorld, fx: &mut impl OrderEffects, i: usize, leader: usize) -> Result<(), Refusal> {
    if i >= w.n || w.alive[i] == 0 || leader >= w.n || leader == i || w.alive[leader] == 0 {
        return Err(Refusal::NoTarget);
    }
    if stunned(w, i) {
        return Err(Refusal::Stunned);
    }
    w.follow_target[i] = leader as i32;
    w.tgt_x[i] = w.pos_x[leader];
    w.tgt_y[i] = w.pos_y[leader];
    w.order_kind[i] = ORDER_FOLLOW;
    w.attack_order[i] = -1;
    w.routed[i] = 0;
    fx.interrupt_for_move(w, i);
    fx.interrupt_channel(w, i);
    touch(w, i);
    fx.record(w, i);
    Ok(())
}

pub fn approach_to(w: &mut EngineWorld, i: usize, x: i32, y: i32) {
    let from = (cell_of(w.pos_x[i]), cell_of(w.pos_y[i]));
    let to = (cell_of(x), cell_of(y));
    if w.flying[i] != 0 || astar::line_clear(&w.grid, from, to) {
        move_fixed(w, i, x, y);
        return;
    }
    let near = astar::span(from, to) <= astar::ASTAR_MAX_SPAN;
    let goal = if near { w.grid.nearest_walkable(to.0, to.1, 8) } else { None };
    let route = goal.and_then(|g| astar::route(&w.grid, from, g, astar::ASTAR_NODE_BUDGET));
    let waypoint = route.and_then(|path| path.get(astar::APPROACH_LOOKAHEAD.min(path.len()).max(1) - 1).copied());
    match waypoint {
        Some(c) => {
            let (wx, wy) = astar::cell_centre(c);
            move_fixed(w, i, wx, wy);
        }
        None => {
            let (ax, ay) = if w.flying[i] != 0 || w.grid.walkable(to.0, to.1) {
                (x, y)
            } else {
                w.grid.nearest_walkable(to.0, to.1, 8).map(astar::cell_centre).unwrap_or((x, y))
            };
            move_fixed(w, i, ax, ay);
            w.routed[i] = 1;
        }
    }
}

pub fn attack_is_legal(w: &EngineWorld, i: usize, target: usize, visible: impl FnOnce(&EngineWorld) -> bool) -> bool {
    i != target
        && w.damage[i] > 0
        && (hostile(w, w.player[i], w.player[target]) || denies(w, i, target))
        && (w.targets[i] & layer_of(w, target)) != 0
        && visible(w)
}

pub fn order_attack_or_approach(w: &mut EngineWorld, fx: &mut impl OrderEffects, i: usize, target: usize) -> Result<bool, Refusal> {
    if i >= w.n || w.alive[i] == 0 || target >= w.n || w.alive[target] == 0 {
        return Err(Refusal::NoTarget);
    }
    if stunned(w, i) {
        return Err(Refusal::Stunned);
    }
    if !attack_is_legal(w, i, target, |w| fx.visible(w, w.player[i], target)) {
        return Err(Refusal::InvalidOrderTarget);
    }
    let reach = (w.range_sq[i] as i64) << SHIFT;
    let (_, d2) = strike_measure(w, i, target);
    w.attack_order[i] = target as i32;
    if d2 <= reach {
        w.tgt_x[i] = w.pos_x[i];
        w.tgt_y[i] = w.pos_y[i];
        w.order_kind[i] = ORDER_MOVE;
        fx.order_attack(w, i, target)?;
        return Ok(true);
    }
    let (sx, sy) = strike_stop(w, i, target);
    if w.order_kind[i] == ORDER_STOP {
        w.order_kind[i] = ORDER_MOVE;
    }
    approach_to(w, i, sx, sy);
    Ok(false)
}


pub fn order(w: &mut EngineWorld, i: usize, x: i32, y: i32) {
    if i >= w.n {
        return;
    }
    let (x, y) = clamp_to_grid(w, x, y);
    w.tgt_x[i] = x;
    w.tgt_y[i] = y;
    w.order_kind[i] = ORDER_MOVE;
    w.follow_target[i] = -1;
    w.attack_order[i] = -1;
    w.routed[i] = u8::from(needs_route(w, i, x, y));
    super::super::combat::swing::interrupt_for_move(w, i);
    touch(w, i);
    if !w.in_tick {
        let (tick, kind, tx, ty) = (w.ticks, w.order_kind[i], w.tgt_x[i], w.tgt_y[i]);
        w.logs.record_order(tick, i as i32, kind, tx, ty);
    }
}

pub fn order_unit(w: &mut EngineWorld, i: usize, x: i32, y: i32) -> Result<(), String> {
    order(w, i, x, y);
    Ok(())
}

pub fn order_all(w: &mut EngineWorld, player: u8, x: i32, y: i32) {
    for i in 0..w.n {
        if w.alive[i] != 0 && w.player[i] == player {
            order(w, i, x, y);
        }
    }
}

pub fn advance_patrol(w: &mut EngineWorld, i: usize) {
    if w.order_kind[i] != super::ORDER_PATROL {
        return;
    }
    let dx = w.tgt_x[i].wrapping_sub(w.pos_x[i]) as i64;
    let dy = w.tgt_y[i].wrapping_sub(w.pos_y[i]) as i64;
    let one = fixed::ONE as i64;
    if dx * dx + dy * dy >= one * one {
        return;
    }
    std::mem::swap(&mut w.tgt_x[i], &mut w.patrol_x[i]);
    std::mem::swap(&mut w.tgt_y[i], &mut w.patrol_y[i]);
    w.routed[i] = 0;
}

const FOLLOW_STATION_MILLI: i32 = 2000;

pub fn advance_follow(w: &mut EngineWorld, i: usize) {
    if w.order_kind[i] != ORDER_FOLLOW {
        return;
    }
    let leader = w.follow_target[i];
    let live = leader >= 0 && (leader as usize) < w.n && w.alive[leader as usize] != 0;
    if !live {
        w.follow_target[i] = -1;
        w.order_kind[i] = ORDER_STOP;
        w.tgt_x[i] = w.pos_x[i];
        w.tgt_y[i] = w.pos_y[i];
        w.routed[i] = 0;
        touch(w, i);
        return;
    }
    let (lx, ly) = (w.pos_x[leader as usize], w.pos_y[leader as usize]);
    if super::queue::within_reach(w, i, lx, ly, FOLLOW_STATION_MILLI) {
        w.tgt_x[i] = w.pos_x[i];
        w.tgt_y[i] = w.pos_y[i];
        w.routed[i] = 0;
    } else {
        approach_to(w, i, lx, ly);
    }
}
