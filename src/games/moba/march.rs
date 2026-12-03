use crate::engine::replay_commands::Command;
use crate::engine::waypoints::take_destination_requests;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;

const BUILDING_BIT: u32 = 2048;
const PLAYERS: usize = 16;

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    for (unit, player) in take_destination_requests(w) {
        if let Some((x, y)) = nearest_enemy_building(w, unit, player) {
            rules.queued.push(Command::AttackMove { unit: unit as u32, x, y });
        }
    }
}

fn nearest_enemy_building(w: &EngineWorld, unit: usize, player: u8) -> Option<(i32, i32)> {
    let (ux, uy) = (i64::from(w.pos_x[unit]), i64::from(w.pos_y[unit]));
    let mut best: Option<(i32, i32, i64)> = None;
    for k in 0..w.n {
        if k == unit || w.alive[k] == 0 || usize::from(w.player[k]) >= PLAYERS {
            continue;
        }
        if !super::targeting::hostile_pair(w, player, w.player[k]) || w.filter[k] & BUILDING_BIT == 0 {
            continue;
        }
        let (dx, dy) = (i64::from(w.pos_x[k]) - ux, i64::from(w.pos_y[k]) - uy);
        let d = dx * dx + dy * dy;
        if best.is_none_or(|(_, _, bd)| d < bd) {
            best = Some((w.pos_x[k], w.pos_y[k], d));
        }
    }
    best.map(|(x, y, _)| (x, y))
}
