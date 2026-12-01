use super::fixed;
use super::grid::Grid;
use super::units::{Owner, Position};

pub const MAX_PLAYERS: usize = 16;
pub const VIS_SCALE: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FogUnit {
    pub alive: bool,
    pub owner: Owner,
    pub pos: Position,
    pub sight: i32,
    pub night_sight: Option<i32>,
}

pub trait Relations {
    fn hostile(&self, p: u8, q: u8) -> bool;
    fn hidden(&self, _p: u8, _unit: usize) -> bool {
        false
    }
}

#[derive(Clone, Copy)]
pub struct View<'a> {
    pub grid: &'a Grid,
    pub units: &'a [FogUnit],
    pub relations: &'a dyn Relations,
    pub night: bool,
    pub night_divisor: i32,
}

impl<'a> View<'a> {
    fn cell(&self, unit: usize) -> (i32, i32) {
        let p = self.units[unit].pos;
        (fixed::to_int(p.x), fixed::to_int(p.y))
    }

    fn sight_cells(&self, unit: usize) -> i32 {
        let u = self.units[unit];
        if !self.night {
            u.sight
        } else {
            u.night_sight.unwrap_or(u.sight / self.night_divisor.max(1))
        }
    }
}

pub struct Vision {
    pub w: i32,
    pub h: i32,
    cap: usize,
    vc: usize,
    pub enabled: bool,
    has_seer: [bool; MAX_PLAYERS],
    team: [i32; MAX_PLAYERS],
    sharing: [u16; MAX_PLAYERS],
    vis: Vec<u8>,
    seen: Vec<u8>,
    seen_x: Vec<i32>,
    seen_y: Vec<i32>,
    pub refreshes: usize,
    generation: u32,
}

impl Vision {
    pub fn new(w: i32, h: i32, cap: usize) -> Self {
        let vc = (w * h) as usize;
        Self {
            w,
            h,
            cap,
            vc,
            enabled: true,
            has_seer: [false; MAX_PLAYERS],
            team: [0; MAX_PLAYERS],
            sharing: [0; MAX_PLAYERS],
            vis: vec![0; MAX_PLAYERS * vc],
            seen: vec![0; MAX_PLAYERS * cap],
            seen_x: vec![0; MAX_PLAYERS * cap],
            seen_y: vec![0; MAX_PLAYERS * cap],
            refreshes: 0,
            generation: 0,
        }
    }

    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn set_seer(&mut self, p: u8, on: bool) {
        self.has_seer[usize::from(p)] = on;
    }

    pub fn set_team(&mut self, p: u8, team: i32) {
        self.team[usize::from(p)] = team;
    }

    pub fn share_sight(&mut self, p: u8, q: u8, on: bool) {
        let bit = 1u16 << q;
        if on {
            self.sharing[usize::from(p)] |= bit;
        } else {
            self.sharing[usize::from(p)] &= !bit;
        }
    }

    pub fn refresh(&mut self, view: &View) {
        self.refreshes += 1;
        self.generation = self.generation.wrapping_add(1);
        let vc = self.vc;
        for p in 0..MAX_PLAYERS {
            if self.has_seer[p] {
                self.vis[p * vc..(p + 1) * vc].fill(0);
            }
        }
        for i in 0..view.units.len() {
            let u = view.units[i];
            if !u.alive {
                continue;
            }
            let p = usize::from(u.owner.0);
            if p >= MAX_PLAYERS {
                continue;
            }
            let r = view.sight_cells(i);
            if r <= 0 {
                continue;
            }
            let rc = ((r + VIS_SCALE - 1) / VIS_SCALE).max(1);
            let (cx, cy) = view.cell(i);
            let ccx = cx / VIS_SCALE;
            let ccy = cy / VIS_SCALE;
            let unit_elev = view.grid.elevation_milli(cx, cy);
            let base = p * vc;
            for dy in -rc..=rc {
                let y = ccy + dy;
                if y < 0 || y >= self.h {
                    continue;
                }
                let dx = fixed::isqrt(rc * rc - dy * dy);
                let x0 = (ccx - dx).max(0);
                let x1 = (ccx + dx).min(self.w - 1);
                if x0 > x1 {
                    continue;
                }
                let row = base + (y * self.w) as usize;
                for x in x0..=x1 {
                    if view.grid.elevation_milli(x * VIS_SCALE, y * VIS_SCALE) <= unit_elev {
                        self.vis[row + x as usize] = 1;
                    }
                }
            }
        }
        self.remember_seen(view);
    }

    fn remember_seen(&mut self, view: &View) {
        for i in 0..view.units.len() {
            let u = view.units[i];
            if !u.alive {
                continue;
            }
            for p in 0..MAX_PLAYERS {
                if !self.has_seer[p] || !view.relations.hostile(p as u8, u.owner.0) || !self.sees(view, p as u8, i) {
                    continue;
                }
                let k = p * self.cap + i;
                self.seen[k] = 1;
                self.seen_x[k] = u.pos.x;
                self.seen_y[k] = u.pos.y;
            }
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
        pi == qi || self.team[pi] == self.team[qi] || self.sharing[pi] & (1u16 << qi) != 0
    }

    fn plane_seen_at(&self, p: u8, at: usize) -> bool {
        (0..MAX_PLAYERS as u8).any(|q| self.shares_sight(p, q) && self.vis[usize::from(q) * self.vc + at] != 0)
    }

    pub fn vision_plane(&self, p: u8) -> Vec<u8> {
        if !self.enabled || usize::from(p) >= MAX_PLAYERS {
            return vec![1; self.vc];
        }
        (0..self.vc).map(|at| u8::from(self.plane_seen_at(p, at))).collect()
    }

    pub fn sees(&self, view: &View, p: u8, i: usize) -> bool {
        if usize::from(p) >= MAX_PLAYERS {
            return false;
        }
        let (cx, cy) = view.cell(i);
        let (cx, cy) = (cx / VIS_SCALE, cy / VIS_SCALE);
        if cx < 0 || cy < 0 || cx >= self.w || cy >= self.h {
            return false;
        }
        self.plane_seen_at(p, (cy * self.w + cx) as usize)
    }

    pub fn visible(&self, view: &View, p: u8, i: usize) -> bool {
        let Some(u) = view.units.get(i) else {
            return false;
        };
        if usize::from(u.owner.0) == usize::from(p) {
            return true;
        }
        if view.relations.hidden(p, i) {
            return false;
        }
        !self.enabled || self.sees(view, p, i)
    }
}
