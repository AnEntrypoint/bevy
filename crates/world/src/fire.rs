use crate::breakage::fixed::{along, div_round, to_local, to_spot, unit, unturned};
use crate::breakage::pack::{Guess, put_bits, put_grid, put_int, put_ints, take_bits, take_grid, take_int, take_ints};
use crate::breakage::{Broken, Lay, PieceQ, extent, section, woody};
use crate::material;
use crate::place::{Shape, Spot, Triangle};
use crate::wind::WindQ;

pub const FIRE_DIMS: [usize; 3] = [8, 16, 8];
pub const FIRE_CELLS: usize = 1024;
pub const STEP_TICKS: u64 = 3;
pub const TORCH_HEAT: i32 = 1500;

const NX: usize = FIRE_DIMS[0];
const NY: usize = FIRE_DIMS[1];
const NZ: usize = FIRE_DIMS[2];
const HEAT_MAX: i32 = 1600;
const WET_MAX: i32 = 1400;
const SOAK: i32 = 900;
const WARM: i32 = 60;
const DRYING: i32 = 380;
const WOOD_FUEL: i32 = 60;
const LEAF_FUEL: i32 = 18;
const WOOD_FUEL_MAX: i32 = 1400;
const LEAF_FUEL_MAX: i32 = 260;
const LEAF_RATE: i32 = 9;
const SAMPLE_MM: i32 = 220;
const FAR: i32 = 1 << 22;
const SECTIONS: usize = 8;
const TOUCH_MM: i32 = 300;
const TOUCH_FLOW: i32 = 160;
const NEIGHBOURS: [(usize, i32); 6] = [(0, 1), (0, -1), (1, 1), (1, -1), (2, 1), (2, -1)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Emitter {
    pub at: Spot,
    pub radius_mm: i32,
    pub power: i32,
    pub leaf: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radiation {
    pub centre: Spot,
    pub radius_mm: i32,
    pub heat: i32,
}

#[derive(Clone, Copy)]
pub struct Stance<'a> {
    pub broken: &'a Broken,
    pub tick: u64,
}

#[derive(Clone, Copy)]
struct Stood {
    piece: usize,
    point: [i32; 3],
}

pub struct Standing<'a> {
    broken: Option<&'a Broken>,
    poses: Vec<PieceQ>,
    cells: Vec<Option<Stood>>,
    #[cfg(test)]
    work: tests::Work,
}

struct Contact {
    from: usize,
    to: usize,
    towards: [i32; 3],
}

struct Hull {
    lo: [i32; 3],
    hi: [i32; 3],
}

struct Rod {
    middle: [i32; 3],
    half: [i32; 3],
}

pub(crate) struct WoodCell {
    pub at: [i32; 2],
    pub area: i64,
    pub burnt: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Burn {
    lay: Lay,
    yaw_q16: i32,
    y0: i32,
    dy: i32,
    axis: [[i32; 3]; 2],
    reach: [i32; 2],
    leaf: Vec<bool>,
    burning: Vec<bool>,
    fuel: Vec<i32>,
    wet: Vec<i32>,
    heat: Vec<i32>,
    burnt: Vec<i32>,
}

impl<'a> Standing<'a> {
    pub fn new(stance: Option<Stance<'a>>) -> Standing<'a> {
        Standing {
            broken: stance.map(|s| s.broken),
            poses: stance.map_or_else(|| vec![PieceQ::STILL], |s| s.broken.poses(s.tick)),
            cells: vec![None; FIRE_CELLS],
            #[cfg(test)]
            work: tests::Work::default(),
        }
    }

    fn at(&mut self, burn: &Burn, at: usize) -> Stood {
        if let Some(stood) = self.cells[at] {
            return stood;
        }
        let rest = burn.point(at);
        let piece = self.broken.map_or(0, |broken| broken.piece_at(rest));
        let stood = Stood { piece, point: self.poses[piece].apply(rest) };
        self.cells[at] = Some(stood);
        stood
    }
}

impl Hull {
    fn around(cells: &[(usize, Stood)], wide: i32) -> Hull {
        let mut hull = Hull { lo: [i32::MAX; 3], hi: [i32::MIN; 3] };
        for (_, stood) in cells {
            for k in 0..3 {
                hull.lo[k] = hull.lo[k].min(stood.point[k] - wide);
                hull.hi[k] = hull.hi[k].max(stood.point[k] + wide);
            }
        }
        hull
    }

    fn holding(&self, cells: &[(usize, Stood)]) -> Vec<(usize, Stood)> {
        let holds = |p: [i32; 3]| (0..3).all(|k| (self.lo[k]..=self.hi[k]).contains(&p[k]));
        cells.iter().filter(|(_, stood)| holds(stood.point)).copied().collect()
    }
}

impl Rod {
    fn nearest(&self, p: [i32; 3]) -> [i32; 3] {
        let reach = square(self.half).max(1);
        let part = (0..3).map(|k| i64::from(p[k] - self.middle[k]) * i64::from(self.half[k])).sum::<i64>().clamp(-reach, reach);
        [0, 1, 2].map(|k| self.middle[k] + div_round(i64::from(self.half[k]) * part, reach) as i32)
    }

    fn gap2(&self, other: &Rod) -> i64 {
        let (mut here, mut there) = (self.middle, other.middle);
        for _ in 0..2 {
            there = other.nearest(here);
            here = self.nearest(there);
        }
        square(apart(here, there))
    }
}

fn apart(p: [i32; 3], q: [i32; 3]) -> [i32; 3] {
    [0, 1, 2].map(|k| q[k] - p[k])
}

fn square(v: [i32; 3]) -> i64 {
    v.map(|c| i64::from(c) * i64::from(c)).iter().sum()
}

fn carried(towards: [i32; 3], blown: [i32; 3], speed: i32) -> i32 {
    let push = along(towards, blown) * speed / 1024;
    if push > 0 { push / 2 } else { push / 4 }
}

impl Emitter {
    pub fn radiation(&self, wind: &WindQ) -> Radiation {
        let carried = |push: i32| push * wind.speed / 1024 * 3 / 2;
        Radiation {
            centre: Spot { place: self.at.place.moved(carried(wind.x), carried(wind.z)), height_mm: self.at.height_mm + 350 },
            radius_mm: 1300,
            heat: (self.power * 13 + 512) / 1024,
        }
    }
}

fn curve(axis: [i32; 3], t_q12: i64) -> i32 {
    let [a, b, c] = axis.map(i64::from);
    (a + (b * t_q12 + c * t_q12 * t_q12 / 4096) / 4096) as i32
}

fn stem(triangles: &[Triangle], lo: [i32; 3], hi: [i32; 3], y0: i32, span: i32) -> [[i32; 3]; 2] {
    let (low, high) = extent(woody(triangles)).map_or((lo[1], hi[1]), |(lo, hi)| (lo[1], hi[1]));
    let heights = [8, 50, 92].map(|part| low + (high - low) * part / 100);
    let bare = [(lo[0] + hi[0]) / 2, (lo[2] + hi[2]) / 2];
    let points = heights.map(|h| section(triangles, h, None).map_or(bare, |s| s.centre));
    let t = heights.map(|h| i64::from(h - y0) * 4096 / i64::from(span));
    [0, 1].map(|k| {
        let [p, q, r] = points.map(|at| i64::from(at[k]));
        let s01 = (q - p) * 4096 / (t[1] - t[0]).max(1);
        let s12 = (r - q) * 4096 / (t[2] - t[1]).max(1);
        let c = (s12 - s01) * 4096 / (t[2] - t[0]).max(1);
        let b = s01 - c * (t[0] + t[1]) / 4096;
        let a = p - b * t[0] / 4096 - c * t[0] * t[0] / (4096 * 4096);
        [a, b, c].map(|v| v.clamp(-i64::from(FAR), i64::from(FAR)) as i32)
    })
}

fn parts(at: usize) -> [usize; 3] {
    [at % NX, at / NX % NY, at / (NX * NY)]
}

fn samples(t: &Triangle, mut each: impl FnMut([i32; 3], i32)) {
    let mut corners = t.corners;
    corners.sort_unstable();
    let [a, b, c] = corners;
    let apart = |p: [i32; 3], q: [i32; 3]| (0..3).map(|k| (p[k] - q[k]).abs()).sum::<i32>();
    let longest = apart(a, b).max(apart(b, c)).max(apart(a, c));
    let n = ((longest + SAMPLE_MM / 2) / SAMPLE_MM).clamp(1, 24);
    let whole = if t.leaf { LEAF_FUEL } else { WOOD_FUEL };
    let amount = (whole / n).max(1);
    let mut put = |u: i32, v: i32| {
        let w = 3 * n - u - v;
        let at = [0, 1, 2].map(|k| {
            let sum = i64::from(a[k]) * i64::from(w) + i64::from(b[k]) * i64::from(u) + i64::from(c[k]) * i64::from(v);
            div_round(sum, i64::from(3 * n)) as i32
        });
        each(at, amount);
    };
    for i in 0..n {
        for j in 0..n - i {
            put(3 * i + 1, 3 * j + 1);
            if i + j < n - 1 {
                put(3 * i + 2, 3 * j + 2);
            }
        }
    }
}

impl Burn {
    pub fn new(shape: &Shape) -> Burn {
        let m = material::of(shape.material);
        let (lo, hi) = extent(shape.triangles.iter()).unwrap_or(([0; 3], [0; 3]));
        let y0 = lo[1];
        let dy = (hi[1] - lo[1] + 2 + NY as i32 - 1) / NY as i32;
        let mut burn = Burn {
            lay: if m.bole { Lay::of(&shape.triangles) } else { Lay::UPRIGHT },
            yaw_q16: shape.yaw_q16,
            y0,
            dy,
            axis: stem(&shape.triangles, lo, hi, y0, dy * NY as i32),
            reach: [1; 2],
            leaf: vec![false; FIRE_CELLS],
            burning: vec![false; FIRE_CELLS],
            fuel: vec![0; FIRE_CELLS],
            wet: vec![0; FIRE_CELLS],
            heat: vec![0; FIRE_CELLS],
            burnt: vec![0; FIRE_CELLS],
        };
        for p in shape.triangles.iter().flat_map(|t| t.corners) {
            let middle = burn.middle(p[1]);
            for (k, v) in [p[0], p[2]].into_iter().enumerate() {
                burn.reach[k] = burn.reach[k].max((v - middle[k]).abs() + 2);
            }
        }
        if m.flammability == 0 {
            return burn;
        }
        let mut wood = vec![0; FIRE_CELLS];
        for t in shape.triangles.iter() {
            samples(t, |p, amount| {
                if let Some(at) = burn.index(p) {
                    burn.fuel[at] = (burn.fuel[at] + amount).min(1 << 20);
                    if !t.leaf {
                        wood[at] = (wood[at] + amount).min(1 << 20);
                    }
                }
            });
        }
        for at in 0..FIRE_CELLS {
            if burn.fuel[at] == 0 {
                continue;
            }
            burn.leaf[at] = wood[at] * 2 < burn.fuel[at];
            if burn.leaf[at] {
                burn.fuel[at] = burn.fuel[at].min(LEAF_FUEL_MAX);
                burn.wet[at] = m.moisture >> 1;
            } else {
                burn.fuel[at] = (burn.fuel[at] + 120).min(WOOD_FUEL_MAX);
                burn.wet[at] = m.moisture;
            }
        }
        burn
    }

    fn span(&self) -> i32 {
        self.dy * NY as i32
    }

    fn middle(&self, y: i32) -> [i32; 2] {
        let t = i64::from(y - self.y0) * 4096 / i64::from(self.span());
        self.axis.map(|axis| curve(axis, t))
    }

    fn index(&self, p: [i32; 3]) -> Option<usize> {
        let j = (p[1] - self.y0).div_euclid(self.dy);
        if j < 0 || j >= NY as i32 {
            return None;
        }
        let middle = self.middle(p[1]);
        let [i, k] = [0, 1].map(|side| {
            let away = i64::from([p[0], p[2]][side] - middle[side]);
            let reach = i64::from(self.reach[side]);
            let root = (away.abs().min(reach) * (1 << 24) / reach).isqrt();
            let count = [NX, NZ][side] as i64;
            ((4096 + away.signum() * root) * count / 8192).min(count - 1) as usize
        });
        Some(i + NX * (j as usize + NY * k))
    }

    fn level_mm(&self, j: usize) -> i32 {
        self.y0 + ((2 * j as i32 + 1) * self.dy) / 2
    }

    fn point(&self, at: usize) -> [i32; 3] {
        let [i, j, k] = parts(at);
        let y = self.level_mm(j);
        let middle = self.middle(y);
        let away = |n: usize, count: usize, reach: i32| {
            let odd = 2 * n as i64 + 1 - count as i64;
            (odd * odd.abs() * i64::from(reach) / (count * count) as i64) as i32
        };
        [middle[0] + away(i, NX, self.reach[0]), y, middle[1] + away(k, NZ, self.reach[1])]
    }

    fn points(&self, stance: Option<Stance>) -> Vec<[i32; 3]> {
        let rest = (0..FIRE_CELLS).map(|at| self.point(at));
        let Some(Stance { broken, tick }) = stance else { return rest.collect() };
        let poses = broken.poses(tick);
        rest.map(|p| poses[broken.piece_at(p)].apply(p)).collect()
    }

    pub fn yaw_q16(&self) -> i32 {
        self.yaw_q16
    }

    pub fn lay(&self) -> &Lay {
        &self.lay
    }

    pub fn top_mm(&self) -> i32 {
        self.y0 + self.span() - 2
    }

    pub fn burning(&self) -> u32 {
        self.burning.iter().filter(|&&b| b).count() as u32
    }

    pub fn warm(&self) -> bool {
        self.heat.iter().any(|&h| h > WARM)
    }

    pub fn charred(&self) -> bool {
        self.burnt.iter().any(|&c| c > 0)
    }

    pub fn burnt_out(&self) -> bool {
        self.charred() && !self.warm()
    }

    pub(crate) fn burnt(&self, point: [i32; 3]) -> Option<i32> {
        let at = self.index(point)?;
        (self.fuel[at] > 0 || self.burnt[at] > 0).then_some(self.burnt[at])
    }

    pub fn char_at(&self, point: [i32; 3]) -> i32 {
        self.burnt(point).unwrap_or(0)
    }

    pub fn heat_at(&self, point: [i32; 3]) -> i32 {
        self.index(point).map_or(0, |at| self.heat[at])
    }

    pub(crate) fn wood_levels(&self) -> impl Iterator<Item = (i32, Vec<WoodCell>)> + '_ {
        (0..NY).map(move |j| {
            let cells = (0..NX * NZ)
                .map(|n| n % NX + NX * (j + NY * (n / NX)))
                .filter(|&at| !self.leaf[at] && (self.fuel[at] > 0 || self.burnt[at] > 0))
                .map(|at| {
                    let ([i, _, k], p) = (parts(at), self.point(at));
                    let width = |n: usize, count: usize| (2 * n as i64 + 1 - count as i64).abs();
                    WoodCell { at: [p[0], p[2]], area: width(i, NX) * width(k, NZ), burnt: self.burnt[at] }
                })
                .collect();
            (self.level_mm(j), cells)
        })
    }

    pub(crate) fn wood_sections(&self) -> Vec<(i32, Vec<WoodCell>)> {
        if !self.lay.is_lying() {
            return self.wood_levels().collect();
        }
        let cells: Vec<([i32; 3], WoodCell)> = self
            .wood_levels()
            .flat_map(|(y, cells)| cells.into_iter().map(move |cell| ([cell.at[0], y, cell.at[1]], cell)))
            .map(|(p, cell)| {
                let q = self.lay.inward(p);
                (q, WoodCell { at: [q[0], q[2]], ..cell })
            })
            .collect();
        let low = cells.iter().map(|(q, _)| q[1]).min().unwrap_or(0);
        let long = cells.iter().map(|(q, _)| q[1]).max().unwrap_or(0) - low + 1;
        let mut sections: Vec<(Vec<i64>, Vec<WoodCell>)> = (0..SECTIONS).map(|_| (Vec::new(), Vec::new())).collect();
        for (q, cell) in cells {
            let section = &mut sections[((q[1] - low) as i64 * SECTIONS as i64 / i64::from(long)) as usize];
            section.0.push(i64::from(q[1]));
            section.1.push(cell);
        }
        let filled = sections.into_iter().filter(|(levels, _)| !levels.is_empty());
        filled.map(|(levels, cells)| (div_round(levels.iter().sum(), levels.len() as i64) as i32, cells)).collect()
    }

    fn within(&self, shape: &Shape, stance: Option<Stance>, centre: Spot, radius_mm: i32, nearest: bool) -> Vec<usize> {
        let Some(c) = to_local(shape, centre) else { return Vec::new() };
        let reach = i64::from(radius_mm.max(0));
        let mut found = Vec::new();
        let mut near: Option<(i64, usize)> = None;
        for (at, p) in self.points(stance).into_iter().enumerate() {
            if self.fuel[at] == 0 {
                continue;
            }
            let away = (0..3).map(|k| (i64::from(p[k]) - i64::from(c[k])).pow(2)).sum::<i64>();
            if away < reach * reach {
                found.push(at);
            }
            if near.is_none_or(|(best, _)| away < best) {
                near = Some((away, at));
            }
        }
        if found.is_empty()
            && nearest
            && let Some((away, at)) = near
        {
            let slack = reach + i64::from(self.dy.max(self.reach[0] / 4).max(self.reach[1] / 4));
            if away < slack * slack {
                found.push(at);
            }
        }
        found
    }

    fn touched(&self, shape: &Shape, stance: Option<Stance>, centre: Spot, radius_mm: i32) -> Vec<usize> {
        let mut lit = vec![false; FIRE_CELLS];
        for at in self.within(shape, stance, centre, radius_mm, true) {
            lit[at] = true;
        }
        let poses = stance.map_or_else(|| vec![PieceQ::STILL], |s| s.broken.poses(s.tick));
        for (piece, middle) in to_local(shape, centre).into_iter().flat_map(|c| poses.iter().map(move |pose| pose.unapply(c)).enumerate()) {
            for n in 0..125 {
                let step = [n % 5 - 2, n / 5 % 5 - 2, n / 25 - 2];
                if step.iter().map(|s| s * s).sum::<i32>() > 4 {
                    continue;
                }
                let p = [0, 1, 2].map(|k| middle[k] + step[k] * radius_mm / 2);
                let bole = self.middle(p[1]);
                let is_beside = (p[0] - bole[0]).abs() > self.reach[0] || (p[2] - bole[1]).abs() > self.reach[1];
                if is_beside || stance.is_some_and(|s| s.broken.piece_at(p) != piece) {
                    continue;
                }
                let is_held = |at: usize| stance.is_none_or(|s| s.broken.piece_at(self.point(at)) == piece);
                if let Some(at) = self.index(p).filter(|&at| self.fuel[at] > 0 && is_held(at)) {
                    lit[at] = true;
                }
            }
        }
        (0..FIRE_CELLS).filter(|&at| lit[at]).collect()
    }

    pub fn heat(&mut self, shape: &Shape, centre: Spot, radius_mm: i32, heat: i32) -> u32 {
        self.heat_on(shape, None, centre, radius_mm, heat)
    }

    pub fn heat_on(&mut self, shape: &Shape, stance: Option<Stance>, centre: Spot, radius_mm: i32, heat: i32) -> u32 {
        let found = self.touched(shape, stance, centre, radius_mm);
        for &at in &found {
            self.heat[at] = (self.heat[at] + heat.clamp(0, HEAT_MAX)).min(HEAT_MAX);
            self.wet[at] = 0;
        }
        found.len() as u32
    }

    pub fn radiate(&mut self, shape: &Shape, stance: Option<Stance>, from: Radiation) -> u32 {
        let found = self.within(shape, stance, from.centre, from.radius_mm, false);
        for &at in &found {
            self.heat[at] = (self.heat[at] + from.heat.clamp(0, HEAT_MAX)).min(HEAT_MAX);
        }
        found.len() as u32
    }

    pub fn wet(&mut self, shape: &Shape, centre: Spot, radius_mm: i32) -> u32 {
        self.wet_on(shape, None, centre, radius_mm)
    }

    pub fn wet_on(&mut self, shape: &Shape, stance: Option<Stance>, centre: Spot, radius_mm: i32) -> u32 {
        let found = self.within(shape, stance, centre, radius_mm, true);
        for &at in &found {
            self.heat[at] = 0;
            self.burning[at] = false;
            self.wet[at] = (self.wet[at] + SOAK).min(WET_MAX);
        }
        found.len() as u32
    }

    pub fn step(&mut self, material: u8, wind: WindQ) -> u32 {
        self.step_on(material, wind, None)
    }

    pub fn step_on(&mut self, material: u8, wind: WindQ, stance: Option<Stance>) -> u32 {
        self.step_standing(material, wind, &mut Standing::new(stance))
    }

    fn contacts(&self, standing: &mut Standing) -> Vec<Contact> {
        if standing.poses.len() < 2 {
            return Vec::new();
        }
        let wide = TOUCH_MM + self.dy + 2;
        let pieces = standing.poses.len();
        let mut hot: Vec<Vec<(usize, Stood)>> = vec![Vec::new(); pieces];
        for at in (0..FIRE_CELLS).filter(|&at| self.heat[at] > WARM && (self.fuel[at] > 0 || self.burnt[at] > 0)) {
            let giver = standing.at(self, at);
            hot[giver.piece].push((at, giver));
        }
        if hot.iter().all(Vec::is_empty) {
            return Vec::new();
        }
        let mut wood: Vec<Vec<(usize, Stood)>> = vec![Vec::new(); pieces];
        for at in (0..FIRE_CELLS).filter(|&at| self.fuel[at] > 0) {
            let taker = standing.at(self, at);
            wood[taker.piece].push((at, taker));
        }
        let halves: Vec<[i32; 3]> = standing.poses.iter().map(|pose| pose.swung([0, self.dy / 2, 0])).collect();
        let rod = |stood: Stood| Rod { middle: stood.point, half: halves[stood.piece] };
        let mut meetings = Vec::new();
        for (giving, taking) in (0..pieces).flat_map(|giving| (0..pieces).map(move |taking| (giving, taking))).filter(|(giving, taking)| giving != taking) {
            let mut takers = Hull::around(&hot[giving], wide).holding(&wood[taking]);
            let givers = Hull::around(&takers, wide).holding(&hot[giving]);
            takers.sort_unstable_by_key(|&(at, stood)| (stood.point[0], at));
            for &(from, giver) in &givers {
                let first = takers.partition_point(|(_, taker)| taker.point[0] < giver.point[0] - wide);
                for &(to, taker) in takers[first..].iter().take_while(|(_, taker)| taker.point[0] <= giver.point[0] + wide) {
                    #[cfg(test)]
                    standing.work.pair();
                    let towards = apart(giver.point, taker.point);
                    if self.heat[to] >= self.heat[from] || square(towards) > i64::from(wide).pow(2) {
                        continue;
                    }
                    #[cfg(test)]
                    standing.work.gap();
                    let gap2 = rod(giver).gap2(&rod(taker));
                    if gap2 <= i64::from(TOUCH_MM).pow(2) {
                        meetings.push((gap2, from, to, towards));
                    }
                }
            }
        }
        meetings.sort_unstable();
        let mut has_met = vec![false; FIRE_CELLS];
        let mut contacts = Vec::new();
        for (_, from, to, towards) in meetings {
            if !has_met[from] && !has_met[to] {
                (has_met[from], has_met[to]) = (true, true);
                contacts.push(Contact { from, to, towards: unit(towards) });
            }
        }
        contacts
    }

    pub fn step_standing(&mut self, material: u8, wind: WindQ, standing: &mut Standing) -> u32 {
        self.burning.fill(false);
        if !self.warm() {
            return 0;
        }
        let m = material::of(material);
        let [x, z] = unturned(self.yaw_q16, [wind.x, wind.z]);
        let speed = wind.speed.clamp(0, 1024);
        let is_cut = standing.poses.len() > 1;
        let flows: Vec<[i32; 6]> = standing
            .poses
            .iter()
            .map(|pose| {
                let (up, blown) = (pose.unswung([0, 1024, 0]), pose.unswung([x, 0, z]));
                NEIGHBOURS.map(|(axis, sign)| {
                    let mut to = [0; 3];
                    to[axis] = sign * 1024;
                    let lift = along(to, up);
                    let rise = if lift > 0 { 64 * lift / 1024 } else { 20 * lift / 1024 };
                    40 + rise + carried(to, blown, speed)
                })
            })
            .collect();
        let mut next = self.heat.clone();
        for at in 0..FIRE_CELLS {
            if self.heat[at] <= WARM {
                continue;
            }
            let from = parts(at);
            let piece = if is_cut { standing.at(self, at).piece } else { 0 };
            for (n, (axis, sign)) in NEIGHBOURS.into_iter().enumerate() {
                let there = from[axis] as i32 + sign;
                if there < 0 || there >= FIRE_DIMS[axis] as i32 {
                    continue;
                }
                let stride = [1, NX, NX * NY][axis];
                let to = if sign > 0 { at + stride } else { at - stride };
                if self.fuel[to] == 0 && axis != 1 || is_cut && standing.at(self, to).piece != piece {
                    continue;
                }
                let flow = (self.heat[at] - self.heat[to]) * flows[piece][n] / 640;
                if flow > 0 {
                    next[to] += flow;
                    next[at] -= flow >> 1;
                }
            }
        }
        for Contact { from, to, towards } in self.contacts(standing) {
            let flow = (self.heat[from] - self.heat[to]) * (TOUCH_FLOW + carried(towards, [x, 0, z], speed)).clamp(0, 640) / 640;
            next[to] += flow;
            next[from] -= flow >> 1;
        }
        for at in 0..FIRE_CELLS {
            let mut h = next[at];
            if self.wet[at] > 0 && h > DRYING {
                let dry = self.wet[at].min(1 + ((h - DRYING) >> 5));
                self.wet[at] -= dry;
                h -= dry * 7;
            }
            let leaf = self.leaf[at];
            let (lights, most, warmth) =
                if leaf { (m.ignition - 140, LEAF_RATE, 48) } else { (m.ignition, 3 + (m.flammability >> 6), 66) };
            if self.wet[at] <= 0 && self.fuel[at] > 0 && h >= lights {
                let rate = self.fuel[at].min(most);
                let soot = if leaf { rate * 4 } else { (rate >> 1) + 2 };
                self.fuel[at] -= rate;
                self.burnt[at] = (self.burnt[at] + soot).min(255);
                h += rate * warmth * (128 + m.flammability) / 256;
                self.burning[at] = true;
            }
            self.heat[at] = (h - (h >> 4) - 3).clamp(0, HEAT_MAX);
        }
        self.burning()
    }

    fn power(&self, at: usize) -> i64 {
        match (self.burning[at], self.leaf[at]) {
            (false, _) => 0,
            (true, true) => i64::from(110 + LEAF_RATE * 12),
            (true, false) => i64::from((80 + (self.fuel[at] >> 3)).min(255)),
        }
    }

    pub fn emitters(&self, shape: &Shape, out: &mut Vec<Emitter>) {
        self.emitters_on(shape, None, out);
    }

    pub fn emitters_on(&self, shape: &Shape, stance: Option<Stance>, out: &mut Vec<Emitter>) {
        self.emitters_standing(shape, &mut Standing::new(stance), out);
    }

    pub fn emitters_standing(&self, shape: &Shape, standing: &mut Standing, out: &mut Vec<Emitter>) {
        for block in 0..FIRE_CELLS / 8 {
            let base = [block % (NX / 2) * 2, block / (NX / 2) % (NY / 2) * 2, block / (NX * NY / 4) * 2];
            let mut flames: Vec<(usize, Stood)> = (0..8)
                .map(|n| base[0] + (n & 1) + NX * (base[1] + (n >> 1 & 1) + NY * (base[2] + (n >> 2 & 1))))
                .filter(|&at| self.burning[at])
                .map(|at| (at, standing.at(self, at)))
                .collect();
            flames.sort_by_key(|(_, stood)| stood.piece);
            for flames in flames.chunk_by(|(_, one), (_, other)| one.piece == other.piece) {
                let (mut power, mut leafy, mut sum) = (0_i64, 0_i64, [0_i64; 3]);
                for &(at, stood) in flames {
                    let p = self.power(at);
                    power += p;
                    leafy += if self.leaf[at] { p } else { 0 };
                    for (total, v) in sum.iter_mut().zip(stood.point) {
                        *total += i64::from(v) * p;
                    }
                }
                out.push(Emitter {
                    at: to_spot(shape, sum.map(|v| div_round(v, power) as i32)),
                    radius_mm: (130 + (power * 1_000_000).isqrt() / 170).min(550) as i32,
                    power: (power * 1024 / 600).min(1024) as i32,
                    leaf: (leafy * 1024 / power) as i32,
                });
            }
        }
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        put_int(out, self.yaw_q16);
        put_ints(out, &[self.y0, if self.lay.is_lying() { -self.dy } else { self.dy }]);
        if self.lay.is_lying() {
            self.lay.encode(out);
        }
        put_ints(out, &self.axis[0]);
        put_ints(out, &self.axis[1]);
        put_ints(out, &self.reach);
        put_bits(out, &self.leaf);
        put_bits(out, &self.burning);
        for cells in [&self.fuel, &self.wet, &self.heat, &self.burnt] {
            let mask: Vec<bool> = cells.iter().map(|&v| v != 0).collect();
            put_bits(out, &mask);
            put_grid(out, cells, &mask, NX, Guess::Row);
        }
    }

    pub fn decode(input: &mut &[u8]) -> Option<Burn> {
        fn cells(input: &mut &[u8], most: i32) -> Option<Vec<i32>> {
            let mask = take_bits(input, FIRE_CELLS)?;
            take_grid(input, &mask, NX, Guess::Row, 0..=most)
        }
        let yaw_q16 = take_int(input, i32::MIN..=i32::MAX)?;
        let y0 = take_int(input, -FAR..=FAR)?;
        let dy = take_int(input, -FAR..=FAR).filter(|&dy| dy != 0)?;
        let lay = if dy < 0 { Lay::decode(input)? } else { Lay::UPRIGHT };
        Some(Burn {
            lay,
            yaw_q16,
            y0,
            dy: dy.abs(),
            axis: [take_ints(input, -FAR..=FAR)?, take_ints(input, -FAR..=FAR)?],
            reach: take_ints(input, 1..=2 * FAR)?,
            leaf: take_bits(input, FIRE_CELLS)?,
            burning: take_bits(input, FIRE_CELLS)?,
            fuel: cells(input, WOOD_FUEL_MAX)?,
            wet: cells(input, WET_MAX)?,
            heat: cells(input, HEAT_MAX)?,
            burnt: cells(input, 255)?,
        })
    }
}

#[cfg(test)]
mod tests;
