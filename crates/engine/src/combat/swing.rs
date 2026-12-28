use super::super::aggro::TICKS_PER_SECOND;
use super::super::fixed::ONE;
use super::super::seam::Swinging;
use super::super::movement::isqrt;
use super::super::spell::S_ATTACK_SPEED;
use super::super::status::{self, BLIND};
use super::super::world::EngineWorld;
use super::damage::misses as roll_miss;
use super::strike::{dist2, stamp_land, stamp_launch, strike_ready};
use super::super::status::{disarmed, stunned};

pub const ORDERED: i32 = 1 << 24;
const INSTANT_SHOWN_TICKS: i32 = 2;

pub trait StrikeHook {
    fn strike(&mut self, w: &mut EngineWorld, attacker: usize, victim: usize);
    fn sees(&self, w: &EngineWorld, attacker: usize, victim: usize) -> (bool, bool);
}

#[derive(Clone, Debug)]
pub struct Swing {
    pub point: Vec<i32>,
    pub recover: Vec<i32>,
    pub windup: Vec<i32>,
    pub backswing: Vec<i32>,
    pub mx: Vec<i32>,
    pub my: Vec<i32>,
    pub tx: Vec<i32>,
    pub ty: Vec<i32>,
}

impl Swing {
    pub fn new(cap: usize) -> Swing {
        Swing { point: vec![0; cap], recover: vec![0; cap], windup: vec![0; cap], backswing: vec![0; cap], mx: vec![0; cap], my: vec![0; cap], tx: vec![0; cap], ty: vec![0; cap] }
    }

    pub fn busy(&self, i: usize) -> bool {
        self.point[i] > 0 || self.recover[i] > 0
    }

    pub fn clear(&mut self, i: usize) {
        self.point[i] = 0;
        self.recover[i] = 0;
    }
}

fn attack_ticks(w: &EngineWorld, i: usize, ms: u16) -> i32 {
    let total = (100 + status::bounded_stat(w, i, S_ATTACK_SPEED)).max(1) as i64;
    let ticks = (i64::from(ms) * TICKS_PER_SECOND as i64 * 100 + 500 * total) / (1000 * total);
    ticks.clamp(0, i32::MAX as i64) as i32
}

pub fn under_way(w: &EngineWorld, i: usize) -> Option<Swinging> {
    let (point, recover) = (w.swing.point[i], w.swing.recover[i]);
    let resting = point <= 0 && recover <= 0;
    if resting && (w.cooldown[i] <= 0 || w.damage[i] <= 0 || stunned(w, i) || disarmed(w, i)) {
        return None;
    }
    let ext = w.cat.unit_ext.get(w.type_of[i] as usize)?;
    let period = status::attack_period(w, i);
    let windup = if resting { attack_ticks(w, i, ext.attack_point) } else { w.swing.windup[i] };
    let backswing = if recover > 0 && point <= 0 { w.swing.backswing[i] } else { attack_ticks(w, i, ext.attack_backswing).min((period - windup).max(0)) };
    let passed = if point > 0 {
        windup - point
    } else if recover > 0 {
        windup + backswing - recover
    } else {
        let since_release = period - w.cooldown[i];
        let instant = windup == 0 && backswing == 0 && (0..INSTANT_SHOWN_TICKS).contains(&since_release);
        if !instant {
            return None;
        }
        since_release
    };
    Some(Swinging { started: w.ticks.saturating_sub(1 + passed as u32), windup: windup as u32, backswing: backswing as u32 })
}

fn swing_victim(w: &EngineWorld, i: usize) -> Option<usize> {
    let t = w.swing_target[i];
    (t >= 0 && (t & !ORDERED) < w.n as i32).then_some((t & !ORDERED) as usize)
}

fn cancel_swing(w: &mut EngineWorld, i: usize) {
    w.swing_left[i] = 0;
    w.swing_target[i] = -1;
    w.swing.point[i] = 0;
}

fn blind_chance(w: &EngineWorld, i: usize) -> i32 {
    let blind = if status::status_left(w, i, BLIND) > 0 { w.spell.blind_pct[i] * 65536 / 100 } else { 0 };
    w.miss_chance[i].max(blind)
}

fn missed(w: &mut EngineWorld, i: usize) -> bool {
    let chance = blind_chance(w, i);
    roll_miss(&mut w.rng, chance)
}

pub fn launch_strike(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize, b: usize, ordered: bool) {
    if w.swing_left[i] > 0 {
        w.swing_left[i] = 0;
        land_swing(w, hook, i);
    }
    let point = w.cat.unit_ext.get(w.type_of[i] as usize).map_or(0, |e| attack_ticks(w, i, e.attack_point));
    stamp_launch(w, i, b, point);
    w.swing_target[i] = b as i32 | if ordered { ORDERED } else { 0 };
    w.swing.windup[i] = point.max(0);
    if point <= 0 {
        release_swing(w, hook, i);
        return;
    }
    w.swing_left[i] = point;
    w.swing.point[i] = point;
}

fn release_swing(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) {
    let Some(b) = swing_victim(w, i) else {
        cancel_swing(w, i);
        return;
    };
    w.swing.point[i] = 0;
    let ext = w.cat.unit_ext.get(w.type_of[i] as usize).copied().unwrap_or_default();
    w.swing.recover[i] = attack_ticks(w, i, ext.attack_backswing).min((w.cooldown[i] - 1).max(0));
    w.swing.backswing[i] = w.swing.recover[i];
    if ext.missile_speed > 0 {
        w.log_launch(i, b, ext.missile_speed);
    }
    if missed(w, i) {
        w.swing_left[i] = 0;
        w.swing_target[i] = -1;
        return;
    }
    if ext.missile_speed == 0 {
        w.swing_left[i] = 0;
        land_swing(w, hook, i);
        return;
    }
    w.swing.mx[i] = w.pos_x[i];
    w.swing.my[i] = w.pos_y[i];
    w.swing.tx[i] = w.pos_x[b];
    w.swing.ty[i] = w.pos_y[b];
    w.swing_left[i] = 1;
}

pub fn tick_swing(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) {
    if w.swing.recover[i] > 0 {
        w.swing.recover[i] -= 1;
    }
    if w.swing_left[i] <= 0 {
        return;
    }
    if w.swing.point[i] > 0 {
        tick_point(w, hook, i);
    } else {
        fly_missile(w, hook, i);
    }
}

fn tick_point(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) {
    let Some(b) = swing_victim(w, i) else {
        cancel_swing(w, i);
        return;
    };
    let ordered = w.swing_target[i] & ORDERED != 0;
    let (vis, det) = hook.sees(w, i, b);
    let kept = !stunned(w, i)
        && !disarmed(w, i)
        && strike_ready(w, i, b, vis, det)
        && (ordered || w.strike_target[i] == b as i32);
    if !kept {
        cancel_swing(w, i);
        return;
    }
    w.swing.point[i] -= 1;
    w.swing_left[i] = w.swing.point[i];
    if w.swing.point[i] == 0 {
        release_swing(w, hook, i);
    }
}

fn fly_missile(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) {
    let Some(b) = swing_victim(w, i) else {
        cancel_swing(w, i);
        return;
    };
    let homing = w.cat.unit_ext.get(w.type_of[i] as usize).is_some_and(|e| e.missile_homing);
    let speed = w.cat.unit_ext.get(w.type_of[i] as usize).map_or(0, |e| e.missile_speed);
    if homing {
        if w.alive[b] == 0 {
            cancel_swing(w, i);
            return;
        }
        w.swing.tx[i] = w.pos_x[b];
        w.swing.ty[i] = w.pos_y[b];
    }
    let step = (i64::from(speed) * 1024 / TICKS_PER_SECOND as i64).max(1);
    let (x, y, tx, ty) = (w.swing.mx[i], w.swing.my[i], w.swing.tx[i], w.swing.ty[i]);
    let gap2 = dist2(x, y, tx, ty);
    let reach = if homing { step + i64::from(w.radius[b]) } else { step };
    if gap2 > reach * reach {
        let gap = isqrt(gap2).max(1);
        w.swing.mx[i] = (i64::from(x) + (i64::from(tx) - i64::from(x)) * step / gap) as i32;
        w.swing.my[i] = (i64::from(y) + (i64::from(ty) - i64::from(y)) * step / gap) as i32;
        return;
    }
    w.swing_left[i] = 0;
    let near = i64::from(w.radius[b]) + i64::from(ONE / 2);
    if homing || dist2(tx, ty, w.pos_x[b], w.pos_y[b]) <= near * near {
        land_swing(w, hook, i);
    } else {
        w.swing_target[i] = -1;
    }
}

fn land_swing(w: &mut EngineWorld, hook: &mut impl StrikeHook, i: usize) {
    let Some(b) = swing_victim(w, i) else {
        w.swing_target[i] = -1;
        return;
    };
    w.swing_target[i] = -1;
    if w.alive[i] == 0 || w.alive[b] == 0 {
        return;
    }
    let (vis, det) = hook.sees(w, i, b);
    let missile = w.cat.unit_ext.get(w.type_of[i] as usize).is_some_and(|e| e.missile_speed > 0);
    if !missile && (stunned(w, i) || disarmed(w, i) || !strike_ready(w, i, b, vis, det)) {
        return;
    }
    stamp_land(w, i, b);
    hook.strike(w, i, b);
}

pub fn interrupt_for_move(w: &mut EngineWorld, i: usize) {
    if w.swing.point[i] > 0 {
        cancel_swing(w, i);
    }
    w.swing.recover[i] = 0;
}
