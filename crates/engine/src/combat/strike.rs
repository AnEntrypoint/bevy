use super::super::fixed::{self, ONE};
use super::super::world::EngineWorld;
use super::targeting::{can_target, denies};
use super::super::movement::isqrt;

pub fn dist2(ax: i32, ay: i32, bx: i32, by: i32) -> i64 {
    let dx = ax.wrapping_sub(bx) as i64;
    let dy = ay.wrapping_sub(by) as i64;
    dx * dx + dy * dy
}

pub fn is_structure(w: &EngineWorld, i: usize) -> bool {
    w.filter[i] & super::super::data::types::FILTER_STRUCTURE != 0
}

pub fn strike_measure(w: &EngineWorld, i: usize, target: usize) -> ((i32, i32), i64) {
    let (tx, ty) = (w.pos_x[target], w.pos_y[target]);
    let (ux, uy) = (w.pos_x[i], w.pos_y[i]);
    if !is_structure(w, target) {
        return ((tx, ty), dist2(ux, uy, tx, ty));
    }
    let radius = w.radius[target];
    let limit = (radius + ONE) as i64;
    let span = fixed::round(radius) + 3;
    let (gw, gh) = (w.grid.w as i32, w.grid.h as i32);
    let (cx, cy) = (fixed::to_int(tx), fixed::to_int(ty));
    let mut edge: Option<((i32, i32), i64)> = None;
    for oy in -span..=span {
        for ox in -span..=span {
            let (nx, ny) = (cx + ox, cy + oy);
            if nx < 0 || ny < 0 || nx >= gw || ny >= gh || w.grid.walkable(nx, ny) {
                continue;
            }
            let (x0, y0) = (nx * ONE, ny * ONE);
            if dist2(x0 + ONE / 2, y0 + ONE / 2, tx, ty) > limit * limit {
                continue;
            }
            let p = (ux.clamp(x0, x0 + ONE), uy.clamp(y0, y0 + ONE));
            let d2 = dist2(ux, uy, p.0, p.1);
            if edge.map_or(true, |(_, best)| d2 < best) {
                edge = Some((p, d2));
            }
        }
    }
    if let Some(hit) = edge {
        return hit;
    }
    let d = isqrt(dist2(ux, uy, tx, ty));
    let r = radius as i64;
    if d <= r {
        return ((ux, uy), 0);
    }
    let ax = tx as i64 + (ux as i64 - tx as i64) * r / d;
    let ay = ty as i64 + (uy as i64 - ty as i64) * r / d;
    let anchor = (ax as i32, ay as i32);
    (anchor, dist2(ux, uy, anchor.0, anchor.1))
}

pub fn strike_ready(w: &EngineWorld, i: usize, j: usize, visible: bool, detected: bool) -> bool {
    let reach = (w.range_sq[i] as i64) << fixed::SHIFT;
    w.damage[i] > 0 && (can_target(w, i, j, visible, detected) || denies(w, i, j)) && strike_measure(w, i, j).1 <= reach
}

pub fn stamp_launch(w: &mut EngineWorld, i: usize, b: usize, point: i32) {
    let now = w.ticks as i32;
    let stamp = &mut w.strike_stamp[i];
    if stamp.target == b as i32 && stamp.reach >= 0 && stamp.launch < 0 {
        stamp.launch = now;
        stamp.point = point;
    }
}

pub fn stamp_land(w: &mut EngineWorld, i: usize, b: usize) {
    let now = w.ticks as i32;
    let stamp = &mut w.strike_stamp[i];
    if stamp.target == b as i32 && stamp.launch >= 0 && stamp.land < 0 {
        stamp.land = now;
    }
}

pub fn strike_stop(w: &EngineWorld, i: usize, target: usize) -> (i32, i32) {
    let (anchor, d2) = strike_measure(w, i, target);
    let d = isqrt(d2).max(1);
    let r = w.range_q[i] as i64 * 3 / 4;
    let dx = w.pos_x[i] as i64 - anchor.0 as i64;
    let dy = w.pos_y[i] as i64 - anchor.1 as i64;
    ((anchor.0 as i64 + dx * r / d) as i32, (anchor.1 as i64 + dy * r / d) as i32)
}
