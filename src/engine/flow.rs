use super::astar;
use super::fixed::ONE;
use super::grid::{Grid, COST_DIAGONAL, COST_STRAIGHT, DEFAULT_MAX_FIELDS, DEFAULT_TICK_BUDGET, FIRST_BUILD_BUDGET, MOVE_THRESHOLD, NB_COST, NB_DX, NB_DY, NB_FX, NB_FY, NO_DIR, REBUILD_CADENCE, SOLID};

impl Grid {
    pub fn set_tile(&mut self, x: i32, y: i32, tile: u8) -> bool {
        let (w, h) = (self.w as i32, self.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return false;
        }
        self.tiles[(y * w + x) as usize] = tile;
        true
    }

    pub fn set_cliff(&mut self, x: i32, y: i32, cliff: bool) -> bool {
        let (w, h) = (self.w as i32, self.h as i32);
        if x < 0 || y < 0 || x >= w || y >= h {
            return false;
        }
        let cell = &mut self.flags[(y * w + x) as usize];
        if cliff {
            *cell |= 0b10;
        } else {
            *cell &= !0b10;
        }
        true
    }

    pub fn nearest_walkable(&self, x: i32, y: i32, max_r: i32) -> Option<(i32, i32)> {
        if self.walkable(x, y) {
            return Some((x, y));
        }
        for r in 1..=max_r {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx != -r && dx != r && dy != -r && dy != r {
                        continue;
                    }
                    if self.walkable(x + dx, y + dy) {
                        return Some((x + dx, y + dy));
                    }
                }
            }
        }
        None
    }
}

#[derive(Clone)]
pub struct Field {
    pub w: i32,
    pub h: i32,
    pub cells: usize,
    pub dist: Vec<i32>,
    pub dir: Vec<u8>,
    pub dir_next: Vec<u8>,
    pub settled: Vec<u8>,
    pub cur: Vec<u32>,
    pub n1: Vec<u32>,
    pub n2: Vec<u32>,
    pub b: i32,
    pub building: bool,
    pub ready: bool,
    pub goal_x: i32,
    pub goal_y: i32,
    pub want_x: i32,
    pub want_y: i32,
}

impl Field {
    pub fn new(w: usize, h: usize) -> Field {
        let cells = (w * h).max(1);
        Field {
            w: w as i32,
            h: h as i32,
            cells,
            dist: vec![-1; cells],
            dir: vec![0; cells],
            dir_next: vec![NO_DIR; cells],
            settled: vec![0; cells],
            cur: Vec::new(),
            n1: Vec::new(),
            n2: Vec::new(),
            b: 0,
            building: false,
            ready: false,
            goal_x: 0,
            goal_y: 0,
            want_x: 0,
            want_y: 0,
        }
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn is_building(&self) -> bool {
        self.building
    }

    pub fn goal(&self) -> (i32, i32) {
        (self.goal_x, self.goal_y)
    }

    fn dir_index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || !self.ready {
            return None;
        }
        let k = self.dir[(y * self.w + x) as usize];
        if k > 7 {
            None
        } else {
            Some(k as usize)
        }
    }

    pub fn dir(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let k = self.dir_index(x, y)?;
        Some((NB_DX[k], NB_DY[k]))
    }

    pub fn dir_fixed(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let k = self.dir_index(x, y)?;
        Some((NB_FX[k], NB_FY[k]))
    }

    pub fn unreachable_from(&self, x: i32, y: i32) -> bool {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || !self.ready {
            return false;
        }
        self.dist[(y * self.w + x) as usize] < 0
    }

    pub fn discard(&mut self) {
        self.building = false;
        self.ready = false;
    }

    pub fn build(&mut self, g: &Grid, gx: i32, gy: i32) -> bool {
        if !self.reset(g, gx, gy) {
            return false;
        }
        let budget = self.cells;
        while !self.step(g, budget) {}
        true
    }

    pub fn reset(&mut self, g: &Grid, gx: i32, gy: i32) -> bool {
        if g.w != self.w as usize || g.h != self.h as usize || g.flags.len() < self.cells {
            return false;
        }
        let Some((gx, gy)) = destination(g, (gx, gy)) else {
            return false;
        };
        self.dist.fill(-1);
        self.settled.fill(0);
        self.dir_next.fill(NO_DIR);
        self.cur.clear();
        self.n1.clear();
        self.n2.clear();
        self.b = 0;
        let goal = (gy * self.w + gx) as usize;
        self.dist[goal] = 0;
        self.want_x = gx;
        self.want_y = gy;
        self.building = true;
        self.cur.push(goal as u32);
        true
    }

    pub fn step(&mut self, g: &Grid, budget: usize) -> bool {
        if !self.building {
            return true;
        }
        let (w, h) = (self.w, self.h);
        let nb_off: [i32; 8] = std::array::from_fn(|k| NB_DY[k] * w + NB_DX[k]);
        let mut n = 0usize;
        while n < budget {
            while self.cur.is_empty() {
                if self.n1.is_empty() && self.n2.is_empty() {
                    self.finish();
                    return true;
                }
                let spent = std::mem::take(&mut self.cur);
                self.cur = std::mem::take(&mut self.n1);
                self.n1 = std::mem::take(&mut self.n2);
                self.n2 = spent;
                self.b += 1;
            }
            let c = match self.cur.pop() {
                Some(c) => c as usize,
                None => break,
            };
            if self.settled[c] != 0 {
                continue;
            }
            self.settled[c] = 1;
            n += 1;
            let cy = c as i32 / w;
            let cx = c as i32 - cy * w;
            let dc = self.dist[c];
            let interior = cx > 0 && cy > 0 && cx < w - 1 && cy < h - 1;
            for k in 0..8usize {
                let nn = if interior {
                    (c as i32 + nb_off[k]) as usize
                } else {
                    let nx = cx + NB_DX[k];
                    let ny = cy + NB_DY[k];
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    (ny * w + nx) as usize
                };
                let nd = dc.wrapping_add(NB_COST[k]);
                let known = self.dist[nn];
                if known >= 0 && nd >= known {
                    continue;
                }
                if g.flags[nn] & SOLID != 0 {
                    continue;
                }
                if NB_COST[k] == COST_DIAGONAL {
                    let side_x = (c as i32 + NB_DX[k]) as usize;
                    let side_y = (c as i32 + NB_DY[k] * w) as usize;
                    if g.flags[side_x] & SOLID != 0 || g.flags[side_y] & SOLID != 0 {
                        continue;
                    }
                }
                self.dist[nn] = nd;
                self.dir_next[nn] = (k as u8) ^ 4;
                match (nd >> 16) - self.b {
                    0 => self.cur.push(nn as u32),
                    1 => self.n1.push(nn as u32),
                    _ => self.n2.push(nn as u32),
                }
            }
        }
        if self.cur.is_empty() && self.n1.is_empty() && self.n2.is_empty() {
            self.finish();
            return true;
        }
        false
    }

    fn finish(&mut self) {
        std::mem::swap(&mut self.dir, &mut self.dir_next);
        self.goal_x = self.want_x;
        self.goal_y = self.want_y;
        self.building = false;
        self.ready = true;
    }
}

#[derive(Clone)]
pub struct Pool {
    pub w: usize,
    pub h: usize,
    pub fields: Vec<Option<Field>>,
    pub owner: Vec<i32>,
    pub want_x: Vec<i32>,
    pub want_y: Vec<i32>,
    pub dirty: Vec<bool>,
    pub age: Vec<u32>,
    pub seen: Vec<u32>,
    pub round: usize,
    pub tick_no: u32,
    pub budget: usize,
}

impl Pool {
    pub fn new(w: usize, h: usize, max: usize) -> Pool {
        let max = max.max(1);
        Pool {
            w,
            h,
            fields: (0..max).map(|_| None).collect(),
            owner: vec![-1; max],
            want_x: vec![0; max],
            want_y: vec![0; max],
            dirty: vec![false; max],
            age: vec![0; max],
            seen: vec![0; max],
            round: 0,
            tick_no: 0,
            budget: DEFAULT_TICK_BUDGET,
        }
    }

    pub fn with_default_cap(w: usize, h: usize) -> Pool {
        Pool::new(w, h, DEFAULT_MAX_FIELDS)
    }

    pub fn request(&mut self, g: &Grid, id: i32, gx: i32, gy: i32) -> usize {
        let to = destination(g, (gx, gy));
        let held = (0..self.owner.len()).find(|&i| self.owner[i] >= 0 && self.can_serve(g, i, (gx, gy), to));
        if let Some(i) = held {
            self.seen[i] = self.tick_no;
            let stale = match &self.fields[i] {
                Some(f) => !f.is_ready() || self.age[i] >= REBUILD_CADENCE,
                None => true,
            };
            if stale {
                self.dirty[i] = true;
            }
            return i;
        }
        let (i, evicted) = self.claim(id);
        self.want_x[i] = gx;
        self.want_y[i] = gy;
        self.seen[i] = self.tick_no;
        self.age[i] = 0;
        self.dirty[i] = true;
        if self.fields[i].is_none() {
            self.fields[i] = Some(Field::new(self.w, self.h));
        } else if evicted {
            if let Some(f) = self.fields[i].as_mut() {
                f.discard();
            }
        }
        i
    }

    pub fn field(&self, slot: usize) -> &Field {
        self.fields[slot].as_ref().expect("a claimed slot always holds a field")
    }

    fn can_serve(&self, g: &Grid, slot: usize, goal: (i32, i32), to: Option<(i32, i32)>) -> bool {
        let want = (self.want_x[slot], self.want_y[slot]);
        if drifted(want.0, want.1, goal.0, goal.1) {
            return false;
        }
        match (destination(g, want), to) {
            (Some(from), Some(to)) => astar::line_clear(g, from, to),
            _ => false,
        }
    }

    fn claim(&mut self, id: i32) -> (usize, bool) {
        if let Some(i) = self.owner.iter().position(|&o| o < 0) {
            self.owner[i] = id;
            return (i, false);
        }
        let mut oldest = 0;
        for i in 1..self.seen.len() {
            if self.seen[i] < self.seen[oldest] {
                oldest = i;
            }
        }
        self.owner[oldest] = id;
        (oldest, true)
    }

    pub fn tick(&mut self, g: &Grid) -> usize {
        self.tick_no = self.tick_no.wrapping_add(1);
        let n = self.owner.len();
        for i in 0..n {
            if self.owner[i] < 0 {
                continue;
            }
            self.age[i] = self.age[i].wrapping_add(1);
            if self.age[i] >= REBUILD_CADENCE {
                self.dirty[i] = true;
            }
        }
        let mut spent = 0;
        for fresh in [true, false] {
            for k in 0..n {
                let i = (self.round + k) % n;
                if self.owner[i] < 0 || !self.dirty[i] {
                    continue;
                }
                let unserved = self.fields[i].as_ref().map_or(true, |f| !f.is_ready());
                if unserved != fresh {
                    continue;
                }
                self.round = i + 1;
                let (wx, wy) = (self.want_x[i], self.want_y[i]);
                let budget = if fresh { FIRST_BUILD_BUDGET } else { self.budget };
                let f = match self.fields[i].as_mut() {
                    Some(f) => f,
                    None => {
                        self.dirty[i] = false;
                        continue;
                    }
                };
                if !f.is_building() && !f.reset(g, wx, wy) {
                    self.dirty[i] = false;
                    continue;
                }
                if f.step(g, budget) {
                    self.dirty[i] = false;
                    self.age[i] = 0;
                }
                spent += budget;
                break;
            }
        }
        spent
    }

    pub fn invalidate(&mut self) {
        for i in 0..self.owner.len() {
            if self.owner[i] >= 0 {
                self.dirty[i] = true;
                if let Some(f) = self.fields[i].as_mut() {
                    f.discard();
                }
            }
        }
    }

    pub fn live(&self) -> usize {
        self.owner.iter().filter(|&&o| o >= 0).count()
    }

    pub fn ready_count(&self) -> usize {
        self.fields.iter().flatten().filter(|f| f.is_ready()).count()
    }

    pub fn cap(&self) -> usize {
        self.owner.len()
    }
}

fn drifted(ox: i32, oy: i32, nx: i32, ny: i32) -> bool {
    (ox - nx).abs() > MOVE_THRESHOLD || (oy - ny).abs() > MOVE_THRESHOLD
}

fn destination(g: &Grid, cell: (i32, i32)) -> Option<(i32, i32)> {
    if g.walkable(cell.0, cell.1) {
        Some(cell)
    } else {
        g.nearest_walkable(cell.0, cell.1, 8)
    }
}

pub const UNIT_ONE: i32 = ONE;
pub const STRAIGHT: i32 = COST_STRAIGHT;
