use super::fixed;

pub const MAX_PLAYERS: usize = 16;
pub const VIS_SCALE: i32 = 2;

pub trait FogWorld {
    fn count(&self) -> usize;
    fn alive(&self, i: usize) -> bool;
    fn owner(&self, i: usize) -> usize;
    fn pos_fixed(&self, i: usize) -> (i32, i32);
    fn sight_cells(&self, i: usize) -> i32;
    fn night_sight_cells(&self, i: usize) -> Option<i32>;
    fn is_night(&self) -> bool;
    fn night_sight_divisor(&self) -> i32;
    fn elevation_milli(&self, x: i32, y: i32) -> i32;
    fn hostile(&self, p: u8, q: usize) -> bool;
    fn hidden_by_invisibility(&self, p: u8, i: usize) -> bool;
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

    pub fn refresh(&mut self, world: &dyn FogWorld) {
        self.refreshes += 1;
        self.generation = self.generation.wrapping_add(1);
        let vc = self.vc;
        let night = world.is_night();
        let night_div = world.night_sight_divisor().max(1);
        for p in 0..MAX_PLAYERS {
            if self.has_seer[p] {
                self.vis[p * vc..(p + 1) * vc].fill(0);
            }
        }
        for i in 0..world.count() {
            if !world.alive(i) {
                continue;
            }
            let p = world.owner(i);
            if p >= MAX_PLAYERS {
                continue;
            }
            let r = if !night {
                world.sight_cells(i)
            } else {
                world.night_sight_cells(i).unwrap_or(world.sight_cells(i) / night_div)
            };
            if r <= 0 {
                continue;
            }
            let rc = ((r + VIS_SCALE - 1) / VIS_SCALE).max(1);
            let (px, py) = world.pos_fixed(i);
            let (cx, cy) = (fixed::to_int(px), fixed::to_int(py));
            let ccx = cx / VIS_SCALE;
            let ccy = cy / VIS_SCALE;
            let unit_elev = world.elevation_milli(cx, cy);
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
                    if world.elevation_milli(x * VIS_SCALE, y * VIS_SCALE) <= unit_elev {
                        self.vis[row + x as usize] = 1;
                    }
                }
            }
        }
        self.remember_seen(world);
    }

    fn remember_seen(&mut self, world: &dyn FogWorld) {
        for i in 0..world.count() {
            if !world.alive(i) {
                continue;
            }
            let owner = world.owner(i);
            for p in 0..MAX_PLAYERS {
                if !self.has_seer[p] || !world.hostile(p as u8, owner) || !self.sees(world, p as u8, i) {
                    continue;
                }
                let k = p * self.cap + i;
                let (x, y) = world.pos_fixed(i);
                self.seen[k] = 1;
                self.seen_x[k] = x;
                self.seen_y[k] = y;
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

    pub fn sees(&self, world: &dyn FogWorld, p: u8, i: usize) -> bool {
        if usize::from(p) >= MAX_PLAYERS {
            return false;
        }
        let (px, py) = world.pos_fixed(i);
        let cx = fixed::to_int(px) / VIS_SCALE;
        let cy = fixed::to_int(py) / VIS_SCALE;
        if cx < 0 || cy < 0 || cx >= self.w || cy >= self.h {
            return false;
        }
        self.plane_seen_at(p, (cy * self.w + cx) as usize)
    }

    pub fn visible(&self, world: &dyn FogWorld, p: u8, i: usize) -> bool {
        if i >= world.count() {
            return false;
        }
        if world.owner(i) == usize::from(p) {
            return true;
        }
        if world.hidden_by_invisibility(p, i) {
            return false;
        }
        !self.enabled || self.sees(world, p, i)
    }
}
