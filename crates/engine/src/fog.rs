use super::combat::targeting;
use super::fixed;
use super::world::{EngineWorld, MAX_PLAYERS, VIS_SCALE};

impl EngineWorld {
    fn night_sight_cells(&self, i: usize) -> Option<i32> {
        let kind = usize::try_from(*self.type_of.get(i)?).ok()?;
        let milli = self.cat.unit_ext.get(kind)?.night_sight;
        if milli <= 0 {
            return None;
        }
        Some(fixed::round(fixed::from_milli(milli)).max(0))
    }

    fn sight_range(&self, i: usize, night_divisor: i32) -> i32 {
        if !self.night {
            self.sight_cells[i]
        } else {
            self.night_sight_cells(i).unwrap_or(self.sight_cells[i] / night_divisor.max(1))
        }
    }

    pub fn vision_refresh(&mut self, night_divisor: i32) {
        let vc = self.vcells;
        for p in 0..MAX_PLAYERS {
            if self.has_seer[p] {
                self.vis[p * vc..(p + 1) * vc].fill(0);
            }
        }
        for i in 0..self.n {
            if self.alive[i] == 0 {
                continue;
            }
            let p = usize::from(self.player[i]);
            if p >= MAX_PLAYERS {
                continue;
            }
            let r = self.sight_range(i, night_divisor);
            if r <= 0 {
                continue;
            }
            let rc = ((r + VIS_SCALE - 1) / VIS_SCALE).max(1);
            let (cx, cy) = (fixed::to_int(self.pos_x[i]), fixed::to_int(self.pos_y[i]));
            let (ccx, ccy) = (cx / VIS_SCALE, cy / VIS_SCALE);
            let unit_elev = self.grid.elevation_milli(cx, cy);
            let base = p * vc;
            for dy in -rc..=rc {
                let y = ccy + dy;
                if y < 0 || y >= self.vh {
                    continue;
                }
                let dx = fixed::isqrt(rc * rc - dy * dy);
                let x0 = (ccx - dx).max(0);
                let x1 = (ccx + dx).min(self.vw - 1);
                if x0 > x1 {
                    continue;
                }
                let row = base + (y * self.vw) as usize;
                for x in x0..=x1 {
                    if self.grid.elevation_milli(x * VIS_SCALE, y * VIS_SCALE) <= unit_elev {
                        self.vis[row + x as usize] = 1;
                    }
                }
            }
        }
        let mut updates = Vec::new();
        for i in 0..self.n {
            if self.alive[i] == 0 {
                continue;
            }
            for p in 0..MAX_PLAYERS {
                if !self.has_seer[p] || !targeting::hostile(self, p as u8, self.player[i]) || !self.sees_at(p as u8, i) {
                    continue;
                }
                updates.push((p * self.cap + i, self.pos_x[i], self.pos_y[i]));
            }
        }
        for (k, x, y) in updates {
            self.seen[k] = 1;
            self.seen_x[k] = x;
            self.seen_y[k] = y;
        }
    }

    pub fn last_seen(&self, p: u8, i: usize) -> Option<(i32, i32)> {
        if usize::from(p) >= MAX_PLAYERS || i >= self.cap {
            return None;
        }
        let k = usize::from(p) * self.cap + i;
        (self.seen[k] != 0).then(|| (self.seen_x[k], self.seen_y[k]))
    }

    pub fn shares_sight(&self, p: u8, q: u8) -> bool {
        let (pi, qi) = (usize::from(p), usize::from(q));
        if pi >= MAX_PLAYERS || qi >= MAX_PLAYERS {
            return p == q;
        }
        pi == qi || self.team[pi] == self.team[qi] || self.vision[pi] & (1u16 << qi) != 0
    }

    fn plane_seen_at(&self, p: u8, at: usize) -> bool {
        (0..MAX_PLAYERS as u8).any(|q| self.shares_sight(p, q) && self.vis[usize::from(q) * self.vcells + at] != 0)
    }

    pub fn vision_plane(&self, p: u8) -> Vec<u8> {
        if !self.fog || usize::from(p) >= MAX_PLAYERS {
            return vec![1; self.vcells];
        }
        (0..self.vcells).map(|at| u8::from(self.plane_seen_at(p, at))).collect()
    }

    pub fn sees_at(&self, p: u8, i: usize) -> bool {
        if usize::from(p) >= MAX_PLAYERS {
            return false;
        }
        let cx = fixed::to_int(self.pos_x[i]) / VIS_SCALE;
        let cy = fixed::to_int(self.pos_y[i]) / VIS_SCALE;
        if cx < 0 || cy < 0 || cx >= self.vw || cy >= self.vh {
            return false;
        }
        self.plane_seen_at(p, (cy * self.vw + cx) as usize)
    }

    pub fn visible(&self, p: u8, i: usize, detected: &dyn Fn(u8, usize) -> bool) -> bool {
        if i >= self.n {
            return false;
        }
        if self.player[i] == p {
            return true;
        }
        if targeting::hidden(self, i) && !detected(p, i) {
            return false;
        }
        !self.fog || self.sees_at(p, i)
    }
}

use std::sync::atomic::{AtomicU32, Ordering};

static VISION_GENERATION: AtomicU32 = AtomicU32::new(0);

pub fn bump_vision_generation() {
    VISION_GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn vision_generation() -> u32 {
    VISION_GENERATION.load(Ordering::Relaxed)
}
