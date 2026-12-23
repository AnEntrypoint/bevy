use super::near_field::NearField;
use crate::height::anchor::FACE_FRAME;
use crate::vec3::{dot, normalise};
use bevy::math::DVec3;
use std::f64::consts::PI;

pub const DEFAULT_MAX_LEVEL: u8 = 11;
pub const DEFAULT_SPLIT_FACTOR: f64 = 0.25;
const REFERENCE_RADIUS: f64 = 6_360_000.0;
const LOD_STEP: f64 = 7.2;
const LOD_POP_ALTITUDE_MUL: f64 = 8.0;
const MIN_SPLIT_DIST: f64 = 1.1;
const LEVEL_CEILING: u8 = 32;
const LEAF_CAPACITY_HINT: usize = 2048;
const FACE_COUNT: usize = 6;
const NEAR_PROTECT_FLOOR_M: f64 = 10_000.0;
const FAR_FLOOR_KNEE_M: f64 = 5_000.0;
const DEFAULT_FLOOR_SPAN: f64 = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearFloor {
    leaf_m: f64,
    span_leaves: f64,
    inner_span_leaves: f64,
    ground_clearance_m: Option<f64>,
}

fn positive_or(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && value > 0.0 { value } else { fallback }
}

impl NearFloor {
    pub fn new(leaf_m: f64, span_leaves: f64, ground_clearance_m: Option<f64>, inner_span_leaves: f64) -> Option<Self> {
        (leaf_m.is_finite() && leaf_m > 0.0).then(|| Self {
            leaf_m,
            span_leaves: positive_or(span_leaves, DEFAULT_FLOOR_SPAN),
            inner_span_leaves: positive_or(inner_span_leaves, 0.0),
            ground_clearance_m: ground_clearance_m.filter(|c| c.is_finite() && *c >= 0.0),
        })
    }
}

const LEAST_GROUND_PER_FACE_METRE: f64 = 0.55;
const FAR_DETAIL_SPLIT: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarDetail {
    beyond_face_m: f64,
    split: f64,
}

impl FarDetail {
    pub fn beyond(ground_m: f64) -> Self {
        Self { beyond_face_m: ground_m / LEAST_GROUND_PER_FACE_METRE, split: FAR_DETAIL_SPLIT }
    }
}

#[derive(Clone, Copy)]
struct FarTerms {
    detail: FarDetail,
    edge_gap: f64,
}

impl FarTerms {
    fn new(detail: FarDetail, camera: DVec3, radius: f64, face: usize, near_face: usize) -> Self {
        if face == near_face {
            return Self { detail, edge_gap: 0.0 };
        }
        let [cx, cy] = face_local(near_face, camera, radius);
        let gap = (radius - cx.abs().max(cy.abs())).max(1.0).log2().floor().exp2();
        Self { detail, edge_gap: if gap > detail.beyond_face_m { gap } else { 0.0 } }
    }

    fn split(&self, near: f64, lateral: f64, own_face: bool) -> f64 {
        let beyond = if own_face { lateral } else { self.edge_gap } > self.detail.beyond_face_m;
        if beyond { near.min(self.detail.split) } else { near }
    }
}

#[derive(Clone, Debug)]
pub struct QuadtreeConfig {
    pub radius: f64,
    pub max_level: u8,
    pub split_factor: f64,
    pub viewport_height: f64,
    pub fov_y_rad: f64,
    pub near_floor: Option<NearFloor>,
    pub aim: Option<DVec3>,
    pub near_field: Option<NearField>,
    pub far_detail: Option<FarDetail>,
}

impl QuadtreeConfig {
    pub fn reference(radius: f64, viewport_height: f64, fov_y_rad: f64) -> Self {
        Self { radius, max_level: DEFAULT_MAX_LEVEL, split_factor: DEFAULT_SPLIT_FACTOR, viewport_height, fov_y_rad, near_floor: None, aim: None, near_field: None, far_detail: None }
    }

    pub fn with_near_field(self, field: NearField, camera: DVec3, ground_m: f64) -> Self {
        Self { near_field: Some(field), ..self }.at(camera, ground_m)
    }

    pub fn at(&self, camera: DVec3, ground_m: f64) -> Self {
        let near_floor = self.near_field.and_then(|field| near_floor_at(&field, camera, self.radius, ground_m)).or(self.near_floor);
        Self { near_floor, ..self.clone() }
    }

    fn split_dist(&self) -> f64 {
        let tan_40 = (40.0 / 180.0 * PI).tan();
        let sd = self.split_factor * LOD_STEP * self.viewport_height / 1024.0 * tan_40 / (self.fov_y_rad / 2.0).tan();
        if sd >= MIN_SPLIT_DIST && sd.is_finite() { sd } else { MIN_SPLIT_DIST }
    }

    fn dist_factor(&self) -> f64 {
        self.split_factor * LOD_POP_ALTITUDE_MUL
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct NodeKey {
    pub face: u8,
    pub level: u8,
    pub x: u32,
    pub y: u32,
}

impl NodeKey {
    pub fn dir(&self, u: f64, v: f64) -> DVec3 {
        let cells = (1u64 << self.level) as f64;
        let warp = |index: u32, t: f64| (std::f64::consts::FRAC_PI_4 * (-1.0 + (index as f64 + t) * 2.0 / cells)).tan();
        let (c, fu, fv) = FACE_FRAME[self.face as usize];
        let (wx, wy) = (warp(self.x, u), warp(self.y, v));
        let d = normalise([0, 1, 2].map(|k| wx * fu[k] + wy * fv[k] + c[k]));
        DVec3::from_array(d)
    }

    pub fn centre_dir(&self) -> DVec3 {
        self.dir(0.5, 0.5)
    }

    pub fn size_m(&self, radius: f64) -> f64 {
        2.0 * radius / (1u64 << self.level) as f64
    }

    #[cfg(test)]
    pub fn children(&self) -> [NodeKey; 4] {
        let child = |dx: u32, dy: u32| NodeKey { face: self.face, level: self.level + 1, x: 2 * self.x + dx, y: 2 * self.y + dy };
        [child(0, 0), child(1, 0), child(0, 1), child(1, 1)]
    }

    pub fn parent(&self) -> Option<NodeKey> {
        (self.level > 0).then(|| NodeKey { face: self.face, level: self.level - 1, x: self.x >> 1, y: self.y >> 1 })
    }
}

fn face_local(face: usize, p: DVec3, radius: f64) -> [f64; 2] {
    let (c, u, v) = FACE_FRAME[face];
    let p = p.to_array();
    let (cu, cv, cc) = (dot(p, u), dot(p, v), dot(p, c));
    if cc > 1.0 {
        let atan_inv_k = 4.0 / PI;
        [atan_inv_k * radius * (cu / cc).atan(), atan_inv_k * radius * (cv / cc).atan()]
    } else {
        let seam = |c: f64| if c >= 0.0 { radius } else { -radius };
        [seam(cu), seam(cv)]
    }
}

pub fn point_key(point: DVec3, radius: f64) -> NodeKey {
    let face = pick_face(point);
    let [cx, cy] = face_local(face, point, radius);
    let cells = (1u64 << LEVEL_CEILING) as f64;
    let index = |c: f64| ((c + radius) / (2.0 * radius) * cells).floor().clamp(0.0, cells - 1.0) as u32;
    NodeKey { face: face as u8, level: LEVEL_CEILING, x: index(cx), y: index(cy) }
}

fn pick_face(camera: DVec3) -> usize {
    let len = camera.length();
    let dir = camera.to_array().map(|c| c / if len == 0.0 { 1.0 } else { len });
    let mut best = (0, f64::NEG_INFINITY);
    for (face, frame) in FACE_FRAME.iter().enumerate() {
        let d = dot(dir, frame.0);
        if d > best.1 {
            best = (face, d);
        }
    }
    best.0
}

#[cfg(test)]
pub fn aim_ground_point(camera: DVec3, forward: DVec3, radius: f64) -> Option<DVec3> {
    let fl = forward.length();
    let f = forward / if fl == 0.0 { 1.0 } else { fl };
    let cam_dist = camera.length();
    let b = camera.dot(f);
    let disc = b * b - (cam_dist * cam_dist - radius * radius);
    if !(disc > 0.0) {
        return None;
    }
    let t = -b - disc.sqrt();
    (t > 0.0).then(|| camera + f * t)
}

fn ground_per_face_metre(cam: [f64; 2], radius: f64, half_span_m: f64) -> f64 {
    let step = (radius * 1e-4).max(1e-6);
    let deformed = |x: f64, y: f64| {
        let (wx, wy) = (radius * (x / radius * PI / 4.0).tan(), radius * (y / radius * PI / 4.0).tan());
        let scale = radius / (wx * wx + wy * wy + radius * radius).sqrt();
        DVec3::new(wx * scale, wy * scale, radius * scale)
    };
    let spread = if half_span_m.is_finite() && half_span_m > 0.0 { half_span_m } else { 0.0 };
    let worst = [-1.0, 0.0, 1.0]
        .into_iter()
        .flat_map(|su| [-1.0, 0.0, 1.0].into_iter().map(move |sv| (su, sv)))
        .flat_map(|(su, sv)| {
            let (u, v) = (cam[0] + su * spread, cam[1] + sv * spread);
            let origin = deformed(u, v);
            [(step, 0.0), (0.0, step)].into_iter().map(move |(du, dv)| (deformed(u + du, v + dv) - origin).length() / step)
        })
        .fold(0.0, f64::max);
    if worst > 0.0 { worst } else { 1.0 }
}

fn near_floor_at(field: &NearField, camera: DVec3, radius: f64, ground_m: f64) -> Option<NearFloor> {
    let cam = face_local(pick_face(camera), camera, radius);
    let reach = field.floor_reach_leaves(Some(ground_per_face_metre(cam, radius, field.requested_half_extent_m)));
    let clearance = (camera.length() - radius - ground_m).max(0.0);
    NearFloor::new(field.max_leaf_m, reach.outer_span_leaves, Some(clearance), reach.inner_span_leaves)
}

#[derive(Clone, Copy)]
struct FloorTerms {
    leaf_m: f64,
    term_input: f64,
    altitude_term: f64,
    outer_reach: f64,
    inner_reach: f64,
}

impl FloorTerms {
    fn new(floor: NearFloor, config: &QuadtreeConfig, altitude_term: f64) -> Self {
        let (term_input, altitude_term) = match floor.ground_clearance_m {
            None => (altitude_term * config.dist_factor(), altitude_term),
            Some(clearance) => (clearance, (clearance / config.dist_factor()).max(0.0)),
        };
        Self { leaf_m: floor.leaf_m, term_input, altitude_term, outer_reach: floor.leaf_m * floor.span_leaves, inner_reach: floor.leaf_m * floor.inner_span_leaves }
    }
}

struct FaceWalk<'a> {
    face: u8,
    config: &'a QuadtreeConfig,
    altitude: f64,
    cam: [f64; 2],
    aim: Option<[f64; 2]>,
    altitude_term: f64,
    near_protect: f64,
    far_floor: f64,
    split_dist: f64,
    floor: Option<FloorTerms>,
    own_face: bool,
    far: Option<FarTerms>,
    leaves: &'a mut Vec<NodeKey>,
    codes: &'a mut Vec<u64>,
}

impl FaceWalk<'_> {
    fn split_share(&self, share: f64, lateral: f64) -> f64 {
        self.far.map_or(share, |far| far.split(share, lateral, self.own_face))
    }

    fn edge_gap(&self) -> f64 {
        self.far.map_or(0.0, |far| far.edge_gap)
    }

    fn camera_dist(&self, ox: f64, oy: f64, l: f64) -> f64 {
        let dx = (self.cam[0] - ox).abs().min((self.cam[0] - (ox + l)).abs());
        let dy = (self.cam[1] - oy).abs().min((self.cam[1] - (oy + l)).abs());
        self.altitude_term.max(dx.max(dy)).max(self.edge_gap())
    }

    fn lateral(&self, point: [f64; 2], ox: f64, oy: f64, l: f64) -> f64 {
        let nx = ox.max(point[0].min(ox + l));
        let ny = oy.max(point[1].min(oy + l));
        (point[0] - nx).abs().max((point[1] - ny).abs())
    }

    fn forced(&self, floor: FloorTerms, level: u8, ox: f64, oy: f64, l: f64) -> bool {
        if !(l > floor.leaf_m && level < LEVEL_CEILING) {
            return false;
        }
        let [cx, cy] = self.cam;
        let gx = (ox - cx).max(0.0).max(cx - (ox + l));
        let gy = (oy - cy).max(0.0).max(cy - (oy + l));
        let gap = floor.altitude_term.max(gx).max(gy);
        if !(gap <= floor.outer_reach) {
            return false;
        }
        let fx = (cx - ox).abs().max((cx - (ox + l)).abs());
        let fy = (cy - oy).abs().max((cy - (oy + l)).abs());
        floor.altitude_term.max(fx).max(fy) > floor.inner_reach
    }

    fn splits(&self, level: u8, ox: f64, oy: f64, l: f64) -> bool {
        if level < self.config.max_level {
            let dist = self.camera_dist(ox, oy, l);
            let mut lat = self.lateral(self.cam, ox, oy, l);
            if let Some(aim) = self.aim {
                lat = lat.min(self.lateral(aim, ox, oy, l));
            }
            let fall = if lat <= self.near_protect && self.near_protect > 0.0 { 1.0 } else { 1.0 / (1.0 + (lat - self.near_protect).max(0.0) / self.near_protect) };
            if dist < l * self.split_share(self.split_dist * self.far_floor.max(fall), lat) {
                return true;
            }
        }
        self.floor.is_some_and(|floor| self.forced(floor, level, ox, oy, l))
    }

    fn recurse(&mut self, level: u8, tx: u32, ty: u32, ox: f64, oy: f64, l: f64, code: u64) {
        if self.splits(level, ox, oy, l) {
            self.recurse_children(level, tx, ty, ox, oy, l, code);
        } else {
            self.push_leaf(level, tx, ty, code);
        }
    }

    fn recurse_children(&mut self, level: u8, tx: u32, ty: u32, ox: f64, oy: f64, l: f64, code: u64) {
        for (dx, dy, quarter) in CHILD_QUARTERS {
            let hl = l / 2.0;
            let (cx, cy) = (if dx == 0 { ox } else { ox + hl }, if dy == 0 { oy } else { oy + hl });
            self.recurse(level + 1, 2 * tx + dx, 2 * ty + dy, cx, cy, hl, code | quarter << child_bit(level));
        }
    }

    fn push_leaf(&mut self, level: u8, tx: u32, ty: u32, code: u64) {
        self.leaves.push(NodeKey { face: self.face, level, x: tx, y: ty });
        self.codes.push(code);
    }

    fn holds_over(&self, level: u8, ox: f64, oy: f64, l: f64, reach_m: f64, cam_reach_m: f64) -> Option<bool> {
        let factor = self.config.dist_factor();
        let slack = |value: f64| value.abs() * ROUND_SLACK + ROUND_SLACK;
        let [cx, cy] = self.cam;
        let (low, high) = (self.altitude - reach_m, self.altitude + reach_m);
        let by_distance = if level < self.config.max_level {
            let near = (cx - ox).abs().min((cx - (ox + l)).abs()).max((cy - oy).abs().min((cy - (oy + l)).abs()));
            let dist_lo = (low / factor).max(0.0).max((near - cam_reach_m).max(0.0)).max(self.edge_gap());
            let dist_hi = (high / factor).max(0.0).max(near + cam_reach_m).max(self.edge_gap());
            let lat = self.lateral(self.cam, ox, oy, l);
            let (lat_lo, lat_hi) = ((lat - cam_reach_m).max(0.0), lat + cam_reach_m);
            let radius = self.config.radius;
            let fall = |lat: f64, protect: f64| if lat <= protect && protect > 0.0 { 1.0 } else { 1.0 / (1.0 + (lat - protect).max(0.0) / protect) };
            let split_lo = l * self.split_share(self.split_dist * far_floor_at(high).max(fall(lat_hi, near_protect_at(radius, low))), lat_hi + slack(lat_hi));
            let split_hi = l * self.split_share(self.split_dist * far_floor_at(low).max(fall(lat_lo, near_protect_at(radius, high))), lat_lo - slack(lat_lo));
            if dist_hi + slack(dist_hi) < split_lo - slack(split_lo) {
                Some(true)
            } else if dist_lo - slack(dist_lo) > split_hi + slack(split_hi) {
                Some(false)
            } else {
                None
            }
        } else {
            Some(false)
        };
        let by_floor = match self.floor {
            None => Some(false),
            Some(floor) if !(l > floor.leaf_m && level < LEVEL_CEILING) => Some(false),
            Some(floor) => {
                let gap = (ox - cx).max(0.0).max(cx - (ox + l)).max((oy - cy).max(0.0).max(cy - (oy + l)));
                let far = (cx - ox).abs().max((cx - (ox + l)).abs()).max((cy - oy).abs().max((cy - (oy + l)).abs()));
                let (term_lo, term_hi) = (((floor.term_input - reach_m) / factor).max(0.0), ((floor.term_input + reach_m) / factor).max(0.0));
                let (gap_lo, gap_hi) = (term_lo.max((gap - cam_reach_m).max(0.0)), term_hi.max(gap + cam_reach_m));
                let (far_lo, far_hi) = (term_lo.max((far - cam_reach_m).max(0.0)), term_hi.max(far + cam_reach_m));
                let (inner_lo, inner_hi) = (floor.inner_reach - reach_m, floor.inner_reach + reach_m);
                let outer = floor.outer_reach;
                if gap_hi + slack(gap_hi) < outer - slack(outer) && far_lo - slack(far_lo) > inner_hi + slack(inner_hi) {
                    Some(true)
                } else if gap_lo - slack(gap_lo) > outer + slack(outer) || far_hi + slack(far_hi) < inner_lo - slack(inner_lo) {
                    Some(false)
                } else {
                    None
                }
            }
        };
        match (by_distance, by_floor) {
            (Some(true), _) | (_, Some(true)) => Some(true),
            (Some(false), Some(false)) => Some(false),
            _ => None,
        }
    }

    fn record(&mut self, moving_cam: bool, level: u8, tx: u32, ty: u32, ox: f64, oy: f64, l: f64, code: u64) -> f64 {
        let split = self.splits(level, ox, oy, l);
        let reaches: &[f64] = if moving_cam { &CAMERA_REACHES_M } else { &ALTITUDE_REACHES_M };
        let mut reach = reaches.iter().copied().find(|reach| self.holds_over(level, ox, oy, l, *reach, if moving_cam { *reach } else { 0.0 }) == Some(split)).unwrap_or(NOT_REUSABLE);
        if split {
            for (dx, dy, quarter) in CHILD_QUARTERS {
                let hl = l / 2.0;
                let (cx, cy) = (if dx == 0 { ox } else { ox + hl }, if dy == 0 { oy } else { oy + hl });
                reach = reach.min(self.record(moving_cam, level + 1, 2 * tx + dx, 2 * ty + dy, cx, cy, hl, code | quarter << child_bit(level)));
            }
        } else {
            self.push_leaf(level, tx, ty, code);
        }
        reach
    }
}

const ALTITUDE_REACHES_M: [f64; 10] = [4096.0, 1024.0, 256.0, 64.0, 16.0, 4.0, 1.0, 0.25, 0.0625, 0.015_625];
const CAMERA_REACHES_M: [f64; 10] = [64.0, 16.0, 4.0, 1.0, 0.25, 0.0625, 0.015_625, 0.003_906_25, 0.000_976_562_5, 0.000_244_140_625];
const FAST_INPUT_SHARE: f64 = 0.5;
const NOT_REUSABLE: f64 = -1.0;
const ROUND_SLACK: f64 = 1e-9;
const FIRST_BACKOFF_WALKS: u32 = 4;
const LONGEST_BACKOFF_WALKS: u32 = 64;

#[derive(Clone, Copy, PartialEq)]
struct FaceInputs {
    radius: u64,
    max_level: u8,
    split_factor: u64,
    viewport_height: u64,
    fov_y_rad: u64,
    cam: [u64; 2],
    floor: Option<(u64, u64, bool)>,
    far: Option<[u64; 3]>,
}

#[derive(Clone, Copy, Default)]
struct FaceReference {
    cam: [f64; 2],
    altitude: f64,
    clearance: f64,
    inner_reach: f64,
}

impl FaceReference {
    fn moved(&self, other: &FaceReference, moving_cam: bool) -> f64 {
        let altitude = (self.altitude - other.altitude).abs();
        if !moving_cam {
            return altitude;
        }
        altitude.max((self.cam[0] - other.cam[0]).abs()).max((self.cam[1] - other.cam[1]).abs()).max((self.clearance - other.clearance).abs()).max((self.inner_reach - other.inner_reach).abs())
    }
}

#[derive(Default)]
struct FarFace {
    inputs: Option<FaceInputs>,
    reference: FaceReference,
    previous: Option<FaceReference>,
    last_reach: Option<f64>,
    reach: f64,
    hits: u32,
    backoff: u32,
    cooldown: u32,
    leaves: Vec<NodeKey>,
    codes: Vec<u64>,
}

pub static FAR_FACE_CACHE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

#[derive(Default)]
pub struct FarFaceCache {
    faces: [FarFace; FACE_COUNT],
    pub reused: u64,
    pub recorded: u64,
    pub walked: u64,
    pub too_fast: u64,
    pub camera_face_reused: u64,
}

impl FarFaceCache {
    pub fn select(&mut self, config: &QuadtreeConfig, camera: DVec3, camera_altitude: f64) -> (Vec<NodeKey>, Vec<u64>) {
        let selected = self.select_reusing(config, camera, camera_altitude);
        #[cfg(test)]
        assert!(selected == select_coded_leaves(config, camera, camera_altitude), "the far-face cache differs from a full walk");
        selected
    }

    fn select_reusing(&mut self, config: &QuadtreeConfig, camera: DVec3, camera_altitude: f64) -> (Vec<NodeKey>, Vec<u64>) {
        let radius = config.radius;
        let near_face = pick_face(camera);
        let mut leaves = Vec::with_capacity(LEAF_CAPACITY_HINT);
        let mut codes = Vec::with_capacity(LEAF_CAPACITY_HINT);
        let cacheable = config.aim.is_none() && camera.is_finite() && camera_altitude.is_finite() && FAR_FACE_CACHE.load(std::sync::atomic::Ordering::Relaxed);
        for (face, cached) in self.faces.iter_mut().enumerate() {
            if !cacheable {
                face_walk(config, camera, camera_altitude, face, near_face, &mut leaves, &mut codes).recurse(0, 0, 0, -radius, -radius, 2.0 * radius, 0);
                continue;
            }
            let moving_cam = face == near_face;
            let cam = face_local(face, camera, radius);
            let floor = config.near_floor.filter(|_| moving_cam);
            let (clearance, inner_reach) = floor.map_or((0.0, 0.0), |floor| (floor.ground_clearance_m.unwrap_or(0.0), floor.leaf_m * floor.inner_span_leaves));
            let now = FaceReference { cam, altitude: camera_altitude, clearance, inner_reach };
            let inputs = FaceInputs {
                radius: radius.to_bits(),
                max_level: config.max_level,
                split_factor: config.split_factor.to_bits(),
                viewport_height: config.viewport_height.to_bits(),
                fov_y_rad: config.fov_y_rad.to_bits(),
                cam: if moving_cam { [u64::MAX; 2] } else { cam.map(f64::to_bits) },
                floor: floor.map(|floor| (floor.leaf_m.to_bits(), floor.span_leaves.to_bits(), floor.ground_clearance_m.is_some())),
                far: config.far_detail.map(|detail| FarTerms::new(detail, camera, radius, face, near_face)).map(|far| [far.detail.beyond_face_m, far.detail.split, far.edge_gap].map(f64::to_bits)),
            };
            let step = cached.previous.map(|previous| now.moved(&previous, moving_cam));
            cached.previous = Some(now);
            if cached.inputs == Some(inputs) && now.moved(&cached.reference, moving_cam) <= cached.reach {
                cached.hits += 1;
                self.reused += 1;
                self.camera_face_reused += u64::from(moving_cam);
                leaves.extend_from_slice(&cached.leaves);
                codes.extend_from_slice(&cached.codes);
                continue;
            }
            if cached.inputs.is_some() && cached.hits == 0 {
                cached.backoff = (cached.backoff * 2).clamp(FIRST_BACKOFF_WALKS, LONGEST_BACKOFF_WALKS);
                cached.cooldown = cached.backoff;
                cached.inputs = None;
            }
            let too_fast = matches!((step, cached.last_reach), (Some(step), Some(reach)) if step > reach * FAST_INPUT_SHARE);
            if cached.cooldown > 0 || too_fast {
                cached.cooldown = cached.cooldown.saturating_sub(1);
                self.walked += 1;
                self.too_fast += u64::from(too_fast);
                face_walk(config, camera, camera_altitude, face, near_face, &mut leaves, &mut codes).recurse(0, 0, 0, -radius, -radius, 2.0 * radius, 0);
                continue;
            }
            if cached.hits > 0 {
                cached.backoff = 0;
            }
            self.recorded += 1;
            let mut face_leaves = std::mem::take(&mut cached.leaves);
            let mut face_codes = std::mem::take(&mut cached.codes);
            face_leaves.clear();
            face_codes.clear();
            let reach = face_walk(config, camera, camera_altitude, face, near_face, &mut face_leaves, &mut face_codes).record(moving_cam, 0, 0, 0, -radius, -radius, 2.0 * radius, 0);
            leaves.extend_from_slice(&face_leaves);
            codes.extend_from_slice(&face_codes);
            *cached = FarFace { inputs: Some(inputs), reference: now, previous: Some(now), last_reach: Some(reach.max(0.0)), reach, hits: 0, backoff: cached.backoff, cooldown: 0, leaves: face_leaves, codes: face_codes };
        }
        (leaves, codes)
    }
}

#[cfg(test)]
pub fn select_leaves(config: &QuadtreeConfig, camera: DVec3, camera_altitude: f64) -> Vec<NodeKey> {
    select_coded_leaves(config, camera, camera_altitude).0
}

const CHILD_QUARTERS: [(u32, u32, u64); 4] = [(0, 0, 0), (1, 0, 1), (0, 1, 2), (1, 1, 3)];

fn child_bit(level: u8) -> u32 {
    2 * (31 - u32::from(level))
}

fn near_protect_at(radius: f64, altitude: f64) -> f64 {
    let horizon = (2.0 * radius * altitude.max(0.0)).sqrt();
    (altitude * 2.0).max(horizon * 0.2).max(NEAR_PROTECT_FLOOR_M * (radius / REFERENCE_RADIUS))
}

fn far_floor_at(altitude: f64) -> f64 {
    let far_octaves = (altitude.max(FAR_FLOOR_KNEE_M) / FAR_FLOOR_KNEE_M).log2();
    (0.60 - far_octaves * 0.05).min(0.60).max(0.30)
}

fn face_walk<'a>(config: &'a QuadtreeConfig, camera: DVec3, camera_altitude: f64, face: usize, near_face: usize, leaves: &'a mut Vec<NodeKey>, codes: &'a mut Vec<u64>) -> FaceWalk<'a> {
    let radius = config.radius;
    let altitude_term = (camera_altitude / config.dist_factor()).max(0.0);
    FaceWalk {
        face: face as u8,
        config,
        altitude: camera_altitude,
        cam: face_local(face, camera, radius),
        aim: config.aim.map(|aim| face_local(face, aim, radius)),
        altitude_term,
        near_protect: near_protect_at(radius, camera_altitude),
        far_floor: far_floor_at(camera_altitude),
        split_dist: config.split_dist(),
        floor: config.near_floor.filter(|_| face == near_face).map(|floor| FloorTerms::new(floor, config, altitude_term)),
        own_face: face == near_face,
        far: config.far_detail.map(|detail| FarTerms::new(detail, camera, radius, face, near_face)),
        leaves,
        codes,
    }
}

pub fn select_coded_leaves(config: &QuadtreeConfig, camera: DVec3, camera_altitude: f64) -> (Vec<NodeKey>, Vec<u64>) {
    let radius = config.radius;
    let near_face = pick_face(camera);
    let mut leaves = Vec::with_capacity(LEAF_CAPACITY_HINT);
    let mut codes = Vec::with_capacity(LEAF_CAPACITY_HINT);
    for face in 0..FACE_COUNT {
        face_walk(config, camera, camera_altitude, face, near_face, &mut leaves, &mut codes).recurse(0, 0, 0, -radius, -radius, 2.0 * radius, 0);
    }
    (leaves, codes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{cases, close, parse};

    const FIXTURE: &str = include_str!("../../../../testdata/parity/spoint-planet-quadtree.json");

    fn vec3(value: &serde_json::Value) -> DVec3 {
        DVec3::new(value[0].as_f64().unwrap(), value[1].as_f64().unwrap(), value[2].as_f64().unwrap())
    }

    fn near_floor(value: &serde_json::Value) -> Option<NearFloor> {
        if value.is_null() {
            return None;
        }
        NearFloor::new(value["leafM"].as_f64().unwrap(), value["spanLeaves"].as_f64().unwrap(), value["groundClearanceM"].as_f64(), value["innerSpanLeaves"].as_f64().unwrap())
    }

    fn key(face: u64, level: u64, x: u64, y: u64) -> NodeKey {
        NodeKey { face: face as u8, level: level as u8, x: x as u32, y: y as u32 }
    }

    fn parse_leaves(text: &str) -> Vec<NodeKey> {
        text.split(' ')
            .map(|leaf| {
                let [f, l, x, y]: [u64; 4] = leaf.split(':').map(|n| n.parse().unwrap()).collect::<Vec<_>>().try_into().unwrap();
                key(f, l, x, y)
            })
            .collect()
    }

    const COLLIDER_SPACING_M: f64 = 256.0 / 127.0;
    const COLLIDER_EXTENT_M: f64 = 256.0;
    const SMALL_RADIUS_M: f64 = 63_600.0;

    fn collider_field() -> NearField {
        NearField::new(crate::planet_lod::near_field::NearFieldOptions { spacing_m: Some(COLLIDER_SPACING_M), extent_m: Some(COLLIDER_EXTENT_M), ..Default::default() }).unwrap()
    }

    fn ground_camera(radius: f64, clearance: f64) -> DVec3 {
        DVec3::new(0.3, 0.8, 0.5).normalize() * (radius + 30.0 + clearance)
    }

    #[test]
    fn the_far_face_cache_equals_the_full_walk_and_reuses_faces_at_a_steady_altitude() {
        let radius = SMALL_RADIUS_M;
        let plain = QuadtreeConfig { max_level: 14, ..QuadtreeConfig::reference(radius, 720.0, 1.0) };
        let field = collider_field();
        let mut cache = FarFaceCache::default();
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut direction = DVec3::new(0.3, 0.8, 0.5).normalize();
        let mut altitude: f64 = 2.0;
        let mut target = 60.0;
        for step in 0..3000 {
            if step % 250 == 0 {
                target = [2.0, 60.0, 400.0, 3000.0, 0.5, 60.0][(random() * 6.0) as usize % 6];
            }
            altitude += (target - altitude) * if step % 500 < 250 { 0.05 } else { 0.002 };
            let east = DVec3::Y.cross(direction).try_normalize().unwrap_or(DVec3::X);
            let north = direction.cross(east);
            let heading = random() * std::f64::consts::TAU;
            let metres = if step % 600 == 599 { 20_000.0 } else { 0.1 + random() * 15.0 };
            direction = (direction * radius + (east * heading.cos() + north * heading.sin()) * metres).normalize();
            let ground = 30.0 + 12.0 * (step as f64 * 0.013).sin();
            let camera = direction * (radius + ground + altitude);
            let config = if (step / 700) % 2 == 0 { plain.clone().with_near_field(field, camera, ground) } else { plain.clone() };
            cache.select(&config, camera, camera.length() - radius);
        }
        assert!(cache.reused > cache.recorded, "{} reused faces against {} recorded: the far faces were rarely reused", cache.reused, cache.recorded);
    }

    #[test]
    fn a_settling_camera_reuses_its_own_face_and_matches_the_full_walk() {
        let radius = SMALL_RADIUS_M;
        let plain = QuadtreeConfig { max_level: 14, ..QuadtreeConfig::reference(radius, 720.0, 1.0) };
        let field = collider_field();
        let mut cache = FarFaceCache::default();
        let mut state: u64 = 0x2545_f491_4f6c_dd1d;
        let mut random = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        let rest = DVec3::new(0.3, 0.8, 0.5).normalize();
        for step in 0..1500 {
            let ground = 30.0;
            let jitter = if step % 500 < 400 { 1e-4 } else { 0.5 };
            let direction = (rest * radius + DVec3::new(random(), random(), random()) * jitter).normalize();
            let altitude = 2.0 + random() * jitter;
            let camera = direction * (radius + ground + altitude);
            let config = if step < 750 { plain.clone().with_near_field(field, camera, ground) } else { plain.clone() };
            cache.select(&config, camera, camera.length() - radius);
        }
        assert!(cache.camera_face_reused > 500, "the camera's face was reused {} times while the camera settled", cache.camera_face_reused);
    }

    fn random_shares(seed: u64) -> impl FnMut() -> f64 {
        let mut state = seed;
        move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 11) as f64 / (1u64 << 53) as f64
        }
    }

    #[test]
    fn no_step_on_a_face_covers_less_ground_than_the_far_detail_allows_for() {
        let at = |u: f64, v: f64| DVec3::new((PI / 4.0 * u).tan(), (PI / 4.0 * v).tan(), 1.0).normalize();
        let step = 1e-5;
        let mut least = f64::INFINITY;
        for u in 0..=40 {
            for v in 0..=40 {
                let (u, v) = (f64::from(u) / 40.0, f64::from(v) / 40.0);
                for along in -20..=20 {
                    let along = f64::from(along) / 20.0;
                    for (du, dv) in [(1.0, along), (along, 1.0)] {
                        least = least.min((at(u + du * step, v + dv * step) - at(u, v)).length() / step);
                    }
                }
            }
        }
        assert!((LEAST_GROUND_PER_FACE_METRE..LEAST_GROUND_PER_FACE_METRE * 1.02).contains(&least), "a face metre covers {least} m of ground at the least");
    }

    #[test]
    fn far_detail_keeps_every_leaf_within_its_reach_and_drops_most_beyond_it() {
        const WITHIN_M: f64 = 150.0;
        let radius = SMALL_RADIUS_M;
        let mut random = random_shares(0x51_7cc1_b727_220a);
        let mut near_an_edge = 0;
        for step in 0..60 {
            let direction = if step % 3 == 0 {
                DVec3::new(1.0, 1.0 - random() * 0.01, random() - 0.5)
            } else {
                DVec3::new(random() - 0.5, random() - 0.5, random() - 0.5)
            }
            .normalize();
            let camera = direction * (radius + 5.0 + random() * 40.0);
            near_an_edge += usize::from(FarTerms::new(FarDetail::beyond(WITHIN_M), camera, radius, (pick_face(camera) + 1) % FACE_COUNT, pick_face(camera)).edge_gap < WITHIN_M);
            let whole = QuadtreeConfig { max_level: 13, ..QuadtreeConfig::reference(radius, 720.0, PI / 4.0) }.with_near_field(collider_field(), camera, 0.0);
            let cut = QuadtreeConfig { far_detail: Some(FarDetail::beyond(WITHIN_M)), ..whole.clone() };
            let [whole, cut] = [whole, cut].map(|config| select_leaves(&config, camera, camera.length() - radius));
            let touches = |key: &NodeKey| (0..=8).any(|u| (0..=8).any(|v| (key.dir(f64::from(u) / 8.0, f64::from(v) / 8.0) - direction).length() * radius <= WITHIN_M));
            let near = |leaves: &[NodeKey]| leaves.iter().copied().filter(touches).collect::<Vec<_>>();
            let kept = near(&cut);
            assert!(!kept.is_empty() && kept == near(&whole), "the ground within {WITHIN_M} m of {direction} changed");
            if step % 3 != 0 {
                assert!(cut.len() * 10 < whole.len() * 7, "{} leaves of {} are left at {direction}", cut.len(), whole.len());
            }
        }
        assert!(near_an_edge > 0, "no camera stood beside a face edge");
    }

    #[test]
    fn the_face_cache_equals_the_full_walk_with_far_detail() {
        let radius = SMALL_RADIUS_M;
        let mut random = random_shares(0x2545_f491_4f6c_dd1d);
        let mut cache = FarFaceCache::default();
        let mut direction = DVec3::new(1.0, 0.999, 0.2).normalize();
        for step in 0..1500 {
            let metres = if step % 200 < 150 { 1e-4 } else { random() * 3.0 };
            direction = (direction * radius + (DVec3::new(random(), random(), random()) - 0.5) * metres).normalize();
            let camera = direction * (radius + 20.0 + random() * metres);
            let config = QuadtreeConfig { max_level: 13, far_detail: Some(FarDetail::beyond(150.0)), ..QuadtreeConfig::reference(radius, 720.0, PI / 4.0) }.with_near_field(collider_field(), camera, 0.0);
            cache.select(&config, camera, camera.length() - radius);
        }
        assert!(cache.camera_face_reused > 0 && cache.reused > cache.camera_face_reused, "{} reused, {} of them the camera's face", cache.reused, cache.camera_face_reused);
    }

    #[test]
    fn the_near_floor_is_the_collider_tile_with_the_reference_reach() {
        let tile_m = 9.0 * COLLIDER_SPACING_M;
        let covered_tiles = (COLLIDER_EXTENT_M / 2.0 / tile_m).floor();
        let camera = ground_camera(SMALL_RADIUS_M, 2.0);
        let floor = near_floor_at(&collider_field(), camera, SMALL_RADIUS_M, 30.0).unwrap();
        let cam = face_local(pick_face(camera), camera, SMALL_RADIUS_M);
        let gpf = ground_per_face_metre(cam, SMALL_RADIUS_M, COLLIDER_EXTENT_M / 2.0);
        let outer_span = (covered_tiles * tile_m / 2.0 + tile_m) / 0.6 / tile_m;
        let inner_span = ((covered_tiles * tile_m / (2.0 * gpf) - tile_m) / tile_m).max(0.0);
        let want = NearFloor::new(tile_m, outer_span, Some(2.0), inner_span).unwrap();
        assert_eq!(floor.leaf_m, want.leaf_m);
        close(floor.span_leaves, want.span_leaves, 1e-12, "outer span");
        close(floor.inner_span_leaves, want.inner_span_leaves, 1e-12, "inner span");
        close(floor.ground_clearance_m.unwrap(), 2.0, 1e-6, "ground clearance");
    }

    #[test]
    fn ground_per_face_metre_is_a_quarter_turn_per_face_at_the_face_centre_and_spreads_over_the_footprint() {
        close(ground_per_face_metre([0.0, 0.0], SMALL_RADIUS_M, 0.0), PI / 4.0, 1e-6, "face centre");
        let (radius, half_span) = (100.0, 50.0);
        let cam = [20.0, -10.0];
        let spread = ground_per_face_metre(cam, radius, half_span);
        let samples = [-1.0, 0.0, 1.0].into_iter().flat_map(|su| [-1.0, 0.0, 1.0].into_iter().map(move |sv| ground_per_face_metre([cam[0] + su * half_span, cam[1] + sv * half_span], radius, 0.0)));
        close(spread, samples.fold(0.0, f64::max), 1e-12, "spread is the worst of the nine samples");
    }

    #[test]
    fn the_floor_follows_the_camera_clearance_and_keeps_the_config_floor_without_a_field() {
        let config = QuadtreeConfig::reference(SMALL_RADIUS_M, 720.0, 1.0).with_near_field(collider_field(), ground_camera(SMALL_RADIUS_M, 0.5), 30.0);
        let higher = config.at(ground_camera(SMALL_RADIUS_M, 40.0), 30.0);
        close(config.near_floor.unwrap().ground_clearance_m.unwrap(), 0.5, 1e-6, "clearance at construction");
        close(higher.near_floor.unwrap().ground_clearance_m.unwrap(), 40.0, 1e-6, "clearance follows the camera");
        let fixed = QuadtreeConfig { near_floor: NearFloor::new(10.0, 3.0, None, 0.0), ..QuadtreeConfig::reference(SMALL_RADIUS_M, 720.0, 1.0) };
        assert_eq!(fixed.at(ground_camera(SMALL_RADIUS_M, 40.0), 30.0).near_floor, fixed.near_floor);
    }

    #[test]
    fn defaults_match_spoint() {
        let defaults = &parse(FIXTURE)["defaults"];
        let config = QuadtreeConfig::reference(REFERENCE_RADIUS, 1080.0, 1.0);
        assert_eq!(config.max_level as u64, defaults["maxLevel"].as_u64().unwrap());
        assert_eq!(config.split_factor, defaults["splitFactor"].as_f64().unwrap());
        assert_eq!(REFERENCE_RADIUS, defaults["radius"].as_f64().unwrap());
        assert_eq!(LOD_STEP, defaults["lodStep"].as_f64().unwrap());
        assert_eq!(LOD_POP_ALTITUDE_MUL, defaults["popAltitudeMul"].as_f64().unwrap());
    }

    #[test]
    fn leaf_sets_match_spoint() {
        let fixture = parse(FIXTURE);
        let all = cases(&fixture, "cases");
        assert_eq!(all.len(), 172);
        for case in all {
            let name = case["name"].as_str().unwrap();
            let radius = case["radius"].as_f64().unwrap();
            let camera = vec3(&case["camera"]);
            let mut config = QuadtreeConfig::reference(radius, case["viewportH"].as_f64().unwrap(), case["fovDegrees"].as_f64().unwrap() / 180.0 * PI);
            config.max_level = case["maxLevel"].as_u64().unwrap() as u8;
            config.split_factor = case["splitFactor"].as_f64().unwrap();
            config.near_floor = near_floor(&case["nearFloor"]);
            close(config.split_dist(), case["splitDist"].as_f64().unwrap(), 1e-12, name);
            config.aim = (!case["forward"].is_null()).then(|| aim_ground_point(camera, vec3(&case["forward"]), radius)).flatten();
            assert_eq!(config.aim.is_some(), !case["aim"].is_null(), "{name}: aim presence");
            if let Some(aim) = config.aim {
                let want = vec3(&case["aim"]);
                close(aim.distance(want), 0.0, 1e-6 * radius, name);
            }
            let leaves = select_leaves(&config, camera, camera.length() - radius);
            let want = parse_leaves(case["leaves"].as_str().unwrap());
            assert_eq!(leaves.len(), case["leafCount"].as_u64().unwrap() as usize, "{name}: leaf count");
            assert!(leaves == want, "{name}: leaf set differs from spoint");
        }
    }

    #[test]
    fn node_geometry_matches_spoint() {
        let fixture = parse(FIXTURE);
        let nodes = cases(&fixture, "nodes");
        assert_eq!(nodes.len(), 111);
        for node in nodes {
            let k = key(node["face"].as_u64().unwrap(), node["level"].as_u64().unwrap(), node["x"].as_u64().unwrap(), node["y"].as_u64().unwrap());
            let name = format!("{k:?}");
            close(k.size_m(node["radius"].as_f64().unwrap()), node["size"].as_f64().unwrap(), 1e-9, &name);
            for corner in node["corners"].as_array().unwrap() {
                let uv = corner["uv"].as_array().unwrap();
                let got = k.dir(uv[0].as_f64().unwrap(), uv[1].as_f64().unwrap());
                let want = vec3(&corner["dir"]);
                close(got.distance(want), 0.0, 1e-9, &format!("{name} dir {uv:?}"));
            }
            close(k.centre_dir().distance(vec3(&node["corners"][4]["dir"])), 0.0, 1e-9, &name);
            let want_children: Vec<NodeKey> = node["children"].as_array().unwrap().iter().map(|c| key(k.face as u64, c[0].as_u64().unwrap(), c[1].as_u64().unwrap(), c[2].as_u64().unwrap())).collect();
            assert_eq!(k.children().to_vec(), want_children, "{name}: children");
            let want_parent = (!node["parent"].is_null()).then(|| key(k.face as u64, node["parent"][0].as_u64().unwrap(), node["parent"][1].as_u64().unwrap(), node["parent"][2].as_u64().unwrap()));
            assert_eq!(k.parent(), want_parent, "{name}: parent");
        }
    }
}
