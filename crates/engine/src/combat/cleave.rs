use super::super::data::types::Unit;
use super::super::fixed;
use super::super::movement::isqrt;
use super::super::spell::{S_CLEAVE, S_CLEAVE_RADIUS, S_CLEAVE_W0, S_CLEAVE_W1};
use super::super::status::stat;
use super::super::world::EngineWorld;
use super::damage::armour_scaled;
use super::targeting::hostile;

pub const AOE_CAP: usize = 2048;

pub fn cleave(
    w: &mut EngineWorld,
    attacker: usize,
    victim: usize,
    raw: i32,
    collect: impl Fn(&EngineWorld, i32, i32, i32, &mut [u32]) -> usize,
    mut inflict: impl FnMut(&mut EngineWorld, usize, i32, i32),
) {
    let pct = stat(w, attacker, S_CLEAVE);
    let reach = stat(w, attacker, S_CLEAVE_RADIUS);
    if pct <= 0 || reach <= 0 {
        return;
    }
    let w0 = stat(w, attacker, S_CLEAVE_W0) as i128;
    let w1 = stat(w, attacker, S_CLEAVE_W1).max(stat(w, attacker, S_CLEAVE_W0)) as i128;
    let p = w.player[attacker];
    let (dx, dy) = ((w.pos_x[victim] - w.pos_x[attacker]) as i128, (w.pos_y[victim] - w.pos_y[attacker]) as i128);
    let len = isqrt((dx * dx + dy * dy) as i64).max(1) as i128;
    let reach_q = fixed::from_milli(reach) as i128;
    let mut found = vec![0u32; AOE_CAP];
    let n = collect(w, w.pos_x[attacker], w.pos_y[attacker], fixed::from_milli(reach), &mut found);
    for &u in &found[..n] {
        let j = u as usize;
        if j == victim || j == attacker || w.alive[j] == 0 || !hostile(w, p, w.player[j]) {
            continue;
        }
        let (wx, wy) = ((w.pos_x[j] - w.pos_x[attacker]) as i128, (w.pos_y[j] - w.pos_y[attacker]) as i128);
        let along = (wx * dx + wy * dy) / len;
        let across = (wx * dy - wy * dx).abs() / len;
        let width_milli = w0 + (w1 - w0) * along.max(0) / reach_q.max(1);
        let half = width_milli * fixed::ONE as i128 / 2000;
        if along < 0 || along > reach_q || across > half {
            continue;
        }
        let part = (raw as i64 * pct as i64 / 100) as i32;
        let dmg = armour_scaled(part, w.armour_scale[j]);
        inflict(w, j, dmg, attacker as i32);
    }
}

pub fn hit_counts(w: &mut EngineWorld, attacker: usize, victim: usize) -> bool {
    w.spell.hits_made[attacker] += 1;
    if w.alive[victim] != 0 {
        w.spell.hits_taken[victim] += 1;
        return true;
    }
    false
}

pub fn unit_of(w: &EngineWorld, i: usize) -> Option<Unit> {
    w.cat.units.get(w.type_of[i] as usize).copied()
}
