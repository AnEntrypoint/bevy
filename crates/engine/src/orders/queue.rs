use super::super::world::EngineWorld;
use super::{ORDER_ATTACK_MOVE, ORDER_FOLLOW, ORDER_MOVE, ORDER_STOP};
use super::super::combat::strike::dist2;
use super::super::fixed;
use super::super::refusal::Refusal;

pub const QUEUE_MAX: usize = 8;
pub const QUEUE_ATTACK: u8 = 0xFF;
pub const ARRIVE_REACH_MILLI: i32 = 32_768;


#[derive(Clone, Debug)]
pub struct OrderQueue {
    pub len: Vec<u8>,
    pub kind: Vec<u8>,
    pub x: Vec<i32>,
    pub y: Vec<i32>,
    pub target: Vec<i32>,
}

impl OrderQueue {
    pub fn new(cap: usize) -> OrderQueue {
        let slots = cap * QUEUE_MAX;
        OrderQueue { len: vec![0; cap], kind: vec![0; slots], x: vec![0; slots], y: vec![0; slots], target: vec![-1; slots] }
    }

    fn reset_slot(&mut self, s: usize) {
        self.kind[s] = 0;
        self.x[s] = 0;
        self.y[s] = 0;
        self.target[s] = -1;
    }

    pub fn clear(&mut self, i: usize) {
        let base = i * QUEUE_MAX;
        for s in base..base + usize::from(self.len[i]) {
            self.reset_slot(s);
        }
        self.len[i] = 0;
    }

    fn push(&mut self, i: usize, kind: u8, x: i32, y: i32, target: i32) {
        let s = i * QUEUE_MAX + usize::from(self.len[i]);
        self.kind[s] = kind;
        self.x[s] = x;
        self.y[s] = y;
        self.target[s] = target;
        self.len[i] += 1;
    }

    pub fn forget_target(&mut self, i: usize, unit: i32) {
        let queued = self.queued(i);
        if queued.iter().all(|&(_, _, _, target)| target != unit) {
            return;
        }
        self.clear(i);
        for (kind, x, y, target) in queued.into_iter().filter(|&(_, _, _, target)| target != unit) {
            self.push(i, kind, x, y, target);
        }
    }

    fn pop(&mut self, i: usize) -> (u8, i32, i32, i32) {
        let base = i * QUEUE_MAX;
        let end = base + usize::from(self.len[i]);
        let head = (self.kind[base], self.x[base], self.y[base], self.target[base]);
        self.kind.copy_within(base + 1..end, base);
        self.x.copy_within(base + 1..end, base);
        self.y.copy_within(base + 1..end, base);
        self.target.copy_within(base + 1..end, base);
        self.reset_slot(end - 1);
        self.len[i] -= 1;
        head
    }

    pub fn queued(&self, i: usize) -> Vec<(u8, i32, i32, i32)> {
        let base = i * QUEUE_MAX;
        (base..base + usize::from(self.len[i]))
            .map(|s| (self.kind[s], self.x[s], self.y[s], self.target[s]))
            .collect()
    }
}

pub fn queue_order(w: &mut EngineWorld, i: usize, kind: u8, x: i32, y: i32, target: i32) -> Result<(), Refusal> {
    if i >= w.n || w.alive[i] == 0 {
        return Err(Refusal::NoTarget);
    }
    match kind {
        ORDER_MOVE | ORDER_ATTACK_MOVE => {}
        QUEUE_ATTACK if target < 0 || target as usize >= w.n => return Err(Refusal::InvalidOrderTarget),
        QUEUE_ATTACK => {}
        _ => return Err(Refusal::InvalidOrderKind),
    }
    if usize::from(w.order_queue.len[i]) >= QUEUE_MAX {
        return Err(Refusal::NoSlot);
    }
    if kind == QUEUE_ATTACK {
        w.order_queue.push(i, kind, 0, 0, target);
    } else {
        w.order_queue.push(i, kind, x, y, -1);
    }
    Ok(())
}

pub fn queue_clear(w: &mut EngineWorld, i: usize) -> bool {
    let known = i < w.n;
    if known {
        w.order_queue.clear(i);
    }
    known
}

pub fn queue_len(w: &EngineWorld, i: usize) -> usize {
    w.order_queue.len.get(i).map_or(0, |&n| usize::from(n))
}

pub fn within_reach(w: &EngineWorld, i: usize, x: i32, y: i32, reach_milli: i32) -> bool {
    let reach = fixed::from_milli(reach_milli) as i64;
    dist2(w.pos_x[i], w.pos_y[i], x, y) <= reach * reach
}

pub fn advance_order_queue(
    w: &mut EngineWorld,
    mut issue: impl FnMut(&mut EngineWorld, usize, u8, i32, i32) -> bool,
    mut attack: impl FnMut(&mut EngineWorld, usize, usize) -> bool,
) {
    for i in 0..w.n {
        if w.order_queue.len[i] == 0 {
            continue;
        }
        if w.alive[i] == 0 {
            w.order_queue.clear(i);
            continue;
        }
        if w.order_kind[i] == ORDER_FOLLOW {
            continue;
        }
        let attack_order = w.attack_order[i];
        let waits_on_attack_target = attack_order >= 0 && (attack_order as usize) < w.n && w.alive[attack_order as usize] != 0;
        if waits_on_attack_target {
            continue;
        }
        let idle = w.order_kind[i] == ORDER_STOP || within_reach(w, i, w.tgt_x[i], w.tgt_y[i], ARRIVE_REACH_MILLI);
        if !idle {
            continue;
        }
        let (kind, x, y, target) = w.order_queue.pop(i);
        if kind == QUEUE_ATTACK {
            attack(w, i, target as usize);
        } else {
            issue(w, i, kind, x, y);
        }
    }
}
