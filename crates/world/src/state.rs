use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::breakage::fixed::to_local;
use crate::breakage::{Blow, BlowKind, Broken, PieceQ, Split, Unmet, extent};
use crate::clock::WorldClock;
use crate::event::{Act, WorldEvent};
use crate::fire::{Burn, Emitter, FIRE_CELLS, Radiation, STEP_TICKS, Stance, Standing};
use crate::hash::{self, Fnv, mix3};
use crate::place::{BodyKey, CHUNK_MM, ChunkKey, Ground, Place, Shape, Shapes, Spot};
use crate::sand::{Cell, DEPTH_MAX_MM, RADIUS_MAX_MM, Sand, SandChunk};
use crate::walk::edge;
use crate::wind::{self, WindQ};
use crate::weather::{self, Front};
use crate::{flood, material, tide};

pub const SPREAD_MM: i32 = 8_000;
pub const LYING_MAX_MM: i32 = 30_000;
pub const BURNING_MAX: usize = 128;
pub const BODIES_MAX: usize = 8_192;
pub const NEW_BODY_BYTES_MAX: usize = 8 << 20;
pub const BODY_BYTES_MAX: usize = 10 << 20;
pub const DECODED_BYTES_MAX: usize = 4 << 20;
pub const AWAKE_MAX: usize = 64;
pub const FIRE_RADIUS_MAX_MM: u16 = 1_600;
pub const ENERGY_MAX: u8 = 160;
pub const REACH_MM: i32 = 40_000;
pub const EVENTS_PER_TICK_MAX: u32 = 16;

pub const SOFT_TAG: u64 = 3;

const SNAPSHOT_VERSION: u8 = 1;
const SPREAD_STEPS: i32 = 4;
const SPREAD_TICKS: u64 = STEP_TICKS * SPREAD_STEPS as u64;
const LIT_SUPPORT_TICKS: u64 = 16;
const HEAT_PER_POWER: i32 = 6;
const WIND_SUPPORT_TICKS: u64 = 64;
const REST_TICKS: u64 = 32;
const REST_BEAT: u64 = 8;
const FELLING_WIND: i32 = 640;
const SWEEP_TICKS: u64 = 64;
const SITE_TICKS: u64 = 256;
const IGNITED_MAX: usize = 8;
const GLOWS_MAX: usize = 12;
const ABLAZE_CELLS: u32 = 64;
const RAIN_FROM: i32 = 20;
const SPLASH_MM: i32 = 600;
const SPLASH_GROWTH_MM: i32 = 900;
const DROWN_MM: i32 = 400;
const WAVES_MM: i32 = 4_000;
const HEIGHT_MAX_MM: i32 = 100_000_000;
const FACES: u8 = 6;
const FACE_CHUNKS: i32 = 2_000_000_000 / CHUNK_MM;
const HOLDS_BROKEN: u8 = 1;
const HOLDS_BURN: u8 = 2;
const BANDS: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Clock,
    Sand(ChunkKey),
    Body(BodyKey),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happening {
    Chipped { body: BodyKey, blow: Blow },
    Cracked { body: BodyKey, blow: Blow },
    Split { body: BodyKey, split: Split },
    Fell { body: BodyKey, piece: u8 },
    Lit { body: BodyKey },
    BurntOut { body: BodyKey },
    Dug { at: Place, radius_mm: i32, depth_mm: i32 },
    Struck { body: BodyKey, point: [i16; 3], direction: [i8; 3], energy: u8 },
    Refused { actor: u16, seq: u32, why: Refusal },
}

#[derive(Clone, Debug)]
struct Site {
    shape: Shape,
    lo: [i32; 3],
    hi: [i32; 3],
    reach_mm: i32,
    unburnt: Arc<OnceLock<Burn>>,
}

#[derive(Clone, Debug, Default)]
struct Sites(BTreeMap<BodyKey, (Site, u64)>);

#[derive(Clone, Copy)]
struct Flame {
    lit: bool,
    warm: bool,
    charred: bool,
}

struct Hearth {
    body: BodyKey,
    root: Place,
    lying: bool,
    glows: Vec<Radiation>,
}

type Look = (Option<Arc<Broken>>, Option<Arc<Burn>>);

#[derive(Clone, Debug)]
struct Rest {
    bytes: Arc<[u8]>,
    leans: bool,
    fallen: bool,
    poses: Vec<PieceQ>,
}

#[derive(Clone, Debug)]
struct Outline {
    stand: Shape,
    low: i32,
    step: i32,
    bands: [[[i32; 2]; 2]; BANDS],
}

#[derive(Debug)]
struct Kept {
    look: Look,
    used: u64,
    bytes: usize,
}

#[derive(Debug, Default)]
struct Shown {
    kept: BTreeMap<BodyKey, Kept>,
    outlines: BTreeMap<BodyKey, Arc<Outline>>,
    bytes: usize,
    uses: u64,
    decodes: u64,
}

#[derive(Debug, Default)]
struct Decoded(Mutex<Shown>);

#[derive(Clone, Debug)]
pub struct LivingWorld {
    pub clock: WorldClock,
    pub front: Front,
    pub sand: Sand,
    broken: BTreeMap<BodyKey, Arc<Broken>>,
    burning: BTreeMap<BodyKey, Arc<Burn>>,
    resting: BTreeMap<BodyKey, Rest>,
    roots: BTreeMap<BodyKey, Place>,
    sizes: BTreeMap<BodyKey, usize>,
    body_bytes: usize,
    touched: BTreeMap<BodyKey, u64>,
    decoded: Decoded,
    hashes: BTreeMap<Part, u64>,
    stale: BTreeSet<BodyKey>,
    changed: BTreeSet<Part>,
    falling: BTreeMap<(BodyKey, u8), i32>,
    sites: Sites,
}

fn on_beat(tick: u64, body: BodyKey, every: u64) -> bool {
    tick.wrapping_add(body.0).is_multiple_of(every)
}

fn on_ground(at: Place) -> bool {
    at.face < FACES && Cell::of(at).on_face()
}

fn in_space(at: Spot) -> bool {
    on_ground(at.place) && (-HEIGHT_MAX_MM..=HEIGHT_MAX_MM).contains(&at.height_mm)
}

pub fn is_soft(body: BodyKey) -> bool {
    body.0 >> 56 == SOFT_TAG
}

pub fn soft_chunk(body: BodyKey) -> Option<ChunkKey> {
    let [i, j] = [32, 16].map(|shift| (body.0 >> shift & 0xffff) as i32);
    let chunk = ChunkKey { face: (body.0 >> 48 & 0xff) as u8, i, j };
    (is_soft(body) && chunk.face < FACES && i < FACE_CHUNKS && j < FACE_CHUNKS).then_some(chunk)
}

fn nearest_in(chunk: ChunkKey, to: Place) -> Place {
    let from = chunk.origin();
    Place { face: chunk.face, u: to.u.clamp(from.u, from.u + CHUNK_MM), v: to.v.clamp(from.v, from.v + CHUNK_MM) }
}

pub fn is_sane(act: &Act) -> bool {
    let radius = |mm: u16, most: i32| mm > 0 && i32::from(mm) <= most;
    match *act {
        Act::Dig { at, radius_mm, depth_mm } => {
            on_ground(at) && radius(radius_mm, RADIUS_MAX_MM) && depth_mm != 0 && i32::from(depth_mm).abs() <= DEPTH_MAX_MM
        }
        Act::Strike { body, direction, energy, .. } => {
            direction != [0; 3] && (1..=ENERGY_MAX).contains(&energy) && (!is_soft(body) || soft_chunk(body).is_some())
        }
        Act::Ignite { at, radius_mm, power } => in_space(at) && radius(radius_mm, i32::from(FIRE_RADIUS_MAX_MM)) && power > 0,
        Act::Douse { at, radius_mm } => in_space(at) && radius(radius_mm, i32::from(FIRE_RADIUS_MAX_MM)),
        Act::Front { kind } => usize::from(kind) < weather::FRONTS.len(),
    }
}

fn in_order(events: &[WorldEvent], tick: u64) -> Vec<WorldEvent> {
    let mut due: Vec<((u16, u32), Vec<u8>, WorldEvent)> = events
        .iter()
        .filter(|event| event.tick == tick && is_sane(&event.act))
        .map(|event| {
            let mut bytes = Vec::new();
            event.encode(&mut bytes);
            ((event.actor, event.seq), bytes, *event)
        })
        .collect();
    due.sort_unstable_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    due.dedup_by_key(|event| event.0);
    due.into_iter().map(|event| event.2).collect()
}

impl Site {
    fn of(shape: Shape) -> Option<Site> {
        let (lo, hi) = extent(shape.triangles.iter())?;
        let [x, z] = [0, 2].map(|k| i64::from(lo[k].unsigned_abs().max(hi[k].unsigned_abs())));
        let reach_mm = (x * x + z * z).isqrt() as i32;
        Some(Site { shape, lo, hi, reach_mm, unburnt: Arc::default() })
    }

    fn burns(&self) -> bool {
        material::of(self.shape.material).flammability > 0
    }

    fn fresh_burn(&self) -> Burn {
        self.unburnt.get_or_init(|| Burn::new(&self.shape)).clone()
    }

    fn point(&self, dice: u32) -> [i32; 3] {
        [0, 1, 2].map(|k| {
            let share = i64::from(dice >> (10 * k) & 1023);
            self.lo[k] + ((i64::from(self.hi[k]) - i64::from(self.lo[k])) * share / 1023) as i32
        })
    }
}

impl Sites {
    fn get(&mut self, shapes: &dyn Shapes, body: BodyKey, tick: u64) -> Option<Site> {
        if let Some((site, used)) = self.0.get_mut(&body) {
            *used = tick;
            return Some(site.clone());
        }
        let site = Site::of(shapes.shape(body)?)?;
        self.0.insert(body, (site.clone(), tick));
        Some(site)
    }
}

impl Flame {
    fn of(burn: &Burn) -> Flame {
        Flame { lit: burn.burning() > 0, warm: burn.warm(), charred: burn.charred() }
    }

    fn tell(self, body: BodyKey, burn: &Burn, out: &mut Vec<Happening>) {
        let now = Flame::of(burn);
        if now.lit && !self.lit && !self.charred {
            out.push(Happening::Lit { body });
        }
        if self.warm && !now.warm && now.charred {
            out.push(Happening::BurntOut { body });
        }
    }
}

fn follow(falling: &mut BTreeMap<(BodyKey, u8), i32>, body: BodyKey, broken: &Broken, tick: u64) {
    for (index, piece) in broken.pieces().iter().enumerate() {
        let pose = piece.pose_at(tick);
        if pose.moving {
            falling.entry((body, index as u8)).or_insert(pose.angle_q16);
        }
    }
}

fn collapsed(broken: &Broken) -> bool {
    broken.pieces().iter().any(|piece| piece.fall.is_some())
}

fn may_lean(broken: Option<&Broken>, burn: Option<&Burn>) -> bool {
    match broken {
        Some(broken) => broken.pieces().len() == 1 && material::of(broken.material()).bole,
        None => burn.is_some_and(Burn::charred),
    }
}

fn is_cold(burn: Option<&Burn>) -> bool {
    burn.is_none_or(|burn| !burn.warm() && burn.charred())
}

fn encode_body(root: Place, broken: Option<&Broken>, burn: Option<&Burn>) -> Vec<u8> {
    let mut out = vec![u8::from(broken.is_some()) * HOLDS_BROKEN | u8::from(burn.is_some()) * HOLDS_BURN, root.face];
    out.extend_from_slice(&root.u.to_le_bytes());
    out.extend_from_slice(&root.v.to_le_bytes());
    if let Some(broken) = broken {
        broken.encode(&mut out);
    }
    if let Some(burn) = burn {
        burn.encode(&mut out);
    }
    out
}

fn decode_body(body: BodyKey, bytes: &[u8]) -> Option<(Place, Look)> {
    let input = &mut &bytes[..];
    let [holds, face] = take(input)?;
    let root = Place { face, u: i32::from_le_bytes(take(input)?), v: i32::from_le_bytes(take(input)?) };
    if !(1..=3).contains(&holds) || !on_ground(root) {
        return None;
    }
    let broken = if holds & HOLDS_BROKEN > 0 { Some(Arc::new(Broken::decode(input).filter(|broken| broken.key() == body)?)) } else { None };
    let burn = if holds & HOLDS_BURN > 0 { Some(Arc::new(Burn::decode(input)?)) } else { None };
    input.is_empty().then_some((root, (broken, burn)))
}

impl Rest {
    fn of(bytes: Arc<[u8]>, broken: Option<&Broken>, burn: Option<&Burn>, tick: u64) -> Rest {
        let poses = broken.map(|broken| broken.poses(tick)).unwrap_or_default();
        Rest { bytes, leans: may_lean(broken, burn), fallen: broken.is_some_and(collapsed), poses }
    }

    fn holds(&self, part: u8) -> bool {
        self.bytes[0] & part > 0
    }
}

impl Outline {
    fn of(shape: Shape) -> Option<Outline> {
        let wood = || shape.triangles.iter().filter(|triangle| !triangle.leaf);
        let (lo, hi) = extent(wood())?;
        let (low, step) = (lo[1], (hi[1] - lo[1]) / BANDS as i32 + 1);
        let mut bands = [[[i32::MAX, i32::MIN]; 2]; BANDS];
        for triangle in wood() {
            let level = |corner: &[i32; 3]| ((corner[1] - low) / step) as usize;
            let (first, last) = triangle.corners.iter().map(level).fold((BANDS - 1, 0), |(first, last), at| (first.min(at), last.max(at)));
            for band in &mut bands[first..=last] {
                for corner in &triangle.corners {
                    for (range, k) in band.iter_mut().zip([0, 2]) {
                        *range = [range[0].min(corner[k]), range[1].max(corner[k])];
                    }
                }
            }
        }
        Some(Outline { stand: Shape { triangles: Arc::from([]), ..shape }, low, step, bands })
    }

    fn meets(&self, pose: &PieceQ, at: [i32; 3], around_mm: i32) -> bool {
        let centre = pose.unapply(at);
        let meets = |range: [i32; 2], k: usize| range[1] >= centre[k] - around_mm && range[0] <= centre[k] + around_mm;
        self.bands.iter().zip(0..).any(|([x, z], n)| {
            let low = self.low + self.step * n;
            meets([low, low + self.step], 1) && meets(*x, 0) && meets(*z, 2)
        })
    }
}

fn weight(look: &Look) -> usize {
    let regions = look.0.iter().flat_map(|broken| broken.regions());
    let grids: usize = regions.map(|region| 2 * (region.depth.len() + region.carve.len()) + 16 * region.dims[1] * region.dims[0].max(region.dims[2])).sum();
    1024 + grids + if look.1.is_some() { 18 * FIRE_CELLS } else { 0 }
}

impl Clone for Decoded {
    fn clone(&self) -> Decoded {
        let outlines = self.0.lock().unwrap_or_else(PoisonError::into_inner).outlines.clone();
        Decoded(Mutex::new(Shown { outlines, ..Shown::default() }))
    }
}

impl Decoded {
    fn outline(&self, body: BodyKey, shapes: &dyn Shapes) -> Option<Arc<Outline>> {
        let known = self.0.lock().unwrap_or_else(PoisonError::into_inner).outlines.get(&body).cloned();
        if known.is_some() {
            return known;
        }
        let made = Arc::new(Outline::of(shapes.shape(body)?)?);
        self.0.lock().unwrap_or_else(PoisonError::into_inner).outlines.insert(body, made.clone());
        Some(made)
    }

    fn show(&self, body: BodyKey, rest: &Rest) -> Option<Look> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let shown = &mut *guard;
        shown.uses += 1;
        if let Some(kept) = shown.kept.get_mut(&body) {
            kept.used = shown.uses;
            return Some(kept.look.clone());
        }
        let (_, look) = decode_body(body, &rest.bytes)?;
        shown.decodes += 1;
        let bytes = weight(&look);
        while shown.bytes + bytes > DECODED_BYTES_MAX {
            let Some(oldest) = shown.kept.iter().min_by_key(|(_, kept)| kept.used).map(|(body, _)| *body) else { break };
            shown.drop_look(oldest);
        }
        shown.bytes += bytes;
        shown.kept.insert(body, Kept { look: look.clone(), used: shown.uses, bytes });
        Some(look)
    }

    fn forget(&mut self, body: BodyKey) {
        let shown = self.0.get_mut().unwrap_or_else(PoisonError::into_inner);
        shown.drop_look(body);
        shown.outlines.remove(&body);
    }
}

impl Shown {
    fn drop_look(&mut self, body: BodyKey) {
        self.bytes -= self.kept.remove(&body).map_or(0, |kept| kept.bytes);
    }
}

fn rain_on(burn: &mut Burn, body: BodyKey, site: &Site, stance: Option<Stance>, rain: i32, tick: u64) {
    if rain < RAIN_FROM {
        return;
    }
    let radius = SPLASH_MM + SPLASH_GROWTH_MM * rain / 1024;
    for n in 0..1 + rain * 3 / 1024 {
        let dice = mix3(body.0 as i32, (body.0 >> 32) as i32, (tick as i32).wrapping_mul(4).wrapping_add(n));
        let point = site.point(dice);
        let pose = stance.map_or(PieceQ::STILL, |s| s.broken.pieces()[s.broken.piece_at(point)].pose_at(s.tick));
        burn.wet_on(&site.shape, stance, pose.spot(&site.shape, point), radius);
    }
}

fn lies(broken: &Broken, tick: u64) -> bool {
    broken.pieces().iter().any(|piece| piece.fall.is_some() && piece.fell_tick.is_some_and(|fell| fell < tick))
}

impl Hearth {
    fn around(&self) -> Option<(Place, i32)> {
        let first = self.glows.first()?.centre.place;
        if !self.lying {
            return Some((self.root, SPREAD_MM));
        }
        let middle = |of: fn(&Place) -> i32| {
            let (lo, hi) = self.glows.iter().map(|glow| of(&glow.centre.place)).fold((i32::MAX, i32::MIN), |(lo, hi), at| (lo.min(at), hi.max(at)));
            (lo + (hi - lo) / 2, i64::from(hi - lo))
        };
        let ((u, wide), (v, long)) = (middle(|place| place.u), middle(|place| place.v));
        let widest = self.glows.iter().map(|glow| glow.radius_mm).max().unwrap_or(0);
        Some((Place { face: first.face, u, v }, ((wide * wide + long * long).isqrt() / 2) as i32 + 2 + widest))
    }

    fn seen_on(&self, face: u8) -> Vec<Radiation> {
        let seen = |glow: &Radiation| {
            let place = if glow.centre.place.face == face { glow.centre.place } else { edge::seen_from(glow.centre.place, face)? };
            Some(Radiation { centre: Spot { place, ..glow.centre }, ..*glow })
        };
        self.glows.iter().filter_map(seen).collect()
    }
}

fn nearest_glows(glows: &[Radiation], site: &Site, fallen: bool) -> Vec<Radiation> {
    let root = site.shape.root;
    let reach = site.reach_mm + if fallen { site.hi[1].max(0) } else { 0 };
    let mut found: Vec<(i64, usize)> = glows
        .iter()
        .enumerate()
        .filter_map(|(index, glow)| {
            let away = root.place.distance2(&glow.centre.place);
            let most = i64::from(reach) + i64::from(glow.radius_mm);
            let rise = glow.centre.height_mm - root.height_mm;
            let level = fallen || (rise + glow.radius_mm >= site.lo[1] && rise - glow.radius_mm <= site.hi[1]);
            (away <= most * most && level).then_some((away, index))
        })
        .collect();
    found.sort_unstable();
    found.truncate(GLOWS_MAX);
    found.into_iter().map(|(_, index)| glows[index]).collect()
}

impl LivingWorld {
    pub fn new(seed: u64) -> LivingWorld {
        LivingWorld {
            clock: WorldClock { seed, tick: 0 },
            front: Front::default(),
            sand: Sand::new(),
            broken: BTreeMap::new(),
            burning: BTreeMap::new(),
            resting: BTreeMap::new(),
            roots: BTreeMap::new(),
            sizes: BTreeMap::new(),
            body_bytes: 0,
            touched: BTreeMap::new(),
            decoded: Decoded::default(),
            hashes: BTreeMap::new(),
            stale: BTreeSet::new(),
            changed: BTreeSet::new(),
            falling: BTreeMap::new(),
            sites: Sites::default(),
        }
    }

    pub fn step(&mut self, events: &[WorldEvent], ground: &dyn Ground, shapes: &dyn Shapes) -> Vec<Happening> {
        let mut out = Vec::new();
        let tick = self.clock.tick;
        let smouldering: Vec<BodyKey> = self.fires().map(|(body, _)| body).collect();
        let leaning = self.due_to_sag();
        for event in in_order(events, tick) {
            self.apply(&event, ground, shapes, &mut out);
        }
        self.sand.settle(ground);
        self.burn(&smouldering, ground, shapes, &mut out);
        self.sag(&leaning, ground, shapes, &mut out);
        self.watch_falls(&mut out);
        self.sweep(&smouldering, shapes);
        if tick.is_multiple_of(SITE_TICKS) {
            self.sites.0.retain(|_, (_, used)| *used + SITE_TICKS >= tick);
        }
        self.clock.tick += 1;
        self.refresh();
        if self.clock.tick.is_multiple_of(REST_BEAT) {
            self.lay_down(REST_TICKS);
        }
        out
    }

    pub fn has_bodies(&self) -> bool {
        !self.roots.is_empty()
    }

    pub fn bodies(&self) -> impl Iterator<Item = (BodyKey, Place)> + '_ {
        self.roots.iter().map(|(body, root)| (*body, *root))
    }

    pub fn is_broken(&self, body: BodyKey) -> bool {
        self.broken.contains_key(&body) || self.resting.get(&body).is_some_and(|rest| rest.holds(HOLDS_BROKEN))
    }

    pub fn is_burnt(&self, body: BodyKey) -> bool {
        self.burning.contains_key(&body) || self.resting.get(&body).is_some_and(|rest| rest.holds(HOLDS_BURN))
    }

    pub fn has_fallen(&self, body: BodyKey) -> bool {
        match self.resting.get(&body) {
            Some(rest) => rest.fallen,
            None => self.broken.get(&body).is_some_and(|broken| collapsed(broken)),
        }
    }

    pub fn broken(&self, body: BodyKey) -> Option<Arc<Broken>> {
        self.is_broken(body).then(|| self.look(body).0).flatten()
    }

    pub fn burn_of(&self, body: BodyKey) -> Option<Arc<Burn>> {
        self.is_burnt(body).then(|| self.look(body).1).flatten()
    }

    pub fn fires(&self) -> impl Iterator<Item = (BodyKey, &Burn)> + '_ {
        self.burning.iter().map(|(body, burn)| (*body, &**burn)).filter(|(_, burn)| burn.warm() || !burn.charred())
    }

    pub fn is_clear_of(&self, body: BodyKey, shapes: &dyn Shapes, at: Spot, around_mm: i32) -> bool {
        let (Some(rest), Some(root)) = (self.resting.get(&body), self.roots.get(&body)) else { return false };
        if rest.poses.is_empty() {
            return false;
        }
        if root.face != at.place.face {
            return true;
        }
        let Some(outline) = self.decoded.outline(body, shapes) else { return false };
        to_local(&outline.stand, at).is_some_and(|at| !rest.poses.iter().any(|pose| outline.meets(pose, at, around_mm)))
    }

    pub fn resting_poses(&self, body: BodyKey) -> Option<&[PieceQ]> {
        self.resting.get(&body).map(|rest| rest.poses.as_slice())
    }

    pub fn decodes(&self) -> u64 {
        self.decoded.0.lock().unwrap_or_else(PoisonError::into_inner).decodes
    }

    pub fn resting(&self) -> usize {
        self.resting.len()
    }

    pub fn needs(&self) -> Vec<BodyKey> {
        let wanted: BTreeSet<BodyKey> = self.fires().map(|(body, _)| body).chain(self.due_to_sag()).collect();
        wanted.into_iter().collect()
    }

    pub fn act_reach(act: &Act) -> Option<(Place, i32)> {
        match *act {
            Act::Ignite { at, radius_mm, .. } | Act::Douse { at, radius_mm } => Some((at.place, i32::from(radius_mm) + SPREAD_MM + LYING_MAX_MM)),
            _ => None,
        }
    }

    pub fn fire_reaches(&self) -> Vec<(Place, i32)> {
        let reach = |body: BodyKey| SPREAD_MM + LYING_MAX_MM + if self.has_fallen(body) { LYING_MAX_MM } else { 0 };
        self.fires().filter_map(|(body, _)| Some((*self.roots.get(&body)?, reach(body)))).collect()
    }

    pub fn refusal(&self, act: &Act, shapes: &dyn Shapes) -> Option<Refusal> {
        match *act {
            Act::Strike { body, .. } if is_soft(body) => None,
            Act::Strike { body, point, direction, .. } => {
                let full = || {
                    let (broken, shape) = self.broken(body).zip(shapes.shape(body))?;
                    broken.is_full_at(&shape, point.map(i32::from), direction.map(i32::from)).then_some(Refusal::Full)
                };
                if self.takes(body) { full() } else { Some(Refusal::Full) }
            }
            Act::Ignite { at, radius_mm, .. } => {
                let mut why = None;
                for (body, _) in Self::bodies_about(shapes, at, i32::from(radius_mm)) {
                    if shapes.shape(body).is_some_and(|shape| material::of(shape.material).flammability > 0) {
                        why = Some(self.fire_refusal(body)?);
                    }
                }
                why
            }
            _ => None,
        }
    }

    fn takes(&self, body: BodyKey) -> bool {
        if self.roots.contains_key(&body) {
            return self.body_bytes < BODY_BYTES_MAX;
        }
        self.roots.len() < BODIES_MAX && self.body_bytes < NEW_BODY_BYTES_MAX
    }

    fn fire_refusal(&self, body: BodyKey) -> Option<Refusal> {
        if !self.takes(body) {
            return Some(Refusal::Full);
        }
        let warm = self.burning.get(&body).is_some_and(|burn| burn.warm());
        (!warm && self.burning.values().filter(|burn| burn.warm()).count() >= BURNING_MAX).then_some(Refusal::TooManyFires)
    }

    fn look(&self, body: BodyKey) -> Look {
        match self.resting.get(&body) {
            Some(rest) => self.decoded.show(body, rest).unwrap_or_default(),
            None => (self.broken.get(&body).cloned(), self.burning.get(&body).cloned()),
        }
    }

    fn wake(&mut self, body: BodyKey) {
        if !self.resting.contains_key(&body) {
            return;
        }
        let (broken, burn) = self.look(body);
        self.decoded.forget(body);
        self.resting.remove(&body);
        self.broken.extend(broken.map(|broken| (body, broken)));
        self.burning.extend(burn.map(|burn| (body, burn)));
        self.touched.insert(body, self.clock.tick);
    }

    fn is_falling(&self, body: BodyKey) -> bool {
        self.falling.range((body, 0)..=(body, u8::MAX)).next().is_some()
    }

    fn lay_down(&mut self, after: u64) {
        let awake: BTreeSet<BodyKey> = self.broken.keys().chain(self.burning.keys()).copied().collect();
        let mut calm: Vec<(u64, BodyKey)> = awake
            .into_iter()
            .filter(|body| !self.is_falling(*body) && is_cold(self.burning.get(body).map(|burn| &**burn)))
            .map(|body| (self.touched.get(&body).copied().unwrap_or(0), body))
            .collect();
        calm.sort_unstable();
        let extra = calm.len().saturating_sub(AWAKE_MAX);
        for (index, (touched, body)) in calm.into_iter().enumerate() {
            if index >= extra && touched + after > self.clock.tick {
                continue;
            }
            if self.broken.get(&body).is_some_and(|broken| broken.moving(self.clock.tick)) {
                continue;
            }
            let bytes = self.encode_part(Part::Body(body));
            let (broken, burn) = (self.broken.remove(&body), self.burning.remove(&body));
            self.resting.insert(body, Rest::of(bytes.into(), broken.as_deref(), burn.as_deref(), self.clock.tick));
            self.touched.remove(&body);
        }
    }

    fn wind_at(&self, site: &Site) -> WindQ {
        wind::at(self.clock, self.front, site.shape.root.place)
    }

    fn apply(&mut self, event: &WorldEvent, ground: &dyn Ground, shapes: &dyn Shapes, out: &mut Vec<Happening>) {
        let refused = match event.act {
            Act::Dig { at, radius_mm, depth_mm } => {
                let (radius_mm, depth_mm) = (i32::from(radius_mm), i32::from(depth_mm));
                self.sand.dig(ground, at, radius_mm, depth_mm);
                out.push(Happening::Dug { at, radius_mm, depth_mm });
                None
            }
            Act::Strike { body, point, direction, energy } if is_soft(body) => {
                out.push(Happening::Struck { body, point, direction, energy });
                None
            }
            Act::Strike { body, point, direction, energy } => {
                self.strike(body, point.map(i32::from), direction.map(i32::from), i32::from(energy), ground, shapes, out)
            }
            Act::Ignite { at, radius_mm, power } => self.ignite(at, i32::from(radius_mm), i32::from(power) * HEAT_PER_POWER, shapes),
            Act::Douse { at, radius_mm } => {
                self.douse(at, i32::from(radius_mm), shapes, out);
                None
            }
            Act::Front { kind } => {
                self.front = self.front.turned(kind, self.clock);
                None
            }
        };
        out.extend(refused.map(|why| Happening::Refused { actor: event.actor, seq: event.seq, why }));
    }

    #[allow(clippy::too_many_arguments)]
    fn strike(
        &mut self,
        body: BodyKey,
        point: [i32; 3],
        direction: [i32; 3],
        energy: i32,
        ground: &dyn Ground,
        shapes: &dyn Shapes,
        out: &mut Vec<Happening>,
    ) -> Option<Refusal> {
        let tick = self.clock.tick;
        let Some(site) = self.sites.get(shapes, body, tick) else { return Some(Refusal::Unknown) };
        if !self.takes(body) {
            return Some(Refusal::Full);
        }
        self.wake(body);
        let wind = self.wind_at(&site);
        let known = self.broken.remove(&body);
        let held = known.is_some();
        let mut shared = known.unwrap_or_else(|| Arc::new(Broken::new(body, site.shape.material)));
        let broken = Arc::make_mut(&mut shared);
        let burn = self.burning.get(&body).map(|burn| &**burn);
        let struck = broken.try_strike(&site.shape, burn, point, direction, energy, tick, wind);
        let landed = struck.is_ok();
        let missed = struck.err().map(|unmet| match unmet {
            Unmet::Full => Refusal::Full,
            Unmet::Missed => Refusal::Missed,
        });
        if let Ok(blow) = struck {
            let split = blow.split;
            out.push(match blow.kind {
                BlowKind::Chip => Happening::Chipped { body, blow },
                BlowKind::Crack | BlowKind::Break => Happening::Cracked { body, blow },
            });
            if let Some(split) = split {
                broken.land(&split, &site.shape, ground);
                follow(&mut self.falling, body, broken, tick);
                out.push(Happening::Split { body, split });
            }
        }
        if held || landed {
            self.broken.insert(body, shared);
            self.roots.insert(body, site.shape.root.place);
            self.stale.insert(body);
        }
        missed
    }

    fn bodies_near(shapes: &dyn Shapes, at: Place, radius_mm: i32) -> Vec<BodyKey> {
        let mut found = shapes.near(at, radius_mm);
        found.sort_unstable();
        found.dedup();
        found
    }

    fn bodies_about(shapes: &dyn Shapes, at: Spot, radius_mm: i32) -> Vec<(BodyKey, Spot)> {
        std::iter::once(at.place)
            .chain(edge::neighbours(at.place, radius_mm + LYING_MAX_MM))
            .flat_map(|place| Self::bodies_near(shapes, place, radius_mm).into_iter().map(move |body| (body, Spot { place, ..at })))
            .collect()
    }

    fn ignite(&mut self, at: Spot, radius_mm: i32, heat: i32, shapes: &dyn Shapes) -> Option<Refusal> {
        let tick = self.clock.tick;
        let (mut lit, mut refused) = (0, None);
        for (body, at) in Self::bodies_about(shapes, at, radius_mm) {
            if lit == IGNITED_MAX {
                break;
            }
            let Some(site) = self.sites.get(shapes, body, tick).filter(Site::burns) else { continue };
            if let Some(why) = self.fire_refusal(body) {
                refused = Some(why);
                continue;
            }
            self.wake(body);
            let held = self.burning.remove(&body);
            let known = held.is_some();
            let mut burn = held.unwrap_or_else(|| Arc::new(site.fresh_burn()));
            let stance = self.broken.get(&body).map(|broken| Stance { broken, tick });
            let warmed = Arc::make_mut(&mut burn).heat_on(&site.shape, stance, at, radius_mm, heat) > 0;
            if known || warmed {
                self.burning.insert(body, burn);
                self.roots.insert(body, site.shape.root.place);
            }
            if warmed {
                self.stale.insert(body);
                lit += 1;
            }
        }
        refused.filter(|_| lit == 0)
    }

    fn douse(&mut self, at: Spot, radius_mm: i32, shapes: &dyn Shapes, out: &mut Vec<Happening>) {
        let tick = self.clock.tick;
        for (body, at) in Self::bodies_about(shapes, at, radius_mm) {
            if !self.is_burnt(body) {
                continue;
            }
            let Some(site) = self.sites.get(shapes, body, tick) else { continue };
            self.wake(body);
            let Some(burn) = self.burning.get_mut(&body) else { continue };
            let before = Flame::of(burn);
            let stance = self.broken.get(&body).map(|broken| Stance { broken, tick });
            if Arc::make_mut(burn).wet_on(&site.shape, stance, at, radius_mm) > 0 {
                before.tell(body, burn, out);
                self.stale.insert(body);
            }
        }
    }

    fn burn(&mut self, bodies: &[BodyKey], ground: &dyn Ground, shapes: &dyn Shapes, out: &mut Vec<Happening>) {
        let tick = self.clock.tick;
        let mut sources: Vec<Hearth> = Vec::new();
        for &body in bodies.iter().filter(|body| on_beat(tick, **body, STEP_TICKS)) {
            if !self.burning.get(&body).is_some_and(|burn| burn.warm()) {
                continue;
            }
            let Some(site) = self.sites.get(shapes, body, tick) else { continue };
            let Some(mut shared) = self.burning.remove(&body) else { continue };
            let burn = Arc::make_mut(&mut shared);
            let before = Flame::of(burn);
            let wind = self.wind_at(&site);
            let stance = self.broken.get(&body).map(|broken| Stance { broken, tick });
            let mut standing = Standing::new(stance);
            burn.step_standing(site.shape.material, wind, &mut standing);
            before.tell(body, burn, out);
            let stepped = Flame::of(burn);
            let rain = (weather::at(self.clock, self.front, site.shape.root.place).rain * 1024.0) as i32;
            rain_on(burn, body, &site, stance, rain, tick);
            let mut emitters = Vec::new();
            burn.emitters_standing(&site.shape, &mut standing, &mut emitters);
            self.drown(burn, &site, stance, &mut emitters, ground);
            stepped.tell(body, burn, out);
            self.burning.insert(body, shared);
            self.stale.insert(body);
            if on_beat(tick, body, SPREAD_TICKS) && !emitters.is_empty() {
                let root = site.shape.root.place;
                let lying = self.broken.get(&body).is_some_and(|broken| lies(broken, tick));
                let within = |glow: &Radiation| {
                    let most = i64::from(LYING_MAX_MM + SPREAD_MM - glow.radius_mm);
                    !lying || root.distance2(&glow.centre.place) <= most * most
                };
                let glows = emitters.iter().map(|emitter| emitter.radiation(&wind)).filter(within).collect();
                sources.push(Hearth { body, root, lying, glows });
            }
        }
        for source in sources {
            self.spread(&source, shapes);
        }
    }

    fn drown(&self, burn: &mut Burn, site: &Site, stance: Option<Stance>, emitters: &mut Vec<Emitter>, ground: &dyn Ground) {
        let high = tide::level_mm(self.clock) + WAVES_MM;
        emitters.retain(|emitter| {
            let at = emitter.at;
            let under = at.height_mm < high && flood::surface_mm(self, ground, at.place).is_some_and(|level| at.height_mm < level);
            if under {
                burn.wet_on(&site.shape, stance, at, emitter.radius_mm.max(DROWN_MM));
            }
            !under
        });
    }

    fn spread(&mut self, source: &Hearth, shapes: &dyn Shapes) {
        let Some((middle, radius_mm)) = source.around() else { return };
        for at in std::iter::once(middle).chain(edge::neighbours(middle, radius_mm + LYING_MAX_MM)) {
            self.warm_near(source.body, at, radius_mm, &source.seen_on(at.face), shapes);
        }
    }

    fn warm_near(&mut self, source: BodyKey, at: Place, radius_mm: i32, glows: &[Radiation], shapes: &dyn Shapes) {
        let tick = self.clock.tick;
        for body in Self::bodies_near(shapes, at, radius_mm) {
            if body == source || self.burning.get(&body).is_some_and(|burn| burn.burning() >= ABLAZE_CELLS) {
                continue;
            }
            let Some(site) = self.sites.get(shapes, body, tick).filter(Site::burns) else { continue };
            let felt = nearest_glows(glows, &site, self.has_fallen(body));
            if felt.is_empty() || self.fire_refusal(body).is_some() {
                continue;
            }
            self.wake(body);
            let held = self.burning.remove(&body);
            let known = held.is_some();
            let mut shared = held.unwrap_or_else(|| Arc::new(site.fresh_burn()));
            let burn = Arc::make_mut(&mut shared);
            let stance = self.broken.get(&body).map(|broken| Stance { broken, tick });
            let warmed: u32 = felt
                .into_iter()
                .map(|glow| burn.radiate(&site.shape, stance, Radiation { heat: glow.heat * SPREAD_STEPS, ..glow }))
                .sum();
            if known || warmed > 0 {
                self.burning.insert(body, shared);
                self.roots.insert(body, site.shape.root.place);
            }
            if warmed > 0 {
                self.stale.insert(body);
            }
        }
    }

    fn due_to_sag(&self) -> Vec<BodyKey> {
        let tick = self.clock.tick;
        let due = |(&body, &root): (&BodyKey, &Place)| {
            if !on_beat(tick, body, LIT_SUPPORT_TICKS) {
                return None;
            }
            let burn = self.burning.get(&body).map(|burn| &**burn);
            if let Some(burn) = burn.filter(|burn| burn.burning() > 0) {
                return burn.charred().then_some(body);
            }
            let leans = match self.resting.get(&body) {
                Some(rest) => rest.leans,
                None => may_lean(self.broken.get(&body).map(|broken| &**broken), burn),
            };
            let windy = leans && on_beat(tick, body, WIND_SUPPORT_TICKS) && wind::at(self.clock, self.front, root).speed >= FELLING_WIND;
            windy.then_some(body)
        };
        self.roots.iter().filter_map(due).collect()
    }

    fn sag(&mut self, bodies: &[BodyKey], ground: &dyn Ground, shapes: &dyn Shapes, out: &mut Vec<Happening>) {
        let tick = self.clock.tick;
        for &body in bodies {
            let Some(site) = self.sites.get(shapes, body, tick) else { continue };
            if !material::of(site.shape.material).bole || !self.takes(body) {
                continue;
            }
            let wind = self.wind_at(&site);
            let (broken, burn) = self.look(body);
            let mut broken = broken.as_deref().cloned().unwrap_or_else(|| Broken::new(body, site.shape.material));
            let Some(split) = broken.support(burn.as_deref(), wind, tick) else { continue };
            self.wake(body);
            broken.land(&split, &site.shape, ground);
            follow(&mut self.falling, body, &broken, tick);
            self.broken.insert(body, Arc::new(broken));
            self.stale.insert(body);
            out.push(Happening::Split { body, split });
        }
    }

    fn watch_falls(&mut self, out: &mut Vec<Happening>) {
        let (tick, broken) = (self.clock.tick, &self.broken);
        self.falling.retain(|&(body, piece), last| {
            let Some(found) = broken.get(&body).and_then(|b| b.pieces().get(usize::from(piece))) else { return false };
            let pose = found.pose_at(tick);
            let settling = found.fall.as_ref().is_some_and(|fall| fall.settle.is_some());
            if pose.moving && (settling || pose.angle_q16 >= *last) {
                *last = pose.angle_q16;
                return true;
            }
            out.push(Happening::Fell { body, piece });
            false
        });
    }

    fn sweep(&mut self, bodies: &[BodyKey], shapes: &dyn Shapes) {
        let tick = self.clock.tick;
        for &body in bodies.iter().filter(|body| on_beat(tick, **body, SWEEP_TICKS)) {
            if !self.burning.get(&body).is_some_and(|burn| !burn.warm() && !burn.charred()) {
                continue;
            }
            let Some(site) = self.sites.get(shapes, body, tick) else { continue };
            if self.is_warmed(body, site.shape.root.place, shapes) {
                continue;
            }
            self.burning.remove(&body);
            self.stale.insert(body);
        }
    }

    fn is_warmed(&self, body: BodyKey, root: Place, shapes: &dyn Shapes) -> bool {
        let far = i64::from(SPREAD_MM + LYING_MAX_MM);
        let warm = |other: &BodyKey| *other != body && self.burning.get(other).is_some_and(|burn| burn.warm());
        std::iter::once(root).chain(edge::neighbours(root, SPREAD_MM + LYING_MAX_MM)).any(|at| {
            let lying = |other: &BodyKey| self.has_fallen(*other) && self.roots.get(other).is_some_and(|root| root.distance2(&at) <= far * far);
            shapes.near(at, SPREAD_MM).iter().any(warm) || self.burning.keys().any(|other| lying(other) && warm(other))
        })
    }

    fn refresh(&mut self) {
        for key in self.sand.changed() {
            let part = Part::Sand(key);
            match self.sand.chunk(key) {
                Some(chunk) => self.hashes.insert(part, chunk.hash()),
                None => self.hashes.remove(&part),
            };
            self.changed.insert(part);
        }
        for body in std::mem::take(&mut self.stale) {
            let part = Part::Body(body);
            let bytes = self.encode_part(part);
            self.body_bytes -= self.sizes.remove(&body).unwrap_or(0);
            self.touched.remove(&body);
            if bytes.is_empty() {
                self.hashes.remove(&part);
                self.roots.remove(&body);
            } else {
                self.hashes.insert(part, hash::of(&bytes));
                self.sizes.insert(body, bytes.len());
                self.body_bytes += bytes.len();
                if !self.resting.contains_key(&body) {
                    self.touched.insert(body, self.clock.tick);
                }
            }
            self.changed.insert(part);
        }
    }

    pub fn rehash(&mut self) {
        self.stale.extend(self.roots.keys());
        self.refresh();
    }

    pub fn changed(&mut self) -> Vec<Part> {
        std::mem::take(&mut self.changed).into_iter().collect()
    }

    pub fn chunk_hashes(&self) -> Vec<(Part, u64)> {
        let clock = (Part::Clock, hash::of(&self.encode_part(Part::Clock)));
        std::iter::once(clock).chain(self.hashes.iter().map(|(part, hash)| (*part, *hash))).collect()
    }

    pub fn hash(&self) -> u64 {
        let mut whole = Fnv::default();
        let mut name = Vec::with_capacity(16);
        whole.bytes(&self.encode_part(Part::Clock));
        for (part, hash) in &self.hashes {
            name.clear();
            part.encode(&mut name);
            whole.bytes(&name).u64(*hash);
        }
        whole.0
    }

    pub fn encode_part(&self, part: Part) -> Vec<u8> {
        let mut out = Vec::new();
        match part {
            Part::Clock => {
                out.extend_from_slice(&self.clock.seed.to_le_bytes());
                out.extend_from_slice(&self.clock.tick.to_le_bytes());
                self.front.encode(&mut out);
            }
            Part::Sand(key) => {
                if let Some(chunk) = self.sand.chunk(key) {
                    chunk.encode(&mut out);
                }
            }
            Part::Body(body) => {
                if let Some(rest) = self.resting.get(&body) {
                    return rest.bytes.to_vec();
                }
                let (broken, burn) = (self.broken.get(&body).map(|broken| &**broken), self.burning.get(&body).map(|burn| &**burn));
                if let Some(root) = self.roots.get(&body).filter(|_| broken.is_some() || burn.is_some()) {
                    return encode_body(*root, broken, burn);
                }
            }
        }
        out
    }

    pub fn adopt_part(&mut self, part: Part, bytes: &[u8]) -> bool {
        let adopted = self.take_part(part, bytes).is_some();
        if adopted {
            self.refresh();
        }
        adopted
    }

    fn take_part(&mut self, part: Part, bytes: &[u8]) -> Option<()> {
        let input = &mut &bytes[..];
        match part {
            Part::Clock => {
                let seed = u64::from_le_bytes(take(input)?);
                let tick = u64::from_le_bytes(take(input)?);
                let front = Front::decode(input)?;
                if !input.is_empty() || front.since > tick {
                    return None;
                }
                (self.clock, self.front) = (WorldClock { seed, tick }, front);
            }
            Part::Sand(key) => {
                let on_face = |n: i32| (0..FACE_CHUNKS).contains(&n);
                if key.face >= FACES || !on_face(key.i) || !on_face(key.j) {
                    return None;
                }
                let chunk = if input.is_empty() { SandChunk::default() } else { SandChunk::decode(input).filter(|chunk| !chunk.is_empty())? };
                if !input.is_empty() {
                    return None;
                }
                self.sand.adopt(key, chunk);
            }
            Part::Body(body) => {
                let held = if input.is_empty() { None } else { Some(decode_body(body, input)?) };
                self.falling.retain(|(falling, _), _| *falling != body);
                self.decoded.forget(body);
                self.resting.remove(&body);
                self.broken.remove(&body);
                self.burning.remove(&body);
                if let Some((root, (broken, burn))) = held {
                    self.roots.insert(body, root);
                    if let Some(broken) = &broken {
                        follow(&mut self.falling, body, broken, self.clock.tick);
                    }
                    let moving = broken.as_ref().is_some_and(|broken| broken.moving(self.clock.tick));
                    if is_cold(burn.as_deref()) && !moving && !self.is_falling(body) {
                        self.resting.insert(body, Rest::of(bytes.into(), broken.as_deref(), burn.as_deref(), self.clock.tick));
                    } else {
                        self.broken.extend(broken.map(|broken| (body, broken)));
                        self.burning.extend(burn.map(|burn| (body, burn)));
                    }
                }
                self.stale.insert(body);
            }
        }
        Some(())
    }

    fn parts(&self) -> BTreeSet<Part> {
        let bodies = self.roots.keys().map(|body| Part::Body(*body));
        std::iter::once(Part::Clock).chain(self.sand.chunks().map(|(key, _)| Part::Sand(*key))).chain(bodies).collect()
    }

    pub fn snapshot(&self) -> Vec<u8> {
        let mut out = vec![SNAPSHOT_VERSION];
        let parts = self.parts();
        out.extend_from_slice(&(parts.len() as u32).to_le_bytes());
        for part in parts {
            let bytes = self.encode_part(part);
            part.encode(&mut out);
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(&bytes);
        }
        out
    }

    pub fn restore(bytes: &[u8]) -> Option<LivingWorld> {
        let input = &mut &bytes[..];
        let [SNAPSHOT_VERSION] = take(input)? else { return None };
        let count = u32::from_le_bytes(take(input)?);
        let mut world = LivingWorld::new(0);
        let mut last: Option<Part> = None;
        for _ in 0..count {
            let part = Part::decode(input)?;
            if last.is_none() != (part == Part::Clock) || last.is_some_and(|last| last >= part) {
                return None;
            }
            let length = u32::from_le_bytes(take(input)?) as usize;
            let (own, rest) = input.split_at_checked(length)?;
            if own.is_empty() {
                return None;
            }
            world.take_part(part, own)?;
            *input = rest;
            last = Some(part);
        }
        if last.is_none() || !input.is_empty() {
            return None;
        }
        world.refresh();
        Some(world)
    }
}

impl Part {
    pub fn encode(&self, out: &mut Vec<u8>) {
        match self {
            Part::Clock => out.push(0),
            Part::Sand(key) => {
                out.extend_from_slice(&[1, key.face]);
                out.extend_from_slice(&key.i.to_le_bytes());
                out.extend_from_slice(&key.j.to_le_bytes());
            }
            Part::Body(body) => {
                out.push(2);
                out.extend_from_slice(&body.0.to_le_bytes());
            }
        }
    }

    pub fn decode(input: &mut &[u8]) -> Option<Part> {
        match take(input)? {
            [0] => Some(Part::Clock),
            [1] => {
                let [face] = take(input)?;
                Some(Part::Sand(ChunkKey { face, i: i32::from_le_bytes(take(input)?), j: i32::from_le_bytes(take(input)?) }))
            }
            [2] => Some(Part::Body(BodyKey(u64::from_le_bytes(take(input)?)))),
            _ => None,
        }
    }
}

fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = input.split_first_chunk::<N>()?;
    *input = tail;
    Some(*head)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Forged,
    HostOnly,
    Absurd,
    Unknown,
    TooFar,
    TooFast,
    Crowded,
    Full,
    TooManyFires,
    Missed,
}

impl Refusal {
    pub fn reason(self) -> &'static str {
        match self {
            Refusal::Forged => "That action was not sent by you.",
            Refusal::HostOnly => "Only the host can change the weather.",
            Refusal::Absurd => "That action is not possible.",
            Refusal::Unknown => "That object is not loaded yet.",
            Refusal::TooFar => "That is out of reach.",
            Refusal::TooFast => "Too many actions at once. Wait a moment.",
            Refusal::Crowded => "The room is busy. Try again.",
            Refusal::Full => "This world cannot hold any more broken or burnt objects.",
            Refusal::TooManyFires => "Too many fires are burning. Wait for one to go out.",
            Refusal::Missed => "There is nothing solid left to strike there.",
        }
    }
}

#[derive(Clone, Copy)]
struct Limit {
    every_ticks: u64,
    burst: u64,
}

#[derive(Clone, Debug)]
pub struct Gate {
    host: u16,
    ready: BTreeMap<(u16, u8), u64>,
    tick: u64,
    admitted: u32,
}

fn limit(act: &Act) -> (u8, Limit) {
    match act {
        Act::Dig { .. } => (0, Limit { every_ticks: 3, burst: 40 }),
        Act::Strike { .. } => (1, Limit { every_ticks: 4, burst: 32 }),
        Act::Ignite { .. } => (2, Limit { every_ticks: 16, burst: 8 }),
        Act::Douse { .. } => (3, Limit { every_ticks: 2, burst: 40 }),
        Act::Front { .. } => (4, Limit { every_ticks: 16, burst: 4 }),
    }
}

impl Gate {
    pub fn new(host: u16) -> Gate {
        Gate { host, ready: BTreeMap::new(), tick: 0, admitted: 0 }
    }

    pub fn leave(&mut self, actor: u16) {
        self.ready.retain(|(known, _), _| *known != actor);
    }

    pub fn admit(&mut self, sender: u16, event: &WorldEvent, world: &LivingWorld, stands: Option<Place>, shapes: &dyn Shapes) -> Result<(), Refusal> {
        let now = world.clock.tick;
        if event.actor != sender {
            return Err(Refusal::Forged);
        }
        if !is_sane(&event.act) {
            return Err(Refusal::Absurd);
        }
        let soft = if let Act::Strike { body, .. } = event.act { soft_chunk(body) } else { None };
        let stands = match (soft, stands) {
            (Some(chunk), Some(at)) if at.face != chunk.face => Some(edge::seen_from(at, chunk.face).ok_or(Refusal::TooFar)?),
            _ => stands,
        };
        let place = match event.act {
            Act::Front { .. } if sender != self.host => return Err(Refusal::HostOnly),
            Act::Front { .. } => None,
            Act::Dig { at, .. } => Some(at),
            Act::Ignite { at, .. } | Act::Douse { at, .. } => Some(at.place),
            Act::Strike { body, .. } => Some(match soft {
                Some(chunk) => nearest_in(chunk, stands.unwrap_or(chunk.origin())),
                None => shapes.shape(body).ok_or(Refusal::Unknown)?.root.place,
            }),
        };
        let reach = i64::from(REACH_MM);
        if place.zip(stands).is_some_and(|(place, stands)| place.distance2(&stands) > reach * reach) {
            return Err(Refusal::TooFar);
        }
        if let Some(why) = world.refusal(&event.act, shapes) {
            return Err(why);
        }
        if self.tick != now {
            (self.tick, self.admitted) = (now, 0);
        }
        if self.admitted >= EVENTS_PER_TICK_MAX {
            return Err(Refusal::Crowded);
        }
        let (kind, Limit { every_ticks, burst }) = limit(&event.act);
        let ready = self.ready.entry((sender, kind)).or_insert(now);
        let next = (*ready).max(now);
        if next - now > every_ticks * (burst - 1) {
            return Err(Refusal::TooFast);
        }
        *ready = next + every_ticks;
        self.admitted += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breakage::REGIONS_MAX;
    use crate::walk::{self, Walker, Wish};

    struct Nothing;

    impl Shapes for Nothing {
        fn shape(&self, _: BodyKey) -> Option<Shape> {
            None
        }

        fn near(&self, _: Place, _: i32) -> Vec<BodyKey> {
            Vec::new()
        }
    }

    const HERE: Place = Place { face: 1, u: 5_000_000, v: 5_000_000 };

    fn at_tick(tick: u64) -> LivingWorld {
        let mut world = LivingWorld::new(1);
        world.clock.tick = tick;
        world
    }

    struct Flat;

    impl Ground for Flat {
        fn height_mm(&self, _: Place) -> i32 {
            9_000
        }
    }

    struct Row(Shape);

    impl Shapes for Row {
        fn shape(&self, body: BodyKey) -> Option<Shape> {
            let place = HERE.moved(body.0 as i32 * 9_000, 0);
            (body.0 < 100).then(|| Shape { root: Spot { place, height_mm: 9_000 }, ..self.0.clone() })
        }

        fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
            let reach = i64::from(radius_mm);
            (0..100).filter(|n| HERE.moved(*n * 9_000, 0).distance2(&at) <= reach * reach).map(|n| BodyKey(n as u64)).collect()
        }
    }

    fn row() -> Row {
        Row(crate::breakage::tests::shape(material::HARDWOOD, crate::breakage::tests::tube(150, 6000, 24, 20)))
    }

    fn chop(tick: u64, body: u64, blow: i16) -> WorldEvent {
        let point = [((blow * 7) % 5 - 2) * 8, 1000 + ((blow * 3) % 5 - 2) * 8, -150];
        let act = Act::Strike { body: BodyKey(body), point, direction: [0, 0, 127], energy: 60 };
        WorldEvent { tick, actor: 1, seq: body as u32 * 1000 + blow as u32, act }
    }

    struct Few(Vec<Shape>);

    impl Shapes for Few {
        fn shape(&self, body: BodyKey) -> Option<Shape> {
            self.0.get(body.0 as usize).cloned()
        }

        fn near(&self, at: Place, radius_mm: i32) -> Vec<BodyKey> {
            let reach = i64::from(radius_mm) + 200;
            (0..self.0.len()).filter(|n| self.0[*n].root.place.distance2(&at) <= reach * reach).map(|n| BodyKey(n as u64)).collect()
        }
    }

    #[test]
    fn a_full_world_refuses_a_torch_whose_only_tree_stands_across_the_edge() {
        let at = Place { face: 1, u: 40_000_000, v: 300 };
        let across = edge::neighbours(at.moved(0, -700), 0)[0];
        let few = Few(vec![Shape { root: Spot { place: across, height_mm: 9_000 }, ..row().0 }]);
        let torch = Act::Ignite { at: Spot { place: at, height_mm: 9_600 }, radius_mm: 1_200, power: 255 };
        let mut world = LivingWorld::new(3);
        assert_eq!(world.refusal(&torch, &few), None);
        world.body_bytes = BODY_BYTES_MAX;
        assert_eq!(world.refusal(&torch, &few), Some(Refusal::Full));
    }

    #[test]
    fn a_lying_fire_warms_what_stands_across_the_face_edge_and_not_what_stands_at_its_root() {
        let burning = Place { face: 1, u: 40_000_000, v: 300 };
        let root = burning.moved(0, 20_000);
        let across = edge::neighbours(burning.moved(0, -700), 0)[0];
        assert_ne!(across.face, burning.face);
        let stand = |place: Place| Shape { root: Spot { place, height_mm: 9_000 }, ..row().0 };
        let few = Few(vec![stand(across), stand(root.moved(0, 1_000)), stand(burning.moved(900, 0))]);
        let glow = |place: Place| Radiation { centre: Spot { place, height_mm: 9_600 }, radius_mm: 1_300, heat: 200 };
        let source = Hearth { body: BodyKey(9), root, lying: true, glows: vec![glow(burning), glow(burning.moved(0, 2_000))] };
        let mut world = LivingWorld::new(3);
        world.spread(&source, &few);
        assert_eq!([0, 1, 2].map(|n| world.is_burnt(BodyKey(n))), [true, false, true]);
    }

    fn nudge(chunk: ChunkKey) -> Act {
        let body = BodyKey(SOFT_TAG << 56 | u64::from(chunk.face) << 48 | (chunk.i as u64) << 32 | (chunk.j as u64) << 16 | 2);
        Act::Strike { body, point: [40, 900, -7], direction: [0, 0, 127], energy: 60 }
    }

    #[test]
    fn a_soft_thing_struck_is_told_and_leaves_nothing_in_the_world() {
        let act = nudge(HERE.chunk());
        let Act::Strike { body, point, direction, energy } = act else { unreachable!() };
        assert_eq!(soft_chunk(body), Some(HERE.chunk()));
        let (mut struck, mut quiet) = (LivingWorld::new(3), LivingWorld::new(3));
        struck.body_bytes = BODY_BYTES_MAX;
        assert_eq!(struck.step(&[event(1, act)], &Flat, &Nothing), [Happening::Struck { body, point, direction, energy }]);
        quiet.step(&[], &Flat, &Nothing);
        assert_eq!((struck.hash(), struck.snapshot(), struck.changed()), (quiet.hash(), quiet.snapshot(), quiet.changed()));
    }

    #[test]
    fn a_soft_strike_is_held_to_reach_and_rate_by_its_key_alone() {
        let world = at_tick(0);
        let mut gate = Gate::new(0);
        let act = nudge(HERE.chunk());
        let corner = HERE.chunk().origin();
        let mut admit = |stands: Place, act: Act| gate.admit(1, &event(1, act), &world, Some(stands), &Nothing);
        assert_eq!(admit(corner.moved(-REACH_MM - 1, 0), act), Err(Refusal::TooFar));
        assert_eq!(admit(Place { face: 4, ..HERE }, act), Err(Refusal::TooFar));
        assert_eq!(admit(HERE, nudge(ChunkKey { i: FACE_CHUNKS, ..HERE.chunk() })), Err(Refusal::Absurd));
        let edge_chunk = ChunkKey { face: 1, i: 1_000, j: 0 };
        let beyond = edge::neighbours(edge_chunk.origin().moved(10_000, -3_000), 0)[0];
        assert_eq!(admit(beyond, nudge(edge_chunk)), Ok(()));
        let taken = (0..60).filter(|_| admit(corner, act).is_ok()).count() as u32;
        assert_eq!(taken, EVENTS_PER_TICK_MAX - 1);
        let mut alone = Gate::new(0);
        let burst = (0..60).filter(|n| alone.admit(1, &event(1, act), &at_tick(n / 16), Some(HERE), &Nothing).is_ok()).count();
        assert!((32..=34).contains(&burst), "{burst}");
    }

    #[test]
    fn rest_keeps_the_hash_the_bytes_and_the_body() {
        let row = row();
        let mut world = LivingWorld::new(3);
        for tick in 0..3 {
            world.step(&[chop(tick, 1, tick as i16), chop(tick, 2, tick as i16)], &Flat, &row);
        }
        let (hash, parts, bytes, held) = (world.hash(), world.chunk_hashes(), world.snapshot(), world.broken(BodyKey(1)).unwrap());
        assert_eq!(world.resting(), 0);
        world.lay_down(0);
        assert_eq!((world.resting(), world.broken.len()), (2, 0));
        assert_eq!((world.hash(), world.chunk_hashes(), world.snapshot()), (hash, parts.clone(), bytes.clone()));
        assert_eq!(world.broken(BodyKey(1)).unwrap(), held);
        world.rehash();
        assert_eq!(world.chunk_hashes(), parts);
        assert_eq!(LivingWorld::restore(&bytes).unwrap().hash(), hash);
        for _ in 0..REST_TICKS + REST_BEAT {
            world.wake(BodyKey(2));
            world.step(&[], &Flat, &row);
        }
        assert_eq!((world.resting(), world.chunk_hashes()[1..].to_vec()), (1, parts[1..].to_vec()));
    }

    #[test]
    fn a_struck_burnt_and_blown_body_behaves_the_same_whether_it_rested_or_not() {
        let row = row();
        let (mut resting, mut awake) = (LivingWorld::new(3), LivingWorld::new(3));
        let root = Spot { place: HERE.moved(18_000, 0), height_mm: 9_600 };
        let (mut rested, mut splits) = (0, 0);
        for tick in 0..900 {
            let mut events = Vec::new();
            if tick % 40 == 0 {
                events.push(chop(tick, 1, (tick / 40) as i16));
            }
            let extra = match tick {
                5 | 502 => Some(Act::Ignite { at: root, radius_mm: 550, power: 255 }),
                120 | 700 => Some(Act::Douse { at: root, radius_mm: 1_600 }),
                200 => Some(Act::Front { kind: 3 }),
                _ => None,
            };
            events.extend(extra.map(|act| WorldEvent { tick, actor: 2, seq: tick as u32, act }));
            let happened = resting.step(&events, &Flat, &row);
            awake.touched.values_mut().for_each(|touched| *touched = 1 << 40);
            assert_eq!(happened, awake.step(&events, &Flat, &row), "tick {tick}");
            assert_eq!(awake.resting(), 0);
            splits += happened.iter().filter(|h| matches!(h, Happening::Split { .. })).count();
            resting.lay_down(0);
            rested += resting.resting();
            assert_eq!(resting.hash(), awake.hash(), "tick {tick}");
        }
        assert!(rested > 300 && splits > 0, "{rested} rests, {splits} splits");
    }

    #[test]
    fn a_full_world_refuses_a_new_body_aloud_and_still_takes_a_known_one() {
        let row = row();
        let mut world = LivingWorld::new(3);
        world.step(&[chop(0, 1, 0)], &Flat, &row);
        assert!(world.body_bytes > 0);
        world.body_bytes += NEW_BODY_BYTES_MAX;
        let mut gate = Gate::new(0);
        let fresh = chop(1, 2, 0);
        assert_eq!(gate.admit(1, &fresh, &world, None, &row), Err(Refusal::Full));
        assert!(!Refusal::Full.reason().is_empty());
        assert_eq!(gate.admit(1, &chop(1, 1, 1), &world, None, &row), Ok(()));
        let torch = Act::Ignite { at: Spot { place: HERE.moved(18_000, 0), height_mm: 9_600 }, radius_mm: 550, power: 255 };
        assert_eq!(gate.admit(1, &event(1, torch), &world, None, &row), Err(Refusal::Full));
        let happened = world.step(&[fresh, chop(1, 1, 1)], &Flat, &row);
        assert!(happened.contains(&Happening::Refused { actor: 1, seq: fresh.seq, why: Refusal::Full }));
        assert!(happened.iter().any(|h| matches!(h, Happening::Chipped { body: BodyKey(1), .. })));
        assert!(!world.is_broken(BodyKey(2)));
        world.body_bytes += BODY_BYTES_MAX;
        assert_eq!(world.refusal(&chop(2, 1, 2).act, &row), Some(Refusal::Full));
    }

    #[test]
    fn a_trunk_with_no_grid_left_refuses_a_blow_aloud_at_the_gate_and_in_the_step() {
        let tall = crate::breakage::tests::shape(material::PALM, crate::breakage::tests::tube(150, 32_600, 24, 60));
        let few = Few(vec![Shape { root: Spot { place: HERE, height_mm: 9_000 }, ..tall }]);
        let mut world = LivingWorld::new(3);
        let blow = |tick: u64, height: i16| {
            let act = Act::Strike { body: BodyKey(0), point: [0, height, -150], direction: [0, 0, 127], energy: 60 };
            WorldEvent { tick, actor: 1, seq: tick as u32, act }
        };
        let held = REGIONS_MAX as u64;
        for n in 0..held {
            let happened = world.step(&[blow(n, 1_000 + 1_900 * n as i16)], &Flat, &few);
            assert!(happened.iter().any(|h| matches!(h, Happening::Chipped { blow, .. } if blow.removed > 0)), "blow {n}: {happened:?}");
        }
        let last = blow(held, 1_000 + 1_900 * held as i16);
        assert_eq!(Gate::new(0).admit(1, &last, &world, None, &few), Err(Refusal::Full));
        let happened = world.step(&[last], &Flat, &few);
        assert!(happened.contains(&Happening::Refused { actor: 1, seq: last.seq, why: Refusal::Full }));
        assert_eq!(world.refusal(&blow(0, 1_000).act, &few), None);
        let air = world.step(&[WorldEvent { act: Act::Strike { body: BodyKey(0), point: [3_000, 1_000, 0], direction: [0, 0, 127], energy: 60 }, ..blow(held + 1, 0) }], &Flat, &few);
        assert!(air.iter().any(|h| matches!(h, Happening::Refused { .. })), "a blow at nothing was silent");
    }

    #[test]
    fn looking_at_every_resting_body_keeps_few_decoded_and_changes_no_hash() {
        let row = row();
        let mut world = LivingWorld::new(3);
        let blows: Vec<WorldEvent> = (0..60).map(|body| chop(0, body, 0)).collect();
        world.step(&blows, &Flat, &row);
        world.lay_down(0);
        let (hash, bytes) = (world.hash(), world.body_bytes);
        assert_eq!(world.resting(), blows.len());
        for event in &blows {
            let Act::Strike { body, .. } = event.act else { unreachable!() };
            assert_eq!(world.broken(body).unwrap().key(), body);
        }
        {
            let shown = world.decoded.0.lock().unwrap();
            assert!(shown.bytes <= DECODED_BYTES_MAX && (1..blows.len()).contains(&shown.kept.len()), "{} bytes in {}", shown.bytes, shown.kept.len());
            assert_eq!(shown.bytes, shown.kept.values().map(|kept| weight(&kept.look)).sum::<usize>());
        }
        world.rehash();
        assert_eq!((world.hash(), world.body_bytes), (hash, bytes));
    }

    #[test]
    fn a_walk_among_two_hundred_lying_trunks_decodes_few_and_goes_as_if_all_were_decoded() {
        let row = row();
        let mut felled = LivingWorld::new(3);
        while !felled.has_fallen(BodyKey(0)) {
            let tick = felled.clock.tick;
            assert!(tick < 480, "the trunk never fell");
            let blow = chop(tick, 0, (tick / 8) as i16);
            felled.step(if tick % 8 == 0 { std::slice::from_ref(&blow) } else { &[] }, &Flat, &row);
        }
        for _ in 0..400 {
            felled.step(&[], &Flat, &row);
        }
        let trunk = felled.encode_part(Part::Body(BodyKey(0)));
        let roots: Vec<Place> = (0..200).map(|n| HERE.moved((n % 15 - 7) * 2_800, (n / 15 - 7) * 2_800)).collect();
        assert!(roots.iter().all(|root| root.distance2(&HERE) < 30_000 * 30_000));
        let forest = Few(roots.iter().map(|place| Shape { root: Spot { place: *place, height_mm: 9_000 }, ..row.0.clone() }).collect());
        let mut world = LivingWorld::new(3);
        world.clock = felled.clock;
        for (n, root) in roots.iter().enumerate() {
            let mut bytes = trunk.clone();
            bytes[2..6].copy_from_slice(&root.u.to_le_bytes());
            bytes[6..10].copy_from_slice(&root.v.to_le_bytes());
            bytes[10..18].copy_from_slice(&(n as u64).to_le_bytes());
            assert!(world.adopt_part(Part::Body(BodyKey(n as u64)), &bytes));
        }
        assert_eq!(world.resting(), 200);
        let mut open = world.clone();
        (0..200).for_each(|n| open.wake(BodyKey(n)));
        let start = Walker { spot: Spot { place: HERE.moved(-15_000, 1_300), height_mm: 9_000 }, grounded: true, ..Walker::default() };
        let (mut one, mut two) = (start, start);
        let before = world.hash();
        for n in 0..240 {
            let wish = Wish { along: if n % 60 < 40 { [1024, 0] } else { [300, 900] }, yaw_q16: 0, jump: n % 9 == 0 };
            let decoded = world.decodes();
            walk::step(&mut one, wish, &world, &Flat, &forest);
            walk::step(&mut two, wish, &open, &Flat, &forest);
            assert_eq!(one, two, "step {n}");
            assert!(world.decodes() - decoded <= 24, "{} decoded in step {n}", world.decodes() - decoded);
        }
        assert!((1..200).contains(&world.decodes()), "{} decoded", world.decodes());
        assert_eq!(world.hash(), before);
    }

    fn event(actor: u16, act: Act) -> WorldEvent {
        WorldEvent { tick: 0, actor, seq: 0, act }
    }

    fn dig(at: Place) -> Act {
        Act::Dig { at, radius_mm: 500, depth_mm: 200 }
    }

    #[test]
    fn a_burst_after_a_long_delay_passes_and_a_flood_does_not() {
        let mut gate = Gate::new(0);
        let mut admit = |now: u64, actor: u16| gate.admit(actor, &event(actor, dig(HERE)), &at_tick(now), Some(HERE), &Nothing);
        let burst = (0..40).filter(|n| admit(100 + n / 16, 3).is_ok()).count();
        assert_eq!(burst, 40);
        let later = (0..300).filter(|n| admit(103 + n, 3).is_ok()).count();
        assert!((95..=102).contains(&later), "{later}");
        assert_eq!(admit(403, 4), Ok(()));
    }

    #[test]
    fn one_tick_takes_no_more_than_its_share_of_the_link() {
        let mut gate = Gate::new(0);
        let answers: Vec<_> = (0..20).map(|actor| gate.admit(actor, &event(actor, dig(HERE)), &at_tick(7), None, &Nothing)).collect();
        assert_eq!(answers.iter().filter(|a| a.is_ok()).count() as u32, EVENTS_PER_TICK_MAX);
        assert_eq!(answers[19], Err(Refusal::Crowded));
        assert_eq!(gate.admit(19, &event(19, dig(HERE)), &at_tick(8), None, &Nothing), Ok(()));
    }

    #[test]
    fn a_guest_cannot_speak_for_another_reach_across_the_map_or_change_the_weather() {
        let mut gate = Gate::new(0);
        let far = HERE.moved(REACH_MM + 1, 0);
        assert_eq!(gate.admit(2, &event(3, dig(HERE)), &at_tick(0), Some(HERE), &Nothing), Err(Refusal::Forged));
        assert_eq!(gate.admit(2, &event(2, dig(far)), &at_tick(0), Some(HERE), &Nothing), Err(Refusal::TooFar));
        assert_eq!(gate.admit(2, &event(2, Act::Front { kind: 3 }), &at_tick(0), Some(HERE), &Nothing), Err(Refusal::HostOnly));
        assert_eq!(gate.admit(0, &event(0, Act::Front { kind: 3 }), &at_tick(0), None, &Nothing), Ok(()));
        let strike = Act::Strike { body: BodyKey(4), point: [0; 3], direction: [1, 0, 0], energy: 60 };
        assert_eq!(gate.admit(2, &event(2, strike), &at_tick(0), Some(HERE), &Nothing), Err(Refusal::Unknown));
    }

    #[test]
    fn absurd_events_are_refused() {
        let at = Spot { place: HERE, height_mm: 0 };
        let strike = |direction, energy| Act::Strike { body: BodyKey(1), point: [0; 3], direction, energy };
        let absurd = [
            Act::Dig { at: HERE, radius_mm: 1_601, depth_mm: 100 },
            Act::Dig { at: HERE, radius_mm: 500, depth_mm: i16::MIN },
            Act::Dig { at: HERE, radius_mm: 500, depth_mm: 0 },
            Act::Dig { at: Place { face: 6, ..HERE }, radius_mm: 500, depth_mm: 100 },
            Act::Dig { at: Place { u: -1, ..HERE }, radius_mm: 500, depth_mm: 100 },
            strike([0; 3], 60),
            strike([1, 0, 0], 0),
            strike([1, 0, 0], ENERGY_MAX + 1),
            Act::Ignite { at, radius_mm: u16::MAX, power: 255 },
            Act::Ignite { at: Spot { height_mm: i32::MAX, ..at }, radius_mm: 500, power: 255 },
            Act::Douse { at, radius_mm: 0 },
            Act::Front { kind: weather::FRONTS.len() as u8 },
        ];
        for act in absurd {
            assert!(!is_sane(&act), "{act:?}");
        }
        for act in [dig(HERE), strike([0, -127, 0], ENERGY_MAX), Act::Ignite { at, radius_mm: 550, power: 255 }, Act::Front { kind: 0 }] {
            assert!(is_sane(&act), "{act:?}");
        }
    }

    #[test]
    fn a_world_joined_while_the_weather_turns_goes_on_as_the_others_do() {
        let mut world = at_tick(500);
        let turn = |tick: u64, kind: u8| WorldEvent { tick, actor: 0, seq: tick as u32, act: Act::Front { kind } };
        world.step(&[turn(500, 3)], &Flat, &Nothing);
        assert_eq!((world.front.from, world.front.to, world.front.since), (0, 3, 500));
        for _ in 0..100 {
            world.step(&[], &Flat, &Nothing);
        }
        world.step(&[turn(601, 2)], &Flat, &Nothing);
        let mut joined = LivingWorld::restore(&world.snapshot()).unwrap();
        assert_eq!((joined.front, joined.hash()), (world.front, world.hash()));
        for _ in 0..weather::EASE_TICKS {
            world.step(&[], &Flat, &Nothing);
            joined.step(&[], &Flat, &Nothing);
            assert_eq!(joined.hash(), world.hash());
        }
        let mut calm = world.clone();
        calm.front = Front::steady(2);
        assert_ne!(calm.hash(), world.hash());
        let mut early = world.encode_part(Part::Clock);
        early[8..16].copy_from_slice(&600u64.to_le_bytes());
        assert!(!world.adopt_part(Part::Clock, &early), "a front from the future was taken");
    }

    #[test]
    fn a_part_name_round_trips() {
        for part in [Part::Clock, Part::Sand(ChunkKey { face: 5, i: 62_499, j: 3 }), Part::Body(BodyKey(u64::MAX - 9))] {
            let mut bytes = Vec::new();
            part.encode(&mut bytes);
            assert_eq!(Part::decode(&mut bytes.as_slice()), Some(part));
            assert_eq!(Part::decode(&mut &bytes[..bytes.len() - 1]), None);
        }
    }
}
