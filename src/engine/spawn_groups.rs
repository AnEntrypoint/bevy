use super::aggro::TICKS_PER_SECOND;
use super::facing::FULL_TURN;
use super::world::EngineWorld;

fn is_alive(w: &EngineWorld, i: usize) -> bool {
    i < w.n && w.alive[i] != 0
}

pub(crate) fn mark_group(w: &mut EngineWorld, i: usize) {
    let (x, y) = (w.pos_x[i], w.pos_y[i]);
    let groups = &mut w.groups;
    groups.member[i] = 1;
    groups.anchor_x[i] = x;
    groups.anchor_y[i] = y;
}

pub(crate) fn group_died(w: &mut EngineWorld, j: usize) {
    if w.groups.member[j] == 0 {
        return;
    }
    w.groups.waiting[j] = 1;
    w.groups.revive_at[j] = u32::MAX;
}

pub(crate) fn tick_groups(w: &mut EngineWorld) {
    for i in 0..w.n {
        if w.groups.member[i] == 0 || w.groups.waiting[i] == 0 || w.ticks < w.groups.revive_at[i] || is_alive(w, i) {
            continue;
        }
        let kind = w.type_of[i];
        if kind < 0 {
            continue;
        }
        let (player, x, y) = (w.player[i], w.groups.anchor_x[i], w.groups.anchor_y[i]);
        let facing = w.groups.heading[i];
        if w.spawn_at(i, kind as u32, player, x, y) {
            w.groups.member[i] = 1;
            w.groups.waiting[i] = 0;
            w.groups.heading[i] = facing;
            if facing >= 0 {
                w.set_heading(i, facing);
            }
        }
    }
}

pub fn is_spawn_group_unit(w: &EngineWorld, i: usize) -> bool {
    w.groups.member.get(i).is_some_and(|&v| v != 0)
}

pub fn set_respawn(w: &mut EngineWorld, i: usize, delay_s: Option<u32>) -> Result<(), &'static str> {
    if w.is_attributed(i) {
        return w.set_attributed_respawn(i, delay_s);
    }
    if !is_spawn_group_unit(w, i) || is_alive(w, i) {
        return Err("not a dead spawn-group unit");
    }
    w.groups.waiting[i] = 1;
    w.groups.revive_at[i] = match delay_s {
        Some(s) => w.ticks.saturating_add(s.saturating_mul(TICKS_PER_SECOND)),
        None => u32::MAX,
    };
    Ok(())
}

pub fn set_respawn_kind(w: &mut EngineWorld, i: usize, kind: u32) -> Result<(), &'static str> {
    if !is_spawn_group_unit(w, i) || is_alive(w, i) {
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

pub fn join_spawn_group(w: &mut EngineWorld, i: usize) -> Result<(), &'static str> {
    if !is_alive(w, i) {
        return Err("not a live unit");
    }
    mark_group(w, i);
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
