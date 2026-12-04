use super::data::reader::LoadError;
use super::fixed;
use super::grid::BLOCKED;

pub const MAX_WAYPOINTS: usize = 64;
pub const MAX_ROUTE_ID: u16 = 3;
pub const CELL_MILLI: usize = 1000;
const ROUT_RECORD: usize = 8 + MAX_WAYPOINTS * 8;
const MAX_PLAYERS: usize = 16;

#[derive(Clone, Debug, Default)]
pub struct Route {
    pub player: u16,
    pub id: u16,
    pub points: Vec<(i32, i32)>,
}

pub fn parse_waypoints(
    bytes: &[u8],
    (off, count): (usize, usize),
    w: usize,
    h: usize,
    flags: &[u8],
) -> Result<Vec<Route>, LoadError> {
    let mut out: Vec<Route> = Vec::with_capacity(count);
    for n in 0..count {
        let at = off + n * ROUT_RECORD;
        let rec = bytes.get(at..at + ROUT_RECORD).ok_or(LoadError::Truncated("ROUT record"))?;
        let u16_at = |k: usize| u16::from_le_bytes([rec[k], rec[k + 1]]);
        let u32_at = |k: usize| u32::from_le_bytes([rec[k], rec[k + 1], rec[k + 2], rec[k + 3]]);
        let (player, id, points) = (u16_at(0), u16_at(2), u16_at(4) as usize);
        if player as usize >= MAX_PLAYERS || id == 0 || id > MAX_ROUTE_ID || points == 0 || points > MAX_WAYPOINTS {
            return Err(LoadError::Range("route player, id or point count"));
        }
        if out.iter().any(|r| r.player == player && r.id == id) {
            return Err(LoadError::Range("route repeats a player and id"));
        }
        let mut list = Vec::with_capacity(points);
        for k in 0..MAX_WAYPOINTS {
            let (x, y) = (u32_at(8 + k * 8) as usize, u32_at(12 + k * 8) as usize);
            if k >= points {
                if x != 0 || y != 0 {
                    return Err(LoadError::Range("route unused point is not zero"));
                }
                continue;
            }
            let (cx, cy) = (x / CELL_MILLI, y / CELL_MILLI);
            if cx >= w || cy >= h || flags[cy * w + cx] & BLOCKED != 0 {
                return Err(LoadError::Range("route point off the grid or on a blocked cell"));
            }
            list.push((x as i32, y as i32));
        }
        out.push(Route { player, id, points: list });
    }
    Ok(out)
}

pub fn find_route(routes: &[Route], player: u8, id: u8) -> Option<&Route> {
    routes.iter().find(|r| r.player == player as u16 && r.id == id as u16)
}

pub fn waypoint_at(routes: &[Route], player: u8, id: u8, step: usize) -> Option<(i32, i32, bool)> {
    let route = find_route(routes, player, id)?;
    let (x, y) = *route.points.get(step)?;
    Some((fixed::from_milli(x), fixed::from_milli(y), step + 1 == route.points.len()))
}

pub fn route_len(routes: &[Route], player: u8, id: u8) -> usize {
    find_route(routes, player, id).map_or(0, |r| r.points.len())
}

pub fn route_point(routes: &[Route], player: u8, id: u8, step: usize) -> (i32, i32) {
    waypoint_at(routes, player, id, step).map_or((0, 0), |(x, y, _)| (x, y))
}

use super::combat::strike::dist2;
use super::orders::dispatch::{issue_order_kind, OrderEffects};
use super::orders::ORDER_ATTACK_MOVE;
use super::world::EngineWorld;

pub const REQUEST_CAP: usize = 1024;

pub fn waypoint_clear(w: &mut EngineWorld, i: usize) {
    w.dest_id[i] = 0;
    w.dest_step[i] = 0;
}

pub fn request_destination(w: &mut EngineWorld, i: usize, player: u8) {
    if w.dest_requests.len() < REQUEST_CAP {
        w.dest_requests.push((i as u32, player));
    }
}

pub fn take_destination_requests(w: &mut EngineWorld) -> Vec<(usize, u8)> {
    std::mem::take(&mut w.dest_requests).into_iter().map(|(u, p)| (u as usize, p)).collect()
}

pub fn walk_waypoint(w: &mut EngineWorld, fx: &mut impl OrderEffects, i: usize) {
    let id = w.dest_id[i];
    if id == 0 {
        return;
    }
    let step = w.dest_step[i] as usize;
    let player = w.player[i];
    let Some((x, y, last)) = waypoint_at(&w.cat.routes, player, id, step) else {
        waypoint_clear(w, i);
        return;
    };
    if w.order_kind[i] != ORDER_ATTACK_MOVE || w.tgt_x[i] != x || w.tgt_y[i] != y {
        waypoint_clear(w, i);
        return;
    }
    let reach = fixed_from_milli(w.attributed.rules.waypoint_reach_milli) as i64;
    if dist2(w.pos_x[i], w.pos_y[i], x, y) > reach * reach {
        return;
    }
    if last {
        waypoint_clear(w, i);
        request_destination(w, i, player);
        return;
    }
    if let Some((nx, ny, _)) = waypoint_at(&w.cat.routes, player, id, step + 1) {
        if issue_order_kind(w, fx, i, ORDER_ATTACK_MOVE, nx, ny).map_err(|r| w.reject(r)).is_ok() {
            w.dest_step[i] = (step + 1) as u8;
        }
    }
}

fn fixed_from_milli(m: i32) -> i32 {
    super::fixed::from_milli(m)
}
