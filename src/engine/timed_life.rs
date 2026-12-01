use super::fixed;
use super::status::is_illusion;
use super::world::EngineWorld;

pub const SPAWN_UNIT_PER_RANK: i32 = 1 << 30;
pub const SPAWN_RING: i32 = 1 << 29;
const RING_DIRECTIONS: [(i32, i32); 8] = [(5, 0), (4, 4), (0, 5), (-4, 4), (-5, 0), (-4, -4), (0, -5), (4, -4)];

#[derive(Clone, Debug)]
pub struct ExpiryState {
    pub expires: Vec<u32>,
    pub casting_slot: i32,
}

impl ExpiryState {
    pub fn new(cap: usize) -> ExpiryState {
        ExpiryState { expires: vec![0; cap], casting_slot: -1 }
    }
}

pub fn timed_left(w: &EngineWorld, i: usize) -> u32 {
    if i >= w.n || w.alive[i] == 0 {
        return 0;
    }
    w.expiry.expires[i].saturating_sub(w.ticks)
}

pub fn is_summoned(w: &EngineWorld, i: usize) -> bool {
    i < w.n && (w.expiry.expires[i] != 0 || is_illusion(w, i))
}

pub fn timed_spawn_group(
    w: &mut EngineWorld,
    mut spawn_for: impl FnMut(&mut EngineWorld, u8, u32, i32, i32) -> Option<usize>,
    caster: usize,
    kind: i32,
    life: i32,
    count: i32,
    spacing_milli: i32,
    x: i32,
    y: i32,
) -> usize {
    let p = w.player[caster];
    let ring = spacing_milli & SPAWN_RING != 0;
    let spacing_milli = spacing_milli & !SPAWN_RING;
    let count = count.clamp(1, if ring { 8 } else { 32 });
    let cols = (1..=count).find(|c| c * c >= count).unwrap_or(1);
    let rows = (count + cols - 1) / cols;
    let step = fixed::from_milli(spacing_milli);
    let mut summoned = 0usize;
    for k in 0..count {
        let (col, row) = (k % cols, k / cols);
        let (dx, dy) = if ring {
            let (ux, uy) = RING_DIRECTIONS[(k * 8 / count) as usize];
            ((step as i64 * ux as i64 / 5) as i32, (step as i64 * uy as i64 / 5) as i32)
        } else {
            (((2 * col - (cols - 1)) as i64 * step as i64 / 2) as i32, ((2 * row - (rows - 1)) as i64 * step as i64 / 2) as i32)
        };
        let Some(j) = spawn_for(w, p, kind as u32, x.wrapping_add(dx), y.wrapping_add(dy)) else {
            continue;
        };
        summoned += 1;
        w.expiry.expires[j] = w.ticks.saturating_add(life.max(1) as u32);
    }
    summoned
}

pub fn tick_timed_life(w: &mut EngineWorld, expire_shields: impl FnOnce(&mut EngineWorld)) {
    expire_shields(w);
    for i in 0..w.n {
        let at = w.expiry.expires[i];
        if at != 0 && w.alive[i] != 0 && w.ticks >= at {
            w.hp[i] = 0;
            w.alive[i] = 0;
        }
    }
}
