use super::astar;
use super::combat::strike::dist2;
use super::fixed::{self, ONE, SHIFT};
use super::status;
use super::world::{EngineWorld, ORDER_ATTACK_MOVE, ORDER_MOVE, ORDER_STOP};

pub fn isqrt(n: i64) -> i64 {
    let mut x = n;
    let mut r = 0i64;
    let mut bit = 1i64 << 62;
    while bit > x {
        bit >>= 2;
    }
    while bit != 0 {
        if x >= r + bit {
            x -= r + bit;
            r = (r >> 1) + bit;
        } else {
            r >>= 1;
        }
        bit >>= 2;
    }
    r
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    CellFull,
}

fn cell(v: i32) -> i32 {
    fixed::to_int(v)
}

impl EngineWorld {
    fn in_grid(&self, cx: i32, cy: i32) -> bool {
        cx >= 0 && cy >= 0 && cx < self.grid.w as i32 && cy < self.grid.h as i32
    }

    fn near_cells(&self, i: usize, x: i32, y: i32) -> impl Iterator<Item = usize> + '_ {
        let (cx, cy) = (cell(x), cell(y));
        (0..self.n).filter(move |&j| {
            let (jx, jy) = (cell(self.pos_x[j]), cell(self.pos_y[j]));
            let _ = i;
            (jx - cx).abs() <= 1 && (jy - cy).abs() <= 1
        })
    }

    pub fn cell_has_room(&self, x: i32, y: i32) -> bool {
        let limit = self.cat.limit as usize;
        if limit == 0 {
            return true;
        }
        let (cx, cy) = (cell(x), cell(y));
        let held = (0..self.n).filter(|&j| self.alive[j] != 0 && cell(self.pos_x[j]) == cx && cell(self.pos_y[j]) == cy).count();
        held < limit
    }

    pub fn friendly_footprint_at(&self, i: usize, x: i32, y: i32) -> bool {
        let (gw, gh) = (self.grid.w as i32, self.grid.h as i32);
        let (cx, cy) = (fixed::to_int(x), fixed::to_int(y));
        for oy in -1..=1i32 {
            for ox in -1..=1i32 {
                let (nx, ny) = (cx + ox, cy + oy);
                if nx < 0 || ny < 0 || nx >= gw || ny >= gh {
                    continue;
                }
                let cell = (ny * gw + nx) as usize;
                for j in super::buckets::bucket_members(self, cell) {
                    if j == i || self.alive[j] == 0 || self.flying[j] != self.flying[i] || self.player[j] != self.player[i] {
                        continue;
                    }
                    let sx = x.wrapping_sub(self.pos_x[j]) as i64;
                    let sy = y.wrapping_sub(self.pos_y[j]) as i64;
                    let min_d = self.radius[i].wrapping_add(self.radius[j]) as i64;
                    if sx * sx + sy * sy < min_d * min_d {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn separation(&self, i: usize) -> (i32, i32) {
        let (gw, gh) = (self.grid.w as i32, self.grid.h as i32);
        let cx = fixed::to_int(self.pos_x[i]);
        let cy = fixed::to_int(self.pos_y[i]);
        let mut vx = 0i32;
        let mut vy = 0i32;
        for oy in -1..=1i32 {
            for ox in -1..=1i32 {
                let nx = cx + ox;
                let ny = cy + oy;
                if nx < 0 || ny < 0 || nx >= gw || ny >= gh {
                    continue;
                }
                let cell = (ny * gw + nx) as usize;
                for j in super::buckets::bucket_members(self, cell) {
                    if j == i || self.alive[j] == 0 || self.flying[j] != self.flying[i] {
                        continue;
                    }
                    let mut sx = self.pos_x[i].wrapping_sub(self.pos_x[j]);
                    let sy = self.pos_y[i].wrapping_sub(self.pos_y[j]);
                    if sx == 0 && sy == 0 {
                        sx = if i < j { -1 } else { 1 };
                    }
                    let sd2 = sx as i64 * sx as i64 + sy as i64 * sy as i64;
                    let min_d = self.radius[i].wrapping_add(self.radius[j]) as i64;
                    let md2 = min_d * min_d;
                    if sd2 < md2 {
                        let d = (fixed::sqrt((sd2 >> fixed::SHIFT) as i32) as i64).max(1);
                        let half = (min_d - d) / 8;
                        vx = vx.wrapping_add((sx as i64 * half / d) as i32);
                        vy = vy.wrapping_add((sy as i64 * half / d) as i32);
                    }
                }
            }
        }
        (vx, vy)
    }

    pub fn separate(&mut self, i: usize) {
        if status::rooted(self, i) {
            self.vel_x[i] = 0;
            self.vel_y[i] = 0;
            return;
        }
        let (vx, vy) = self.separation(i);
        self.vel_x[i] = vx;
        self.vel_y[i] = vy;
        if self.integrate(i).is_err() {
            self.refuse(super::refusal::Refusal::CellFull);
        }
    }

    pub fn steer(&mut self, i: usize, speed: i32, hand_destination: bool, field_dir: Option<(i32, i32)>) {
        let dx = self.tgt_x[i].wrapping_sub(self.pos_x[i]);
        let dy = self.tgt_y[i].wrapping_sub(self.pos_y[i]);
        let cx = cell(self.pos_x[i]);
        let cy = cell(self.pos_y[i]);
        let mut vx = 0i32;
        let mut vy = 0i32;
        let mut routed = false;
        let remaining2 = dx as i64 * dx as i64 + dy as i64 * dy as i64;
        let hand_attack_move = self.order_kind[i] == ORDER_ATTACK_MOVE && hand_destination;
        let use_field = self.cur_field.is_some() && !(hand_attack_move && remaining2 <= speed as i64 * speed as i64);
        if use_field {
            if let Some((fx, fy)) = field_dir {
                vx = fixed::mul(fx, speed);
                vy = fixed::mul(fy, speed);
                routed = true;
            }
        }
        if !routed {
            let d2 = dx as i64 * dx as i64 + dy as i64 * dy as i64;
            if d2 > (ONE as i64 * ONE as i64) / 64 {
                let dist = isqrt(d2);
                let (tx, ty) = (self.tgt_x[i], self.tgt_y[i]);
                let snap_clear = (self.flying[i] != 0 || (self.grid.walkable(cell(tx), cy) && self.grid.walkable(cx, cell(ty))))
                    && !self.friendly_footprint_at(i, tx, ty);
                if dist > 0 && dist <= speed as i64 {
                    if snap_clear && self.order_kind[i] != ORDER_STOP {
                        vx = dx;
                        vy = dy;
                    } else {
                        self.tgt_x[i] = self.pos_x[i];
                        self.tgt_y[i] = self.pos_y[i];
                        if self.order_kind[i] == ORDER_MOVE && self.attack_order[i] < 0 {
                            self.order_kind[i] = ORDER_STOP;
                        }
                    }
                } else if dist > 0 {
                    vx = ((dx as i64 * speed as i64) / dist) as i32;
                    vy = ((dy as i64 * speed as i64) / dist) as i32;
                }
            }
        }
        if self.blocked[i] != 0 {
            let (mid_x, mid_y) = (fixed::from_int(cx) + fixed::HALF, fixed::from_int(cy) + fixed::HALF);
            vx = vx.wrapping_add(mid_x.wrapping_sub(self.pos_x[i]));
            vy = vy.wrapping_add(mid_y.wrapping_sub(self.pos_y[i]));
        }
        let (sx, sy) = self.separation(i);
        vx = vx.wrapping_add(sx);
        vy = vy.wrapping_add(sy);
        let vmag2 = vx as i64 * vx as i64 + vy as i64 * vy as i64;
        let sp = speed as i64;
        if vmag2 > sp * sp {
            let mut denom = fixed::sqrt((vmag2 >> SHIFT) as i32) as i64;
            if denom <= 0 {
                denom = 1;
            }
            let scale = (sp * ONE as i64 / denom) as i32;
            vx = ((vx as i64 * scale as i64) >> SHIFT) as i32;
            vy = ((vy as i64 * scale as i64) >> SHIFT) as i32;
        }
        self.vel_x[i] = vx;
        self.vel_y[i] = vy;
    }

    fn blocked_gap2(&self, x: i32, y: i32, radius: i32) -> i64 {
        let reach = fixed::round(radius) + 1;
        let (cx, cy) = (cell(x), cell(y));
        let mut best = i64::MAX;
        for oy in -reach..=reach {
            for ox in -reach..=reach {
                let (nx, ny) = (cx + ox, cy + oy);
                if self.grid.walkable(nx, ny) {
                    continue;
                }
                let (x0, y0) = (nx.wrapping_mul(ONE), ny.wrapping_mul(ONE));
                best = best.min(dist2(x, y, x.clamp(x0, x0 + ONE), y.clamp(y0, y0 + ONE)));
            }
        }
        best
    }

    pub fn clearance_kept(&self, radius: i32, from_x: i32, from_y: i32, to_x: i32, to_y: i32) -> bool {
        if radius <= 0 {
            return true;
        }
        let need = i64::from(radius) * i64::from(radius);
        let after = self.blocked_gap2(to_x, to_y, radius);
        after >= need || after >= self.blocked_gap2(from_x, from_y, radius)
    }

    pub fn integrate(&mut self, i: usize) -> Result<(), Refused> {
        if status::rooted(self, i) {
            self.vel_x[i] = 0;
            self.vel_y[i] = 0;
            return Ok(());
        }
        let mut nx = self.pos_x[i].wrapping_add(self.vel_x[i]);
        let mut ny = self.pos_y[i].wrapping_add(self.vel_y[i]);
        let max_x = fixed::from_int(self.grid.w as i32 - 1);
        let max_y = fixed::from_int(self.grid.h as i32 - 1);
        nx = nx.clamp(0, max_x);
        ny = ny.clamp(0, max_y);
        if self.flying[i] != 0 {
            self.pos_x[i] = nx;
            self.pos_y[i] = ny;
            self.blocked[i] = 0;
            return Ok(());
        }
        let mut refused = false;
        let (ox, oy) = (self.pos_x[i], self.pos_y[i]);
        let radius = self.radius[i];
        if self.grid.walkable(cell(nx), cell(self.pos_y[i])) && self.clearance_kept(radius, ox, oy, nx, self.pos_y[i]) {
            self.pos_x[i] = nx;
        } else {
            self.vel_x[i] = 0;
            refused = true;
        }
        if self.grid.walkable(cell(self.pos_x[i]), cell(ny)) && self.clearance_kept(radius, self.pos_x[i], oy, self.pos_x[i], ny) {
            self.pos_y[i] = ny;
        } else {
            self.vel_y[i] = 0;
            refused = true;
        }
        let entered = (cell(self.pos_x[i]), cell(self.pos_y[i]));
        let mut full = false;
        if entered != (cell(ox), cell(oy)) && !self.cell_has_room(self.pos_x[i], self.pos_y[i]) {
            self.pos_x[i] = ox;
            self.pos_y[i] = oy;
            self.vel_x[i] = 0;
            self.vel_y[i] = 0;
            full = true;
            refused = true;
        }
        self.blocked[i] = u8::from(refused);
        if full { Err(Refused::CellFull) } else { Ok(()) }
    }

    pub fn needs_route(&self, i: usize, x: i32, y: i32) -> bool {
        self.flying[i] == 0 && !astar::line_clear(&self.grid, (cell(self.pos_x[i]), cell(self.pos_y[i])), (cell(x), cell(y)))
    }

    pub fn route_slot(&mut self, i: usize) -> usize {
        let gx = fixed::round(self.tgt_x[i]);
        let gy = fixed::round(self.tgt_y[i]);
        let owner = i32::from(self.player[i]);
        self.paths.request(&self.grid, owner, gx, gy)
    }

    pub fn route_for(&mut self, i: usize) -> Option<usize> {
        self.cur_field = None;
        if self.flying[i] != 0 {
            return None;
        }
        if self.routed[i] != 0 {
            let dx = self.tgt_x[i].wrapping_sub(self.pos_x[i]) as i64;
            let dy = self.tgt_y[i].wrapping_sub(self.pos_y[i]) as i64;
            if dx * dx + dy * dy < (ONE as i64) * (ONE as i64) {
                self.routed[i] = 0;
            } else {
                let slot = self.route_slot(i);
                if self.paths.field(slot).unreachable_from(cell(self.pos_x[i]), cell(self.pos_y[i])) {
                    self.routed[i] = 0;
                    if self.order_kind[i] == ORDER_MOVE && self.attack_order[i] < 0 {
                        self.order_kind[i] = ORDER_STOP;
                    }
                    return None;
                }
                let wanted = (fixed::round(self.tgt_x[i]), fixed::round(self.tgt_y[i]));
                let served_elsewhere = (self.paths.want_x[slot], self.paths.want_y[slot]) != wanted;
                if served_elsewhere && self.blocked[i] == 0 && !self.needs_route(i, self.tgt_x[i], self.tgt_y[i]) {
                    self.routed[i] = 0;
                } else {
                    self.cur_field = Some(slot);
                }
            }
        } else if self.blocked[i] != 0 {
            self.routed[i] = 1;
            let slot = self.route_slot(i);
            self.cur_field = Some(slot);
        }
        self.cur_field
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusal_is_a_cell_full_error() {
        assert_eq!(Refused::CellFull, Refused::CellFull);
    }
}
