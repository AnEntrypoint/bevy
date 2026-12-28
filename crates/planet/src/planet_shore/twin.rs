use super::touch::Touch;

pub const GRAVITY: f32 = 9.81;
pub const DRY_M: f32 = 0.0005;
pub const DEPTH_CAP_M: f32 = 6.0;
pub const SPEED_SHARE: f32 = 0.24;
pub const STABLE_SHARE: f32 = 0.95;
pub const LEAST_SPEED_SHARE: f32 = 0.01;
pub const CROSSING_UNKNOWN_M_S: f32 = 1000.0;
pub const DRAG: f32 = 0.006;
pub const DRAG_DEPTH_MIN_M: f32 = 0.004;
pub const ADVECTION_DEPTH_MIN_M: f32 = 0.02;
pub const SEEP_M_S: f32 = 0.0007;
pub const SEEP_ABOVE_M: f32 = 0.05;
pub const SPONGE_M: f32 = 11.0;
pub const SPONGE_RATE: f32 = 7.0;
pub const OPEN_FROM_M: f32 = 0.3;
pub const OPEN_FULL_M: f32 = 0.9;
pub const DRIVE_DEPTH_MIN_M: f32 = 0.5;
pub const CARRIED_FROM_M: f32 = 0.3;
pub const CARRIED_FULL_M: f32 = 1.0;
pub const CARRIED_RATE: f32 = 1.0;
pub const BREAK_ONSET: f32 = 0.2;
pub const BREAK_FULL: f32 = 0.5;
pub const BREAK_LIFE: f32 = 5.0;
pub const TOUCH_REACH: f32 = 1.5;

pub const CONSTANTS: [(&str, f32); 24] = [
    ("GRAVITY", GRAVITY),
    ("DRY_M", DRY_M),
    ("DEPTH_CAP_M", DEPTH_CAP_M),
    ("SPEED_SHARE", SPEED_SHARE),
    ("STABLE_SHARE", STABLE_SHARE),
    ("LEAST_SPEED_SHARE", LEAST_SPEED_SHARE),
    ("CROSSING_UNKNOWN_M_S", CROSSING_UNKNOWN_M_S),
    ("DRAG", DRAG),
    ("DRAG_DEPTH_MIN_M", DRAG_DEPTH_MIN_M),
    ("ADVECTION_DEPTH_MIN_M", ADVECTION_DEPTH_MIN_M),
    ("SEEP_M_S", SEEP_M_S),
    ("SEEP_ABOVE_M", SEEP_ABOVE_M),
    ("SPONGE_M", SPONGE_M),
    ("SPONGE_RATE", SPONGE_RATE),
    ("OPEN_FROM_M", OPEN_FROM_M),
    ("OPEN_FULL_M", OPEN_FULL_M),
    ("DRIVE_DEPTH_MIN_M", DRIVE_DEPTH_MIN_M),
    ("CARRIED_FROM_M", CARRIED_FROM_M),
    ("CARRIED_FULL_M", CARRIED_FULL_M),
    ("CARRIED_RATE", CARRIED_RATE),
    ("BREAK_ONSET", BREAK_ONSET),
    ("BREAK_FULL", BREAK_FULL),
    ("BREAK_LIFE", BREAK_LIFE),
    ("TOUCH_REACH", TOUCH_REACH),
];

pub fn smoothstep(low: f32, high: f32, value: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Water {
    pub depth: f32,
    pub u: f32,
    pub v: f32,
    pub breaking: f32,
}

pub struct Pool {
    pub size: i32,
    pub rows: i32,
    pub cell_m: f32,
    pub step_s: f32,
    pub tide: f32,
    pub inward: [f32; 2],
    pub bed: Vec<f32>,
    pub water: Vec<Water>,
    pub sea: Box<dyn Fn(f32, [f32; 2]) -> f32>,
    pub time: f32,
    pub seeped: f64,
    pub touches: Vec<Touch>,
    pub frame_s: f32,
}

pub fn passing(speed: f32, low: [f32; 2], high: [f32; 2]) -> f32 {
    let sill = low[1].max(high[1]);
    let (low_top, high_top) = (low[0] + low[1], high[0] + high[1]);
    let top = if speed > 0.0 {
        low_top
    } else if speed < 0.0 {
        high_top
    } else {
        low_top.max(high_top)
    };
    speed * (top - sill).max(0.0)
}

pub fn between(edges: &[f32], side: usize, share: [f32; 2]) -> f32 {
    let at = share.map(|c| c.clamp(0.0, 1.0) * (side - 1) as f32);
    let middle = at.map(|c| (c + 0.5).floor().clamp(1.0, (side - 2) as f32));
    let shares = [0, 1].map(|c| {
        let part = at[c] - middle[c];
        [0.5 * (0.5 - part).powi(2), 0.75 - part * part, 0.5 * (0.5 + part).powi(2)]
    });
    let base = (middle[1] as usize - 1) * side + middle[0] as usize - 1;
    (0..3).map(|y| (0..3).map(|x| edges[base + y * side + x] * shares[0][x]).sum::<f32>() * shares[1][y]).sum()
}

pub fn bell(across: [f32; 2], body: &Touch) -> f32 {
    let d = [0, 1].map(|c| (across[c] - body.at[c]) / (body.radius * TOUCH_REACH));
    (1.0 - (d[0] * d[0] + d[1] * d[1])).max(0.0).powi(2)
}

struct Face {
    speed: f32,
    along: [f32; 3],
    before: f32,
    after: f32,
    side: [f32; 2],
    flux: [f32; 2],
    near: [f32; 2],
    far: [f32; 2],
    slowed: f32,
    crossing: f32,
    lean: f32,
}

impl Pool {
    pub fn new([size, rows]: [i32; 2], cell_m: f32, step_s: f32, tide: f32, bed: impl Fn([f32; 2]) -> f32) -> Pool {
        let middle = |c: i32| (c as f32 + 0.5) * cell_m;
        let bed: Vec<f32> = (0..size * rows).map(|n| bed([middle(n % size), middle(n / size)]).max(tide - DEPTH_CAP_M)).collect();
        let water = bed.iter().map(|bed| Water { depth: (tide - bed).max(0.0), ..Water::default() }).collect();
        Pool { size, rows, cell_m, step_s, tide, inward: [0.0; 2], bed, water, sea: Box::new(move |_, _| tide), time: 0.0, seeped: 0.0, touches: Vec::new(), frame_s: step_s }
    }

    pub fn index(&self, x: i32, y: i32) -> usize {
        (y.clamp(0, self.rows - 1) * self.size + x.clamp(0, self.size - 1)) as usize
    }

    fn column(&self, x: i32, y: i32) -> [f32; 2] {
        let at = self.index(x, y);
        [self.water[at].depth, self.bed[at]]
    }

    fn at(&self, x: i32, y: i32) -> Water {
        self.water[self.index(x, y)]
    }

    fn openness(&self, bed: f32) -> f32 {
        smoothstep(OPEN_FROM_M, OPEN_FULL_M, self.tide - bed)
    }

    fn carried(&self, bed: f32) -> f32 {
        smoothstep(CARRIED_FROM_M, CARRIED_FULL_M, self.tide - bed)
    }

    fn driven(&self, time: f32, x: i32, y: i32) -> f32 {
        let at = [x.clamp(0, self.size - 1), y.clamp(0, self.rows - 1)].map(|c| (c as f32 + 0.5) * self.cell_m);
        (self.sea)(time, at)
    }

    fn risen(&self, x: i32, y: i32, bed: f32) -> f32 {
        let share = self.carried(bed);
        if share <= 0.0 {
            return 0.0;
        }
        share * (self.driven(self.time, x, y) - self.driven(self.time - self.frame_s, x, y)) * self.step_s / self.frame_s.max(self.step_s)
    }

    fn lean(&self, [x, y]: [i32; 2], [far_x, far_y]: [i32; 2]) -> f32 {
        let share = 0.5 * (self.carried(self.column(x, y)[1]) + self.carried(self.column(far_x, far_y)[1]));
        if share <= 0.0 {
            return 0.0;
        }
        share * (self.driven(self.time, far_x, far_y) - self.driven(self.time, x, y))
    }

    fn wanted(&self, x: i32, y: i32, bed: f32) -> [f32; 3] {
        let swell = (self.driven(self.time, x, y) - self.tide) * self.openness(bed);
        let pace = swell * (GRAVITY / (self.tide - bed).max(DRIVE_DEPTH_MIN_M)).sqrt() * (1.0 - self.carried(bed));
        [(self.tide + swell - bed).max(0.0), self.inward[0] * pace, self.inward[1] * pace]
    }

    fn sponge(&self, x: i32, y: i32, bed: f32) -> f32 {
        let along = |c: i32, cells: i32| (c as f32 + 0.5).min(cells as f32 - c as f32 - 0.5);
        let sideways = if self.rows == 1 { f32::INFINITY } else { along(y, self.rows) };
        let nearest = along(x, self.size).min(sideways) * self.cell_m;
        let depth = (1.0 - nearest / SPONGE_M).clamp(0.0, 1.0);
        1.0 - (-self.step_s * (SPONGE_RATE * depth * depth * self.openness(bed) + CARRIED_RATE * self.carried(bed))).exp()
    }

    fn flux_x(&self, x: i32, y: i32) -> f32 {
        passing(self.at(x, y).u, self.column(x, y), self.column(x + 1, y))
    }

    fn flux_y(&self, x: i32, y: i32) -> f32 {
        passing(self.at(x, y).v, self.column(x, y), self.column(x, y + 1))
    }

    pub fn forget(&mut self, previous: [i32; 2]) {
        for y in 0..self.rows {
            for x in 0..self.size {
                let held = (0..self.size).contains(&(x - previous[0])) && (0..self.rows).contains(&(y - previous[1]));
                if !held {
                    let at = self.index(x, y);
                    let [depth, u, v] = self.wanted(x, y, self.bed[at]);
                    self.water[at] = Water { depth, u, v, breaking: 0.0 };
                }
            }
        }
    }

    fn nudge(&self, at: [f32; 2]) -> [f32; 2] {
        let across = [at[0] - 0.5 * self.size as f32 * self.cell_m, at[1] - 0.5 * self.rows as f32 * self.cell_m];
        let share = self.step_s / self.frame_s.max(self.step_s);
        [0, 1].map(|c| self.touches.iter().map(|body| (body.along[c] + (across[c] - body.at[c]) / body.radius * body.push) * bell(across, body)).sum::<f32>() * share)
    }

    fn speed_limit(&self, mean_depth: f32, crossing: f32) -> f32 {
        let reach = self.step_s / self.cell_m;
        let left = STABLE_SHARE - reach * (2.0 * GRAVITY * mean_depth).sqrt();
        (left - crossing.abs() * reach).max(0.5 * left).clamp(LEAST_SPEED_SHARE, SPEED_SHARE) / reach
    }

    fn nudged(&self, speed: f32, more: f32, near: [f32; 2], far: [f32; 2]) -> f32 {
        if (near[0] + near[1]).max(far[0] + far[1]) - near[1].max(far[1]) <= DRY_M {
            return 0.0;
        }
        let limit = self.speed_limit(0.5 * (near[0] + far[0]), CROSSING_UNKNOWN_M_S);
        (speed + more).clamp(-limit, limit)
    }

    pub fn continuity(&mut self) {
        let mut next = self.water.clone();
        for y in 0..self.rows {
            for x in 0..self.size {
                let at = self.index(x, y);
                let bed = self.bed[at];
                let leaving = self.flux_x(x, y) - self.flux_x(x - 1, y) + self.flux_y(x, y) - self.flux_y(x, y - 1);
                let moved = (self.water[at].depth - leaving * self.step_s / self.cell_m + self.risen(x, y, bed)).max(0.0);
                let seep = if bed > self.tide + SEEP_ABOVE_M { SEEP_M_S * self.step_s } else { 0.0 };
                let kept = (moved - seep).max(0.0);
                self.seeped += f64::from(moved) - f64::from(kept);
                next[at].depth = mix(kept, self.wanted(x, y, bed)[0], self.sponge(x, y, bed));
            }
        }
        self.water = next;
    }

    fn face_speed(&self, face: Face) -> f32 {
        let Face { speed, along, before, after, side, flux, near, far, slowed, crossing, lean } = face;
        let (near_top, far_top) = (near[0] + near[1], far[0] + far[1]);
        if near_top.max(far_top) - near[1].max(far[1]) <= DRY_M {
            return 0.0;
        }
        let mean_depth = 0.5 * (near[0] + far[0]);
        let (flux_near, flux_far) = (0.5 * (along[0] + along[1]), 0.5 * (along[1] + along[2]));
        let carried_near = if flux_near >= 0.0 { before } else { speed };
        let carried_far = if flux_far >= 0.0 { speed } else { after };
        let lengthwise = flux_far * carried_far - flux_near * carried_near - speed * (flux_far - flux_near);
        let carried_low = if flux[0] >= 0.0 { side[0] } else { speed };
        let carried_high = if flux[1] >= 0.0 { speed } else { side[1] };
        let sideways = flux[1] * carried_high - flux[0] * carried_low - speed * (flux[1] - flux[0]);
        let push = (lengthwise + sideways) / mean_depth.max(ADVECTION_DEPTH_MIN_M) + GRAVITY * (far_top - near_top - lean);
        let moved = speed - push * self.step_s / self.cell_m;
        let limit = self.speed_limit(mean_depth, crossing);
        (moved / (1.0 + self.step_s * DRAG * slowed / mean_depth.max(DRAG_DEPTH_MIN_M))).clamp(-limit, limit)
    }

    pub fn momentum(&mut self) {
        let mut next = self.water.clone();
        for y in 0..self.rows {
            for x in 0..self.size {
                let at = self.index(x, y);
                let here = self.water[at];
                let (own, bed) = (self.column(x, y), self.bed[at]);
                let slowed = (0.5 * (self.at(x - 1, y).u + here.u)).hypot(0.5 * (self.at(x, y - 1).v + here.v));
                let mut u = self.face_speed(Face {
                    speed: here.u,
                    along: [self.flux_x(x - 1, y), self.flux_x(x, y), self.flux_x(x + 1, y)],
                    before: self.at(x - 1, y).u,
                    after: self.at(x + 1, y).u,
                    side: [self.at(x, y - 1).u, self.at(x, y + 1).u],
                    flux: [0.5 * (self.flux_y(x, y - 1) + self.flux_y(x + 1, y - 1)), 0.5 * (self.flux_y(x, y) + self.flux_y(x + 1, y))],
                    near: own,
                    far: self.column(x + 1, y),
                    slowed,
                    crossing: 0.25 * (here.v + self.at(x, y - 1).v + self.at(x + 1, y).v + self.at(x + 1, y - 1).v),
                    lean: self.lean([x, y], [x + 1, y]),
                });
                let mut v = self.face_speed(Face {
                    speed: here.v,
                    along: [self.flux_y(x, y - 1), self.flux_y(x, y), self.flux_y(x, y + 1)],
                    before: self.at(x, y - 1).v,
                    after: self.at(x, y + 1).v,
                    side: [self.at(x - 1, y).v, self.at(x + 1, y).v],
                    flux: [0.5 * (self.flux_x(x - 1, y) + self.flux_x(x - 1, y + 1)), 0.5 * (self.flux_x(x, y) + self.flux_x(x, y + 1))],
                    near: own,
                    far: self.column(x, y + 1),
                    slowed,
                    crossing: 0.25 * (here.u + self.at(x - 1, y).u + self.at(x, y + 1).u + self.at(x - 1, y + 1).u),
                    lean: self.lean([x, y], [x, y + 1]),
                });
                if !self.touches.is_empty() {
                    let (col, row) = (x as f32, y as f32);
                    u = self.nudged(u, self.nudge([(col + 1.0) * self.cell_m, (row + 0.5) * self.cell_m])[0], own, self.column(x + 1, y));
                    v = self.nudged(v, self.nudge([(col + 0.5) * self.cell_m, (row + 1.0) * self.cell_m])[1], own, self.column(x, y + 1));
                }
                let share = self.sponge(x, y, bed);
                if share > 0.0 {
                    let sea = self.wanted(x, y, bed);
                    u = mix(u, sea[1], share);
                    v = mix(v, sea[2], share);
                }
                let rising = -(self.flux_x(x, y) - self.flux_x(x - 1, y) + self.flux_y(x, y) - self.flux_y(x, y - 1)) / self.cell_m;
                let celerity = (GRAVITY * here.depth.max(0.01)).sqrt();
                let onset = smoothstep(BREAK_ONSET, BREAK_FULL, rising / celerity) * smoothstep(0.05, 0.14, here.depth) * (1.0 - share);
                let kept = here.breaking * (-self.step_s * GRAVITY / (BREAK_LIFE * celerity)).exp();
                next[at] = Water { depth: here.depth, u, v, breaking: kept.max(onset) };
            }
        }
        self.water = next;
    }

    pub fn step(&mut self) {
        self.continuity();
        self.momentum();
        self.time += self.step_s;
    }

    pub fn volume(&self) -> f64 {
        self.water.iter().map(|water| f64::from(water.depth)).sum()
    }

    pub fn fastest(&self) -> f32 {
        self.water.iter().map(|water| water.u.abs().max(water.v.abs())).fold(0.0, f32::max)
    }

    pub fn swell(&self, x: i32, y: i32) -> f32 {
        let [depth, bed] = self.column(x, y);
        depth + bed - self.tide
    }
}

mod tests {
    use super::*;
    use crate::planet_shore::chart::SPAN_M;
    use crate::planet_shore::gpu::{DRIVE_SIDE, ShoreTier};
    use jayzee_world::sea;

    const CELL_M: f32 = 0.3125;
    const STEP_S: f32 = 1.0 / 60.0;

    #[test]
    fn a_dam_break_over_rough_ground_keeps_every_litre() {
        let bowl = |[x, y]: [f32; 2]| 0.02 * ((x - 10.0).powi(2) + (y - 10.0).powi(2)) + 0.15 * (x * 1.7).sin() * (y * 1.3).cos();
        let mut pool = Pool::new([64, 64], CELL_M, STEP_S, -10.0, bowl);
        for y in 26..38 {
            for x in 20..30 {
                let at = pool.index(x, y);
                pool.water[at].depth = 0.9;
            }
        }
        let before = pool.volume();
        let mut fastest = 0.0f32;
        for _ in 0..900 {
            pool.step();
            fastest = fastest.max(pool.fastest());
            assert!(pool.water.iter().all(|water| water.depth >= 0.0 && water.depth.is_finite()));
        }
        let after = pool.volume() + pool.seeped;
        assert!(fastest > 1.0, "nothing flowed: {fastest} m/s");
        assert!((after - before).abs() < before * 1e-4, "{before} became {after}");
    }

    #[test]
    fn a_still_lake_at_sea_level_stays_still_over_an_uneven_bed_and_its_dry_shore() {
        let shore = |[x, y]: [f32; 2]| -2.0 + 0.18 * x + 0.3 * (x * 0.9).sin() * (y * 1.1).cos();
        for tide in [0.0, 0.31, -0.27] {
            let mut pool = Pool::new([64, 64], CELL_M, STEP_S, tide, shore);
            assert!(pool.water.iter().any(|water| water.depth == 0.0) && pool.water.iter().any(|water| water.depth > 1.0));
            let before: Vec<f32> = pool.water.iter().map(|water| water.depth).collect();
            for _ in 0..300 {
                pool.step();
            }
            assert!(pool.fastest() < 1e-3, "the lake moves at {} m/s at tide {tide}", pool.fastest());
            assert!(pool.water.iter().zip(&before).all(|(water, before)| (water.depth - before).abs() < 1e-4));
            assert!(pool.water.iter().all(|water| water.breaking == 0.0));
        }
    }

    #[test]
    fn a_hump_leaves_through_the_edges_and_does_not_come_back() {
        let mut pool = Pool::new([96, 96], CELL_M, STEP_S, 0.0, |_| -3.0);
        for y in 0..96 {
            for x in 0..96 {
                let r2 = ((x - 48) as f32 * CELL_M).powi(2) + ((y - 48) as f32 * CELL_M).powi(2);
                let at = pool.index(x, y);
                pool.water[at].depth += 0.25 * (-r2 / 3.0).exp();
            }
        }
        let energy = |pool: &Pool| -> f64 {
            pool.water.iter().zip(&pool.bed).map(|(water, bed)| f64::from(GRAVITY * (water.depth + bed).powi(2) + water.depth * (water.u * water.u + water.v * water.v))).sum()
        };
        let before = energy(&pool);
        for _ in 0..720 {
            pool.step();
        }
        let left = energy(&pool) / before;
        assert!(left < 0.01, "{left} of the energy is still inside after twelve seconds");
    }

    fn world_sea(time: f32, at: [f32; 2]) -> f32 {
        (sea::unit_height(f64::from(time), at.map(f64::from)) - sea::UNIT_MEAN_M) as f32
    }

    #[test]
    fn past_a_metre_of_depth_the_water_stands_where_the_world_says_the_sea_is() {
        for (slope, began_s) in [(0.12, 100.0), (0.2, 500.0)] {
            let tier = ShoreTier::Medium;
            let cells = (40.0 / tier.cell_m()).round() as i32;
            let mut pool = Pool::new([cells, 1], tier.cell_m() as f32, tier.step_s() as f32, 0.0, |[x, _]| -slope * (x - 12.0));
            pool.inward = [-1.0, 0.0];
            pool.sea = Box::new(move |time, at| world_sea(began_s + time, at));
            let (mut apart, mut swell, mut counted) = (0.0f64, 0.0f64, 0);
            for step in 0..1200 {
                pool.step();
                if step < 300 || step % 5 != 0 {
                    continue;
                }
                for x in (0..cells).filter(|&x| pool.at(x, 0).depth > 0.0 && pool.column(x, 0)[1] < -1.0) {
                    let told = pool.driven(pool.time - pool.step_s, x, 0);
                    apart += f64::from(pool.swell(x, 0) - told).powi(2);
                    swell += f64::from(told).powi(2);
                    counted += 1;
                }
            }
            let [apart, swell] = [apart, swell].map(|sum| (sum / f64::from(counted)).sqrt());
            assert!(swell > 0.08, "the sea was calm: {swell} m");
            assert!(apart < 0.03, "beach {slope}: the drawn water is {apart} m from what floats on it, in a swell of {swell} m");
        }
    }

    #[test]
    fn the_drive_points_stand_close_enough_together_for_the_sea_between_them() {
        let apart_m = SPAN_M / f64::from(DRIVE_SIDE - 1);
        let mut squared = 0.0;
        for n in 0..4000 {
            let (time, at) = ((n % 40) as f32 * 9.3, [n as f64 * 7.13 % 60.0, n as f64 * 3.77 % 60.0]);
            let low = at.map(|c| (c / apart_m + 0.5).floor() - 1.0);
            let points: Vec<f32> = (0..9).map(|n| world_sea(time, [((low[0] + f64::from(n % 3)) * apart_m) as f32, ((low[1] + f64::from(n / 3)) * apart_m) as f32])).collect();
            let read = between(&points, 3, [0, 1].map(|c| ((at[c] / apart_m - low[c]) * 0.5) as f32));
            squared += f64::from(read - world_sea(time, at.map(|c| c as f32))).powi(2);
        }
        let apart = (squared / 4000.0).sqrt();
        assert!(apart < 0.025, "between the drive points the sea is {apart} m off");
    }

    #[test]
    fn the_drive_between_its_points_has_no_crease_at_any_of_them() {
        let side = 9usize;
        let edges: Vec<f32> = (0..side * side).map(|n| ((n * 7919 % 101) as f32 * 0.37).sin()).collect();
        let step = 1e-3f32;
        let creases = |read: &dyn Fn(f32, f32) -> f32| {
            let mut sharpest = 0.0f32;
            for n in 4..60 {
                for m in 8..56 {
                    let (x, y) = (n as f32 / 64.0, m as f32 / 64.0);
                    sharpest = sharpest.max(((read(x + step, y) - 2.0 * read(x, y) + read(x - step, y)) / step).abs());
                }
            }
            sharpest
        };
        let smooth = creases(&|x, y| between(&edges, side, [x, y]));
        let straight = creases(&|x, y| {
            let (at, up) = (x * 8.0, y * 8.0);
            let (low, bottom) = (at.floor().min(7.0) as usize, up.floor().min(7.0) as usize);
            let along = |row: usize| mix(edges[row * side + low], edges[row * side + low + 1], at - low as f32);
            mix(along(bottom), along(bottom + 1), up - bottom as f32)
        });
        assert!(smooth < 0.05 * straight.max(1.0) + 0.6 && straight > 4.0 * smooth, "creases of {smooth} against {straight} when read straight");
        assert!((between(&[1.0; 81], side, [0.0, 1.0]) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn waves_run_up_the_beach_break_and_drain_off_again() {
        let mut pool = Pool::new([128, 1], CELL_M, STEP_S, 0.0, |[x, _]| -2.4 + 0.08 * x);
        pool.inward = [1.0, 0.0];
        pool.sea = Box::new(world_sea);
        let edge = |pool: &Pool| (0..pool.size).rev().find(|&x| pool.at(x, 0).depth > 0.003).unwrap_or(0);
        let (mut broke, mut reach) = (0.0f32, Vec::new());
        for step in 0..1800 {
            pool.step();
            if step > 600 {
                reach.push(edge(&pool));
                broke = (0..pool.size).map(|x| pool.at(x, 0).breaking).fold(broke, f32::max);
            }
        }
        let still = (2.4 / 0.08 / CELL_M) as i32;
        let (low, high) = (reach.iter().min().unwrap(), reach.iter().max().unwrap());
        assert!(*high > still + 1, "the swash never passed the still waterline: {high} against {still}");
        assert!(high - low >= 3, "the swash stands still between {low} and {high}");
        assert!(broke > 0.3, "no front broke: {broke}");
    }

    #[test]
    fn a_body_sends_rings_outward_and_neither_makes_nor_takes_water() {
        let mut pool = Pool::new([96, 96], CELL_M, STEP_S, -10.0, |_| 0.0);
        for water in &mut pool.water {
            water.depth = 0.4;
        }
        let before = pool.volume();
        pool.touches = vec![Touch { at: [0.0, 0.0], radius: 0.6, push: 1.2, ..Touch::default() }];
        pool.step();
        pool.touches.clear();
        let stir = |pool: &Pool, x: i32| (pool.at(x, 48).depth - 0.4 + (before - pool.volume()) as f32 / 9216.0).abs();
        assert!(stir(&pool, 70) < 1e-5);
        let mut arrived = 0.0f32;
        for _ in 0..260 {
            pool.step();
            arrived = arrived.max(stir(&pool, 70));
        }
        assert!(arrived > 2e-4, "no ring reached seven metres: {arrived}");
        assert!((pool.volume() + pool.seeped - before).abs() < before * 1e-5);
    }

    const STORM_CREST_M: f64 = 0.4;

    fn longest_step_s(cell_m: f64, depth_m: f64) -> f64 {
        cell_m / (2.0 * f64::from(GRAVITY) * depth_m).sqrt()
    }

    fn grown_ripple_m(cell_m: f64, step_s: f64) -> f32 {
        const RIPPLE: f32 = 1e-3;
        let mut pool = Pool::new([48, 48], cell_m as f32, step_s as f32, -10.0, |_| 0.0);
        for y in 0..48 {
            for x in 0..48 {
                let sign = if (x + y) % 2 == 0 { RIPPLE } else { -RIPPLE };
                let at = pool.index(x, y);
                pool.water[at] = Water { depth: DEPTH_CAP_M + sign, u: sign, v: sign, breaking: 0.0 };
            }
        }
        let mut worst = 0.0f32;
        for _ in 0..20 {
            pool.step();
            worst = (12..36).flat_map(|y| (12..36).map(move |x| (x, y))).map(|(x, y)| (pool.at(x, y).depth - DEPTH_CAP_M).abs()).fold(worst, f32::max);
        }
        worst / RIPPLE
    }

    #[test]
    fn every_tier_steps_below_the_limit_at_which_the_finest_ripple_grows() {
        for tier in ShoreTier::ALL {
            let longest = longest_step_s(tier.cell_m(), f64::from(DEPTH_CAP_M));
            let (below, above) = (grown_ripple_m(tier.cell_m(), longest * 0.95), grown_ripple_m(tier.cell_m(), longest * 1.05));
            assert!(below < 3.0, "{tier:?}: under the limit the ripple grew {below} times");
            assert!(above > 30.0, "{tier:?}: over the limit the ripple grew only {above} times, so the limit is somewhere else");
            let storm = longest_step_s(tier.cell_m(), f64::from(DEPTH_CAP_M) + STORM_CREST_M);
            assert!(tier.step_s() < f64::from(STABLE_SHARE) * storm, "{tier:?} steps {} s, the limit is {storm} s", tier.step_s());
        }
        assert!(SPEED_SHARE * 4.0 < 1.0, "four full faces may empty a cell in one step");
    }

    #[test]
    fn a_body_pushing_through_the_deepest_water_raises_no_column() {
        for tier in ShoreTier::ALL {
            let mut pool = Pool::new([48, 48], tier.cell_m() as f32, tier.step_s() as f32, -10.0, |_| 0.0);
            for water in &mut pool.water {
                water.depth = DEPTH_CAP_M;
            }
            pool.frame_s = pool.step_s * 2.0;
            pool.touches = vec![Touch { at: [0.0, 0.0], radius: 1.4, push: 3.0, along: [2.0, -1.5], ..Touch::default() }];
            let (steps, pushed) = ((4.0 / pool.step_s) as i32, (1.5 / pool.step_s) as i32);
            for step in 0..steps {
                if step == pushed {
                    pool.touches.clear();
                }
                pool.step();
            }
            let tallest = pool.water.iter().map(|water| water.depth).fold(0.0, f32::max);
            assert!(tallest.is_finite() && tallest < DEPTH_CAP_M + 2.5, "{tier:?} left a column of {tallest} m");
        }
    }

    #[derive(Clone, Copy, Debug)]
    struct Surf {
        arriving_m: f64,
        mean_reach_m: f64,
        highest_reach_m: f64,
        breaking_m: f64,
    }

    impl Surf {
        fn differs_from(&self, other: &Surf) -> f64 {
            let wave = other.arriving_m;
            let pairs = [(self.arriving_m, wave, wave), (self.mean_reach_m, other.mean_reach_m, wave), (self.highest_reach_m, other.highest_reach_m, wave), (self.breaking_m, other.breaking_m, other.breaking_m)];
            pairs.iter().map(|(a, b, scale)| ((a - b) / scale).abs()).fold(0.0, f64::max)
        }
    }

    fn surf(tier: ShoreTier, step_s: f64, slope: f32, amplitude: f32) -> Surf {
        const LENGTH_M: f64 = 40.0;
        const RUN_M: f32 = 30.0;
        const NUMBER: f32 = 0.42;
        let foot = (slope * RUN_M).min(DEPTH_CAP_M);
        let toe = RUN_M - foot / slope;
        let pace = (GRAVITY * foot).sqrt();
        let cells = (LENGTH_M / tier.cell_m()).round() as i32;
        let mut pool = Pool::new([cells, 1], tier.cell_m() as f32, step_s as f32, 0.0, |[x, _]| ((x - toe).max(0.0) * slope - foot).min(4.0));
        pool.inward = [1.0, 0.0];
        pool.sea = Box::new(move |time, at| amplitude * (time * 0.5).min(1.0) * (NUMBER * (at[0] - pace * time)).sin());
        let gauge = (12.5 / tier.cell_m()).round() as i32;
        let (steps, first) = ((30.0 / step_s).round() as i32, (10.0 / step_s).round() as i32);
        let (mut arriving, mut reach, mut highest, mut breaking) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for step in 0..steps {
            pool.step();
            assert!(pool.water.iter().all(|water| water.depth.is_finite() && water.depth < 8.0), "{tier:?} blew up on a beach of {slope}");
            if step < first {
                continue;
            }
            let edge = (0..cells).rev().find(|&x| pool.at(x, 0).depth > 0.003).unwrap_or(0);
            let top = f64::from(pool.swell(edge, 0));
            arriving += f64::from(pool.swell(gauge, 0)).powi(2);
            reach += top;
            highest = highest.max(top);
            breaking += pool.water.iter().filter(|water| water.breaking > 0.3).count() as f64 * tier.cell_m();
        }
        let counted = f64::from(steps - first);
        Surf { arriving_m: (arriving / counted).sqrt(), mean_reach_m: reach / counted, highest_reach_m: highest, breaking_m: breaking / counted }
    }

    #[test]
    fn medium_draws_the_surf_of_high_and_its_long_step_changes_little() {
        let of = |tier: ShoreTier, slope: f32, amplitude: f32| surf(tier, tier.step_s(), slope, amplitude);
        for (slope, amplitude) in [(0.08, 0.35), (0.12, 0.4)] {
            let (medium, high) = (of(ShoreTier::Medium, slope, amplitude), of(ShoreTier::High, slope, amplitude));
            assert!(medium.differs_from(&high) < 0.05, "beach {slope}: {medium:?} against {high:?}");
        }
        for (slope, amplitude) in [(0.08, 0.35), (0.12, 0.4), (0.2, 0.37), (0.35, 0.5)] {
            let (medium, short) = (of(ShoreTier::Medium, slope, amplitude), surf(ShoreTier::Medium, ShoreTier::High.step_s(), slope, amplitude));
            assert!(medium.differs_from(&short) < 0.03, "beach {slope}: {medium:?} against {short:?} at half the step");
        }
        let steepest = of(ShoreTier::Low, 0.35, 0.5);
        assert!(steepest.breaking_m > 1.0, "nothing broke on the steepest beach: {steepest:?}");
    }
}
