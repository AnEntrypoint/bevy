use super::fixed;
use super::world::EngineWorld;

pub const TICKS_PER_SECOND: u32 = 16;

#[derive(Clone, Debug)]
pub struct AggroState {
    pub fired: Vec<Fired>,
    pub target: Vec<i32>,
    pub until: Vec<u32>,
    pub invuln_until: Vec<u32>,
    pub reduce_pct: Vec<u8>,
    pub heal: Vec<i32>,
}

impl AggroState {
    pub fn new(cap: usize) -> AggroState {
        AggroState {
            fired: Vec::new(),
            target: vec![-1; cap],
            until: vec![0; cap],
            invuln_until: vec![0; cap],
            reduce_pct: vec![0; cap],
            heal: vec![0; cap],
        }
    }
}

pub fn aggro_clear(w: &mut EngineWorld, i: usize) {
    w.aggro.target[i] = -1;
    w.aggro.until[i] = 0;
    w.aggro.invuln_until[i] = 0;
    w.aggro.reduce_pct[i] = 0;
    w.aggro.heal[i] = 0;
}

pub fn aggro_target(w: &EngineWorld, i: usize) -> i32 {
    if i < w.n && w.ticks < w.aggro.until[i] { w.aggro.target[i] } else { -1 }
}

pub fn mitigate_mech(w: &EngineWorld, j: usize, dmg: i32) -> i32 {
    if dmg <= 0 {
        return dmg;
    }
    if w.ticks < w.aggro.invuln_until.get(j).copied().unwrap_or(0) {
        return 0;
    }
    let pct = w.aggro.reduce_pct.get(j).copied().unwrap_or(0) as i64;
    if pct > 0 {
        return (dmg as i64 * (100 - pct) / 100) as i32;
    }
    dmg
}

pub fn tick_healing(w: &mut EngineWorld, i: usize) {
    let per_s = w.aggro.heal[i];
    if per_s <= 0 || w.alive[i] == 0 || w.hp[i] >= w.hp_max[i] {
        return;
    }
    let per_tick = per_s / TICKS_PER_SECOND as i32;
    w.hp[i] = w.hp[i].saturating_add(per_tick).min(w.hp_max[i]);
}

pub fn set_healing(w: &mut EngineWorld, i: usize, hp_per_s: i32) -> Result<(), &'static str> {
    if i >= w.n {
        return Err("unknown unit");
    }
    if hp_per_s < 0 {
        return Err("healing out of range");
    }
    w.aggro.heal[i] = fixed::from_int(hp_per_s);
    Ok(())
}

pub fn set_invulnerable(w: &mut EngineWorld, i: usize, ticks: u32) -> Result<(), &'static str> {
    if i >= w.n {
        return Err("unknown unit");
    }
    w.aggro.invuln_until[i] = w.ticks.wrapping_add(ticks);
    Ok(())
}

pub fn set_damage_reduction(w: &mut EngineWorld, i: usize, pct: u8) -> Result<(), &'static str> {
    if i >= w.n {
        return Err("unknown unit");
    }
    if pct > 100 {
        return Err("reduction out of range");
    }
    w.aggro.reduce_pct[i] = pct;
    Ok(())
}

pub fn set_aggro(w: &mut EngineWorld, i: usize, target: usize, hold: u32) {
    w.aggro.target[i] = target as i32;
    w.aggro.until[i] = w.ticks.saturating_add(hold);
}

pub fn set_class_override(w: &mut EngineWorld, i: usize, class: Option<u8>) -> Result<(), &'static str> {
    if i >= w.n {
        return Err("unknown unit");
    }
    w.class_override[i] = match class {
        None => -1,
        Some(c) if c <= 3 => c as i8,
        Some(_) => return Err("class out of range"),
    };
    Ok(())
}

pub fn set_hold_override(w: &mut EngineWorld, i: usize, hold: Option<bool>) -> Result<(), &'static str> {
    if i >= w.n {
        return Err("unknown unit");
    }
    w.hold_override[i] = match hold {
        None => -1,
        Some(true) => 1,
        Some(false) => 0,
    };
    Ok(())
}

pub fn class_override_of(w: &EngineWorld, i: usize) -> Option<u8> {
    match w.class_override.get(i) {
        Some(&c) if c >= 0 => Some(c as u8),
        _ => None,
    }
}

pub fn hold_override_of(w: &EngineWorld, i: usize) -> Option<bool> {
    match w.hold_override.get(i) {
        Some(&h) if h >= 0 => Some(h == 1),
        _ => None,
    }
}

pub const FIRED_CAP: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fired {
    pub unit: u32,
    pub trigger: u8,
    pub action: u8,
    pub ability: i32,
    pub slot: i32,
    pub target_kind: u8,
}
