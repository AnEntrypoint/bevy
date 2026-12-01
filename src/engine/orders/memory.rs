use super::super::fixed;
use super::super::world::EngineWorld;

#[derive(Clone, Debug)]
pub struct OrderMemory {
    pub set: Vec<u8>,
    pub x: Vec<i32>,
    pub y: Vec<i32>,
}

impl OrderMemory {
    pub fn new(cap: usize) -> OrderMemory {
        OrderMemory { set: vec![0; cap], x: vec![0; cap], y: vec![0; cap] }
    }

    pub fn clear(&mut self, i: usize) {
        self.set[i] = 0;
    }
}

pub fn save_order(w: &mut EngineWorld, i: usize, x: i32, y: i32) -> bool {
    if i >= w.n {
        return false;
    }
    let m = &mut w.order_memory;
    m.set[i] = 1;
    m.x[i] = x;
    m.y[i] = y;
    true
}

pub fn saved_order(w: &EngineWorld, i: usize) -> Option<(i32, i32)> {
    (w.order_memory.set.get(i).copied() == Some(1)).then(|| (w.order_memory.x[i], w.order_memory.y[i]))
}

pub fn restore_order(
    w: &mut EngineWorld,
    i: usize,
    alive: bool,
    issue: impl FnOnce(&mut EngineWorld, usize, i32, i32),
) -> bool {
    match saved_order(w, i) {
        Some((x, y)) if alive => {
            issue(w, i, x, y);
            true
        }
        _ => false,
    }
}

pub fn within_reach(w: &EngineWorld, i: usize, x: i32, y: i32, reach_milli: i32) -> bool {
    if i >= w.n {
        return false;
    }
    let reach = fixed::from_milli(reach_milli) as i64;
    super::super::combat::strike::dist2(w.pos_x[i], w.pos_y[i], x, y) <= reach * reach
}
