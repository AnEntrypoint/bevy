use super::world::EngineWorld;

#[derive(Clone, Debug)]
pub struct ChaseState {
    pub target: Vec<i32>,
    pub ret_kind: Vec<u8>,
    pub ret_x: Vec<i32>,
    pub ret_y: Vec<i32>,
}

impl ChaseState {
    pub fn new(cap: usize) -> ChaseState {
        ChaseState { target: vec![-1; cap], ret_kind: vec![0; cap], ret_x: vec![0; cap], ret_y: vec![0; cap] }
    }
}

pub fn chase_clear(w: &mut EngineWorld, i: usize) {
    w.chase.target[i] = -1;
}

pub fn chasing(w: &EngineWorld, i: usize) -> bool {
    w.chase.target[i] >= 0
}

pub fn chase_get(w: &EngineWorld, i: usize) -> (i32, u8, i32, i32) {
    (w.chase.target[i], w.chase.ret_kind[i], w.chase.ret_x[i], w.chase.ret_y[i])
}

pub fn chase_set(w: &mut EngineWorld, i: usize, target: i32, kind: u8, x: i32, y: i32) {
    w.chase.target[i] = target;
    w.chase.ret_kind[i] = kind;
    w.chase.ret_x[i] = x;
    w.chase.ret_y[i] = y;
}
