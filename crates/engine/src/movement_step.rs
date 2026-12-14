use super::chase::chasing;
use super::combat::issue::{attack_chase, commanded_strike};
use super::combat::swing::StrikeHook;
use super::combat::strike::dist2;
use super::facing::face_move;
use super::fixed::{self, ONE};
use super::orders::dispatch::{advance_follow, advance_patrol, OrderEffects};
use super::orders::{ORDER_ATTACK_MOVE, ORDER_MOVE};
use super::status::effective_speed;
use super::waypoints::walk_waypoint;
use super::world::EngineWorld;

pub fn walking(w: &EngineWorld, i: usize) -> bool {
    let moving_order = w.order_kind[i] == ORDER_MOVE
        || (w.order_kind[i] == ORDER_ATTACK_MOVE && w.strike_on_move[i] != 0);
    moving_order
        && w.attack_order[i] < 0
        && (w.vel_x[i] != 0 || w.vel_y[i] != 0)
        && effective_speed(w, i) > 0
        && dist2(w.pos_x[i], w.pos_y[i], w.tgt_x[i], w.tgt_y[i]) > (ONE as i64) * (ONE as i64)
}

pub fn turns_to_strike(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) -> bool {
    if w.strike_on_move[i] == 0 {
        return false;
    }
    let target = w.strike_target[i];
    let (visible, detected) = if target >= 0 && (target as usize) < w.n {
        hook.sees(w, i, target as usize)
    } else {
        (false, false)
    };
    commanded_strike(w, i, visible, detected).is_some()
}

pub fn steer_unit(w: &mut EngineWorld, i: usize) {
    let speed = effective_speed(w, i);
    let hand_destination = w.dest_id[i] == 0;
    let (cx, cy) = (fixed::to_int(w.pos_x[i]), fixed::to_int(w.pos_y[i]));
    let field_dir = w
        .cur_field
        .and_then(|slot| w.paths.fields.get(slot).and_then(|f| f.as_ref()))
        .and_then(|f| f.dir_fixed(cx, cy));
    w.steer(i, speed, hand_destination, field_dir);
}

pub fn step_movement(
    w: &mut EngineWorld,
    hook: &mut (impl StrikeHook + OrderEffects),
    i: usize,
    before: (i32, i32, i32, i32),
) {
    attack_chase(w, hook, i);
    if !chasing(w, i) {
        walk_waypoint(w, hook, i);
    }
    advance_follow(w, i);
    w.route_for(i);
    steer_unit(w, i);
    if w.integrate(i).is_err() {
        w.refuse(super::refusal::Refusal::CellFull);
    }
    advance_patrol(w, i);
    if !turns_to_strike(w, hook, i) {
        face_move(w, i, before.0, before.1);
    }
}
