use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::info;
use super::rules::{alive, map_size, position, Action, Rules};

const ARRIVE_SLACK: i64 = 32_768;

fn size_of(w: &EngineWorld, u: usize) -> i64 {
    match info::of_unit(w, u).map_or(4, |row| row.size) {
        0 => 1,
        1 => 2,
        2 => 4,
        _ => 4,
    }
}

fn arrived(w: &EngineWorld, i: usize, t: usize) -> bool {
    let (Some(ii), Some(ti)) = (info::of_unit(w, i), info::of_unit(w, t)) else { return false };
    let reach = ii.radius_q16 + ti.radius_q16 + ARRIVE_SLACK;
    let (ix, iy) = position(w, i);
    let (tx, ty) = position(w, t);
    let (dx, dy) = (ix - tx, iy - ty);
    dx * dx + dy * dy <= reach * reach
}

fn load_unit(rules: &mut Rules, w: &mut EngineWorld, t: usize, i: usize) -> Option<&'static str> {
    if t == i || !alive(w, t as i64) || !alive(w, i as i64) {
        return Some("NoTarget");
    }
    let (ti, ii) = (info::of_unit(w, t)?, info::of_unit(w, i)?);
    if ti.transport <= 0 || ii.flying || w.player[i] != w.player[t] || !arrived(w, i, t) {
        return Some("InvalidOrderTarget");
    }
    let list = rules.cargo.get(&t).cloned().unwrap_or_default();
    let used: i64 = list.iter().map(|&u| size_of(w, u)).sum();
    if used + size_of(w, i) > ti.transport {
        return Some("TransportFull");
    }
    let took = w.remove_unit(i);
    rules.record(&Command::Remove { unit: i });
    if !took {
        return Some("NoTarget");
    }
    rules.cargo.entry(t).or_default().push(i);
    None
}

fn unload_at(rules: &mut Rules, w: &mut EngineWorld, t: usize, x: i64, y: i64) -> Result<usize, &'static str> {
    if !alive(w, t as i64) {
        return Err("NoTarget");
    }
    let (map_w, map_h) = map_size(w);
    let x = x.clamp(0, map_w - 65_536);
    let y = y.clamp(0, map_h - 65_536);
    let list = rules.cargo.get(&t).cloned().unwrap_or_default();
    if !list.is_empty() && !w.grid.walkable((x >> 16) as i32, (y >> 16) as i32) {
        for &u in &list {
            if !info::of_unit(w, u).is_some_and(|row| row.flying) {
                return Err("InvalidOrderTarget");
            }
        }
    }
    for &u in &list {
        rules.emit(w, Command::Revive { unit: u, x: x as i32, y: y as i32 });
    }
    rules.cargo.insert(t, Vec::new());
    Ok(list.len())
}

pub fn on_action(rules: &mut Rules, w: &mut EngineWorld, action: &Action) {
    match action {
        Action::Load { transport, unit } => {
            load_unit(rules, w, *transport, *unit);
        }
        Action::Unload { transport, at: Some((x, y)) } => {
            let _ = unload_at(rules, w, *transport, i64::from(*x), i64::from(*y));
        }
        Action::Unload { transport, at: None } => {
            if alive(w, *transport as i64) {
                let (x, y) = position(w, *transport);
                let _ = unload_at(rules, w, *transport, x, y);
            }
        }
        _ => {}
    }
}
