use super::world::EngineWorld;
use super::facing::FULL_TURN;

#[derive(Clone, Debug)]
pub struct GroupState {
    pub member: Vec<u8>,
    pub anchor_x: Vec<i32>,
    pub anchor_y: Vec<i32>,
    pub waiting: Vec<u8>,
    pub revive_at: Vec<u32>,
    pub heading: Vec<i32>,
}

impl GroupState {
    pub fn new(cap: usize) -> GroupState {
        GroupState {
            member: vec![0; cap],
            anchor_x: vec![0; cap],
            anchor_y: vec![0; cap],
            waiting: vec![0; cap],
            revive_at: vec![0; cap],
            heading: vec![-1; cap],
        }
    }

    pub fn clear(&mut self, i: usize) {
        if let Some(v) = self.member.get_mut(i) {
            *v = 0;
            self.waiting[i] = 0;
            self.heading[i] = -1;
        }
    }
}

pub fn mark_group(w: &mut EngineWorld, i: usize) {
    let (x, y) = (w.pos_x[i], w.pos_y[i]);
    let g = &mut w.groups;
    g.member[i] = 1;
    g.anchor_x[i] = x;
    g.anchor_y[i] = y;
}

pub fn group_died(w: &mut EngineWorld, j: usize) {
    if w.groups.member[j] == 0 {
        return;
    }
    w.groups.waiting[j] = 1;
    w.groups.revive_at[j] = u32::MAX;
}

pub fn is_spawn_group_unit(w: &EngineWorld, i: usize) -> bool {
    w.groups.member.get(i).is_some_and(|&v| v != 0)
}

pub fn set_respawn(w: &mut EngineWorld, i: usize, delay_s: Option<u32>) -> Result<(), &'static str> {
    if !is_spawn_group_unit(w, i) || w.alive[i] != 0 {
        return Err("not a dead spawn-group unit");
    }
    w.groups.waiting[i] = 1;
    w.groups.revive_at[i] = match delay_s {
        Some(s) => w.ticks.saturating_add(s.saturating_mul(super::aggro::TICKS_PER_SECOND)),
        None => u32::MAX,
    };
    Ok(())
}

pub fn set_respawn_kind(w: &mut EngineWorld, i: usize, kind: u32) -> Result<(), &'static str> {
    if !is_spawn_group_unit(w, i) || w.alive[i] != 0 {
        return Err("not a dead spawn-group unit");
    }
    if kind as usize >= w.cat.units.len() {
        return Err("unknown unit kind");
    }
    w.type_of[i] = kind as i32;
    Ok(())
}

pub fn set_respawn_heading(w: &mut EngineWorld, i: usize, heading: Option<i32>) -> Result<(), &'static str> {
    if !is_spawn_group_unit(w, i) {
        return Err("not a spawn-group unit");
    }
    w.groups.heading[i] = heading.map_or(-1, |h| h.rem_euclid(FULL_TURN));
    Ok(())
}

pub fn set_group_home(w: &mut EngineWorld, i: usize, x: i32, y: i32) -> Result<(), &'static str> {
    if !is_spawn_group_unit(w, i) {
        return Err("not a spawn-group unit");
    }
    w.groups.anchor_x[i] = x;
    w.groups.anchor_y[i] = y;
    Ok(())
}

pub fn tick_groups(w: &mut EngineWorld, mut spawn_at: impl FnMut(&mut EngineWorld, usize, u32, u8, i32, i32) -> bool) {
    for i in 0..w.n {
        if w.groups.member[i] == 0 || w.groups.waiting[i] == 0 || w.ticks < w.groups.revive_at[i] || w.alive[i] != 0 {
            continue;
        }
        let kind = w.type_of[i];
        if kind < 0 {
            continue;
        }
        let (player, x, y) = (w.player[i], w.groups.anchor_x[i], w.groups.anchor_y[i]);
        let facing = w.groups.heading[i];
        if spawn_at(w, i, kind as u32, player, x, y) {
            w.groups.member[i] = 1;
            w.groups.waiting[i] = 0;
            w.groups.heading[i] = facing;
            if facing >= 0 {
                w.heading[i] = facing;
            }
        }
    }
}
