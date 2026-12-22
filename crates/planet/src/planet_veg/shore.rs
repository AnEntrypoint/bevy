use super::context::{ChunkFrame, ChunkLayout, PlacementCell, PlacementContext, Surface, TangentFrame, hash3, quat_mul_f32, rand, smoothstep, tangent_frame, tangent_frame_quat, tangent_to_local, value_noise3};
use super::gpu::buffers::RockRecord;
use super::rock;
use crate::height::ops_jsgen::V3;
use crate::height::placement::PlacementLattice;
use crate::planet_lod::guard;
use crate::planet_lod::yield_slice::yield_slice;
use crate::vec3::{dot, normalise};
use libm::{atan2, cos, hypot, sin, sqrt};
use std::f64::consts::{PI, TAU};

pub const SHORE_KEY: u64 = 1 << 32;
pub const PALM: u32 = 0;
pub const THICKET: u32 = 3;
pub const TUSSOCK: u32 = 6;
pub const CREEPER: u32 = 8;
pub const LEAF_LITTER: u32 = 9;
pub const SEAWEED: u32 = 10;
pub const SHELLS: u32 = 11;
pub const DRIFTWOOD: u32 = 12;
pub const CONTACT_SHADE: u32 = 13;
pub const FIRST_CLASS: u32 = rock::TYPES;

const CHUNK_M: f64 = 32.0;
const LAYOUT: ChunkLayout = ChunkLayout { chunk_m: CHUNK_M, cell_m: 4.0, grid: 8.0, jitter_m: 1.7, seed_salt: 0x5ea5, k_x: 0, k_z: 1 };
const SITE_SEED: u32 = 0x5ea;
const DUNE_SEED: u32 = 0x5ea1;
const GROVE_SEED: u32 = 0x5ea2;
const LINE_SEED: u32 = 0x5ea3;
const LOWEST_CHUNK_M: f64 = -14.0;
const HIGHEST_CHUNK_M: f64 = 24.0;
const LOWEST_SITE_M: f64 = 0.12;
const HIGHEST_SITE_M: f64 = 10.0;
const STEEPEST: f64 = 0.62;
const SLOPE_STEP_M: f64 = 0.8;
const COAST_RAYS: u32 = 12;
const COAST_REACHES_M: [f64; 3] = [35.0, 80.0, 150.0];
const TIDE_LINE_M: f64 = 0.78;
const TIDE_LINE_WANDER_M: f64 = 0.36;
const TIDE_LINE_WIDTH_M: f64 = 0.26;
const SHRUB_WARMTH: [f64; 2] = [0.18, 0.34];
const PALM_WARMTH: [f64; 2] = [0.36, 0.56];

const K_KIND: i32 = 10;
const K_CLASS: i32 = 11;
const K_SCALE: i32 = 12;
const K_YAW: i32 = 13;
const K_PHASE: i32 = 14;
const K_FLOOR: i32 = 15;
const K_FLOOR_CLASS: i32 = 16;
const K_COMPANIONS: i32 = 17;

pub fn fits(lattice: &PlacementLattice) -> bool {
    6.0 * lattice.chunks_per_face * lattice.chunks_per_face <= SHORE_KEY as f64
}

pub fn is_shore(key: u64) -> bool {
    key & SHORE_KEY != 0
}

pub fn plain_key(key: u64) -> u64 {
    key & !SHORE_KEY
}

struct Coast {
    seaward: V3,
}

impl Coast {
    fn around(ctx: &PlacementContext, frame: &ChunkFrame) -> Option<Self> {
        let mut pull = [0.0; 3];
        let mut wet = 0;
        for reach in COAST_REACHES_M {
            for ray in 0..COAST_RAYS {
                let turn = TAU * f64::from(ray) / f64::from(COAST_RAYS);
                let level: V3 = [0, 1, 2].map(|axis| frame.basis.east[axis] * cos(turn) + frame.basis.north[axis] * sin(turn));
                let dir = normalise([0, 1, 2].map(|axis| frame.basis.up[axis] * frame.radius + level[axis] * reach));
                if ctx.planet.height(dir, ctx.radius) < 0.0 {
                    wet += 1;
                    (0..3).for_each(|axis| pull[axis] += level[axis] / reach);
                }
            }
        }
        let strength = sqrt(dot(pull, pull));
        (wet > 0).then(|| Self { seaward: if strength > 1.0e-9 { pull.map(|part| part / strength) } else { frame.basis.east } })
    }
}

struct Site {
    surface: Surface,
    tangent: TangentFrame,
    elevation: f64,
}

impl Site {
    fn at(ctx: &PlacementContext, frame: &ChunkFrame, dir: V3) -> Option<Self> {
        let surface = ctx.surface_along_dir(frame, dir)?;
        let elevation = surface.rho - ctx.radius;
        (LOWEST_SITE_M..HIGHEST_SITE_M).contains(&elevation).then(|| Self { surface, tangent: tangent_frame(frame, normalise(dir)), elevation })
    }

    fn beside(&self, ctx: &PlacementContext, frame: &ChunkFrame, turn: f64, away: f64) -> Option<Self> {
        let point = [0, 1, 2].map(|axis| self.tangent.up[axis] * self.surface.rho + (self.tangent.east[axis] * cos(turn) + self.tangent.north[axis] * sin(turn)) * away);
        Self::at(ctx, frame, normalise(point))
    }

    fn upright(&self, yaw: f64) -> [f32; 4] {
        quat_mul_f32(tangent_frame_quat(&self.tangent), yaw_quat(yaw))
    }

    fn lying(&self, slope: [f64; 2], yaw: f64) -> [f32; 4] {
        let level = quat_mul_f32(slope_quat(slope), yaw_quat(yaw)).map(f64::from);
        quat_mul_f32(tangent_frame_quat(&self.tangent), level)
    }

    fn sunk(&self, depth_m: f64) -> [f32; 3] {
        let down = tangent_to_local(&self.tangent, 0.0, -depth_m, 0.0);
        std::array::from_fn(|axis| (self.surface.at[axis] + down[axis]) as f32)
    }
}

fn yaw_quat(yaw: f64) -> [f64; 4] {
    [0.0, sin(yaw * 0.5), 0.0, cos(yaw * 0.5)]
}

fn slope_quat(slope: [f64; 2]) -> [f64; 4] {
    let normal = normalise([-slope[0], 1.0, -slope[1]]);
    let raw = [normal[2], 0.0, -normal[0], 1.0 + normal[1]];
    let size = sqrt(raw.iter().map(|part| part * part).sum::<f64>());
    raw.map(|part| part / size)
}

fn yaw_towards(east: f64, north: f64) -> f64 {
    atan2(-north, east)
}

struct Plot<'a> {
    ctx: &'a PlacementContext<'a>,
    frame: &'a ChunkFrame,
    coast: Coast,
    warmth: f64,
    humidity: f64,
    plants: Vec<RockRecord>,
    shades: Vec<RockRecord>,
}

fn span(low: f64, high: f64, share: f64) -> f64 {
    low + (high - low) * share
}

impl Plot<'_> {
    fn put(&mut self, class: u32, at: [f32; 3], rotation: [f32; 4], scale: f64, phase: f64) {
        self.plants.push(RockRecord { local_position: at, scale: scale as f32, rotation, squash: 1.0, variant: phase as f32, kind: FIRST_CLASS + class });
    }

    fn shade(&mut self, site: &Site, slope: [f64; 2], radius: f64) {
        self.shades.push(RockRecord { local_position: site.sunk(-0.02), scale: radius as f32, rotation: site.lying(slope, 0.0), squash: 1.0, variant: 0.0, kind: FIRST_CLASS + CONTACT_SHADE });
    }

    fn classify(&mut self, cell: &PlacementCell) {
        let Some(site) = Site::at(self.ctx, self.frame, cell.dir) else { return };
        let hash = hash3(SITE_SEED ^ self.ctx.seed, cell.row, cell.j);
        let line = TIDE_LINE_M + TIDE_LINE_WANDER_M * (value_noise3(LINE_SEED, cell.sea, 11.0) - 0.5);
        if site.elevation < line + TIDE_LINE_WIDTH_M {
            self.wrack(&site, hash, line, cell.area);
        } else {
            self.plant(&site, cell, hash);
        }
    }

    fn slope(&self, site: &Site) -> Option<[f64; 2]> {
        self.ctx.radial_slope(self.frame, &site.tangent, site.surface.rho, SLOPE_STEP_M).filter(|slope| hypot(slope[0], slope[1]) < STEEPEST)
    }

    fn wrack(&mut self, site: &Site, hash: u32, line: f64, area: f64) {
        let in_line = (site.elevation - line).abs() < TIDE_LINE_WIDTH_M;
        if rand(hash, K_KIND) >= if in_line { 0.78 } else { 0.1 } * area {
            return;
        }
        let Some(slope) = self.slope(site) else { return };
        let pick = rand(hash, K_CLASS);
        let along_shore = yaw_towards(-slope[1], slope[0]) + if rand(hash, K_FLOOR) < 0.5 { 0.0 } else { PI };
        let yaw = along_shore + (rand(hash, K_YAW) - 0.5) * 0.9;
        let (size, phase) = (rand(hash, K_SCALE), rand(hash, K_PHASE));
        if !in_line || pick < 0.26 {
            self.put(SHELLS, site.sunk(0.0), site.lying(slope, TAU * rand(hash, K_YAW)), span(0.7, 1.15, size), phase);
        } else if pick < 0.88 {
            self.put(SEAWEED, site.sunk(0.01), site.lying(slope, yaw), span(0.45, 1.25, size * size), phase);
        } else {
            let length = span(1.0, 2.6, size);
            self.put(DRIFTWOOD, site.sunk(0.015 * length), site.lying(slope, yaw), length, phase);
            self.shade(site, slope, 0.42 * length);
        }
    }

    fn plant(&mut self, site: &Site, cell: &PlacementCell, hash: u32) {
        let height = site.elevation;
        let dune = value_noise3(DUNE_SEED, cell.sea, 13.0);
        let grove = value_noise3(GROVE_SEED, cell.sea, 38.0);
        let warm = smoothstep(PALM_WARMTH[0], PALM_WARMTH[1], self.warmth);
        let mild = smoothstep(SHRUB_WARMTH[0], SHRUB_WARMTH[1], self.warmth);
        let palms = 0.3 * warm * smoothstep(0.42, 0.7, grove) * smoothstep(1.5, 2.3, height) * (1.0 - smoothstep(6.5, 9.0, height));
        let thickets = 0.3 * mild * smoothstep(0.35, 0.68, grove) * (0.45 + 0.55 * self.humidity) * smoothstep(2.3, 3.6, height) * (1.0 - smoothstep(8.0, 10.0, height));
        let tussocks = 0.62 * mild * smoothstep(0.3, 0.62, dune) * smoothstep(1.2, 1.9, height) * (1.0 - smoothstep(5.0, 8.0, height));
        let creepers = 0.5 * mild * smoothstep(0.66, 0.36, dune).max(0.35) * smoothstep(0.95, 1.2, height) * (1.0 - smoothstep(2.6, 4.2, height));
        let coin = rand(hash, K_KIND) / cell.area;
        let litter = rand(hash, K_FLOOR) < 0.55 * (palms + thickets).min(0.3) / 0.3 * cell.area;
        if coin >= palms + thickets + tussocks + creepers && !litter {
            return;
        }
        let Some(slope) = self.slope(site) else { return };
        let (size, phase, pick) = (rand(hash, K_SCALE), rand(hash, K_PHASE), rand(hash, K_CLASS));
        let variant = (pick * 3.0) as u32;
        let free_yaw = TAU * rand(hash, K_YAW);
        if coin < palms {
            let seaward = yaw_towards(dot(self.coast.seaward, site.tangent.east), dot(self.coast.seaward, site.tangent.north));
            let tall = span(5.0, 9.4, size);
            self.put(PALM + variant.min(2), site.sunk(0.05), site.upright(seaward + (rand(hash, K_YAW) - 0.5) * 0.9), tall, phase);
            self.shade(site, slope, 0.55 + 0.09 * tall);
        } else if coin < palms + thickets {
            let tall = [span(1.5, 2.6, size), span(1.6, 3.3, size), span(1.8, 3.4, size)][variant.min(2) as usize];
            self.put(THICKET + variant.min(2), site.sunk(0.04), site.upright(free_yaw), tall, phase);
            self.shade(site, slope, 0.5 * tall);
        } else if coin < palms + thickets + tussocks {
            self.put(TUSSOCK + u32::from(pick > 0.5), site.sunk(0.01), site.upright(free_yaw), span(0.6, 1.1, size), phase);
            self.companions(site, hash, TUSSOCK + u32::from(pick > 0.5), [0.45, 0.85]);
        } else if coin < palms + thickets + tussocks + creepers {
            self.put(CREEPER, site.sunk(0.0), site.lying(slope, free_yaw), span(0.9, 1.7, size), phase);
            self.companions(site, hash, CREEPER, [0.7, 1.3]);
        }
        if litter {
            let share = rand(hash, K_FLOOR_CLASS);
            self.put(LEAF_LITTER, site.sunk(0.0), site.lying(slope, TAU * share), span(0.9, 1.6, share), share);
        }
    }

    fn companions(&mut self, site: &Site, hash: u32, class: u32, sizes: [f64; 2]) {
        let count = (rand(hash, K_COMPANIONS) * 3.0) as i32;
        for index in 0..count {
            let own = hash3(hash, index, count);
            let (turn, away) = (TAU * rand(own, K_YAW), span(0.5, 1.7, rand(own, K_CLASS)));
            let Some(near) = site.beside(self.ctx, self.frame, turn, away) else { continue };
            if near.elevation < TIDE_LINE_M + TIDE_LINE_WIDTH_M {
                continue;
            }
            let Some(slope) = self.slope(&near) else { continue };
            let yaw = TAU * rand(own, K_FLOOR);
            let rotation = if class == CREEPER { near.lying(slope, yaw) } else { near.upright(yaw) };
            self.put(class, near.sunk(0.01), rotation, span(sizes[0], sizes[1], rand(own, K_SCALE)), rand(own, K_PHASE));
        }
    }
}

#[cfg(test)]
pub fn place_shore_chunk(ctx: &PlacementContext, key: u64) -> Vec<RockRecord> {
    bevy::tasks::block_on(place_shore_chunk_sliced(ctx, key))
}

pub async fn place_shore_chunk_sliced(ctx: &PlacementContext<'_>, key: u64) -> Vec<RockRecord> {
    guard::note_build();
    let (frame, cells) = ctx.chunk_cells(&LAYOUT, plain_key(key));
    if !(LOWEST_CHUNK_M..HIGHEST_CHUNK_M).contains(&frame.anchor_height) {
        return Vec::new();
    }
    let Some(coast) = Coast::around(ctx, &frame) else { return Vec::new() };
    yield_slice().await;
    let climate = ctx.sector_climate().at_dir(frame.basis.up);
    let mut plot = Plot { ctx, frame: &frame, coast, warmth: climate.temp, humidity: climate.humidity.clamp(0.0, 1.0), plants: Vec::new(), shades: Vec::new() };
    for cell in &cells {
        plot.classify(cell);
        yield_slice().await;
    }
    let Plot { mut plants, shades, .. } = plot;
    plants.extend(shades);
    plants
}

#[cfg(test)]
mod tests;
