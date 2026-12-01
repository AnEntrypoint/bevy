use super::super::world::EngineWorld;
use super::credit::{KillEvent, HITTER_SLOTS};

pub fn record_death(w: &mut EngineWorld, j: usize, attacker: i32) {
    w.unit_deaths[j] = w.unit_deaths[j].saturating_add(1);
    for u in 0..w.n {
        if w.attack_order[u] == j as i32 {
            w.attack_order[u] = -1;
        }
    }
    if attacker < 0 || attacker as usize >= w.n || attacker as usize == j {
        w.killer[j] = -1;
        w.hitters.clear(j);
        return;
    }
    let k = attacker as usize;
    w.killer[j] = attacker;
    w.kill_queue.push(KillEvent {
        tick: w.ticks,
        killer: k as u32,
        killer_player: w.player[k],
        victim: j as u32,
        victim_player: w.player[j],
    });
}

pub fn hitter_slots(victim: usize) -> std::ops::Range<usize> {
    victim * HITTER_SLOTS..(victim + 1) * HITTER_SLOTS
}
