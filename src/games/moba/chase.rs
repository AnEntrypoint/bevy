use std::collections::BTreeMap;

use jayzee_engine::acquire::acquire_of;
use jayzee_engine::aggro::aggro_target;
use jayzee_engine::chase::chase_get;
use jayzee_engine::combat::strike::{dist2, is_structure};
use jayzee_engine::combat::targeting::{can_target, hostile};
use jayzee_engine::fixed::from_milli;
use jayzee_engine::native_hooks::sight_of;
use jayzee_engine::orders::{ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_MOVE, ORDER_STOP};
use jayzee_engine::replay_commands::Command;
use jayzee_engine::world::EngineWorld;

use super::rules::MobaRules;

const ACQUIRE_PERIOD: i64 = 4;
const ARRIVED_MILLI: i32 = 1000;

#[derive(Clone, Copy)]
pub struct Resume {
    x: i32,
    y: i32,
    engaged: bool,
}

#[derive(Default)]
pub struct State {
    resume: BTreeMap<usize, Resume>,
    aim: BTreeMap<usize, (i32, i32)>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { resume, aim } = self;
        resume.remove(&unit);
        aim.remove(&unit);
    }
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let now = i64::from(w.ticks);
    for u in 0..w.n {
        let range = acquire_of(w, u);
        if range > 0 && w.alive[u] != 0 {
            if w.is_attributed(u) {
                hero_step(rules, w, u, range, now);
            } else {
                creep_step(rules, w, u, range, now);
            }
        }
    }
}

fn pos(w: &EngineWorld, u: usize) -> (i32, i32) {
    (w.pos_x[u], w.pos_y[u])
}

fn order(w: &EngineWorld, u: usize) -> (u8, i32, i32) {
    (w.order_kind[u], w.tgt_x[u], w.tgt_y[u])
}

fn alive(w: &EngineWorld, u: usize) -> bool {
    u < w.n && w.alive[u] != 0
}

fn within(w: &EngineWorld, a: usize, b: usize, range_fixed: i32) -> bool {
    let (ax, ay) = pos(w, a);
    let (bx, by) = pos(w, b);
    let (dx, dy) = (i64::from(ax) - i64::from(bx), i64::from(ay) - i64::from(by));
    let r = i64::from(range_fixed);
    dx * dx + dy * dy <= r * r
}

fn units_near(w: &EngineWorld, x: i32, y: i32, radius: i32) -> Vec<usize> {
    let r = i64::from(radius.max(0));
    (0..w.n).filter(|&k| w.alive[k] != 0 && dist2(w.pos_x[k], w.pos_y[k], x, y) <= r * r).collect()
}

fn can_target_now(w: &EngineWorld, u: usize, j: usize) -> bool {
    let p = w.player[u];
    if !can_target(w, u, j, true, true) {
        return false;
    }
    let (visible, detected) = sight_of(w, p, j);
    can_target(w, u, j, visible, detected)
}

fn nearest_creep_target(w: &EngineWorld, u: usize, range: i32) -> Option<usize> {
    let (ux, uy) = pos(w, u);
    let mut best: Option<(usize, i64)> = None;
    for j in units_near(w, ux, uy, from_milli(range)) {
        if j == u || is_structure(w, j) || !hostile(w, w.player[u], w.player[j]) || !can_target_now(w, u, j) {
            continue;
        }
        let (jx, jy) = pos(w, j);
        let (dx, dy) = (i64::from(jx) - i64::from(ux), i64::from(jy) - i64::from(uy));
        let d = dx * dx + dy * dy;
        if best.map_or(true, |(_, best_d)| d < best_d) {
            best = Some((j, d));
        }
    }
    best.map(|(j, _)| j)
}

fn chase_clear(rules: &mut MobaRules, w: &mut EngineWorld, u: usize) {
    rules.emit(w, Command::ChaseSet { unit: u, target: -1, kind: 0, x: 0, y: 0 });
}

fn attack_move(rules: &mut MobaRules, u: usize, x: i32, y: i32) {
    rules.queued.push(Command::AttackMove { unit: u as u32, x, y });
}

fn creep_step(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, range: i32, now: i64) {
    if aggro_target(w, u) >= 0 {
        return;
    }
    let (kind, dx, dy) = order(w, u);
    let (target, ret_kind, ret_x, ret_y) = chase_get(w, u);
    if target >= 0 {
        if kind == ORDER_HOLD {
            chase_clear(rules, w, u);
            return;
        }
        let t = target as usize;
        if !alive(w, t) || !hostile(w, w.player[u], w.player[t]) || !within(w, u, t, from_milli(range)) {
            chase_clear(rules, w, u);
            rules.emit(w, Command::Kind { unit: u, kind: ret_kind, x: ret_x, y: ret_y });
            return;
        }
        let (tx, ty) = pos(w, t);
        if dx != tx || dy != ty {
            attack_move(rules, u, tx, ty);
        }
        return;
    }
    if kind == ORDER_HOLD || (now + u as i64) % ACQUIRE_PERIOD != 0 {
        return;
    }
    let Some(t) = nearest_creep_target(w, u, range) else { return };
    rules.emit(w, Command::ChaseSet { unit: u, target: t as i32, kind, x: dx, y: dy });
    let (tx, ty) = pos(w, t);
    attack_move(rules, u, tx, ty);
}

fn hero_idle(w: &EngineWorld, u: usize, kind: u8, dx: i32, dy: i32) -> bool {
    if kind == ORDER_ATTACK_MOVE {
        return true;
    }
    if kind == ORDER_STOP {
        return pos(w, u) == (dx, dy);
    }
    if kind != ORDER_MOVE {
        return false;
    }
    let (ux, uy) = pos(w, u);
    let (ex, ey) = (i64::from(dx) - i64::from(ux), i64::from(dy) - i64::from(uy));
    let arrived = i64::from(from_milli(ARRIVED_MILLI));
    ex * ex + ey * ey <= arrived * arrived
}

fn hero_chase(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, target: usize) {
    let (tx, ty) = pos(w, target);
    attack_move(rules, u, tx, ty);
    rules.chase.aim.insert(u, (tx, ty));
    let (_, ox, oy) = order(w, u);
    rules.emit(w, Command::ChaseSet { unit: u, target: target as i32, kind: 0, x: ox, y: oy });
}

fn hero_engage(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, target: usize, kind: u8, dx: i32, dy: i32) {
    if kind == ORDER_ATTACK_MOVE {
        rules.chase.resume.insert(u, Resume { x: dx, y: dy, engaged: false });
    } else {
        rules.chase.resume.remove(&u);
    }
    hero_chase(rules, w, u, target);
}

fn hero_step(rules: &mut MobaRules, w: &mut EngineWorld, u: usize, range: i32, now: i64) {
    if w.attack_order.get(u).copied().unwrap_or(-1) >= 0 {
        if let Some(resume) = rules.chase.resume.get_mut(&u) {
            resume.engaged = true;
        }
        return;
    }
    let casting = w.channel_left[u] > 0;
    if casting {
        return;
    }
    let (kind, dx, dy) = order(w, u);
    let (target, _, last_x, last_y) = chase_get(w, u);
    if target >= 0 {
        let t = target as usize;
        let (tx, ty) = pos(w, t);
        let aim = rules.chase.aim.get(&u).copied();
        let ours = kind == ORDER_ATTACK_MOVE
            && ((dx == last_x && dy == last_y) || aim.is_some_and(|(ax, ay)| dx == ax && dy == ay));
        if ours && alive(w, t) && hostile(w, w.player[u], w.player[t]) && within(w, u, t, from_milli(range)) {
            if dx != tx || dy != ty {
                hero_chase(rules, w, u, t);
            }
            return;
        }
        chase_clear(rules, w, u);
        rules.chase.aim.remove(&u);
        let resume = rules.chase.resume.remove(&u);
        let struck_back = resume.is_some_and(|r| r.engaged) && kind == ORDER_MOVE && hero_idle(w, u, kind, dx, dy);
        match resume {
            Some(r) if ours || struck_back => attack_move(rules, u, r.x, r.y),
            _ if ours => {
                let (ux, uy) = pos(w, u);
                rules.emit(w, Command::Kind { unit: u, kind: ORDER_STOP, x: ux, y: uy });
            }
            _ => {}
        }
        return;
    }
    if (now + u as i64) % ACQUIRE_PERIOD != 0 || !hero_idle(w, u, kind, dx, dy) {
        return;
    }
    if let Some(t) = nearest_creep_target(w, u, range) {
        hero_engage(rules, w, u, t, kind, dx, dy);
    }
}