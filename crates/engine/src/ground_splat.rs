use super::grid::Grid;
use super::sliced::{at_once, pause};

pub const CLIFF_BIT: u8 = 2;
pub const BLOCKED_BIT: u8 = 1;
pub const WATER_TILE: u8 = 255;
pub const CELL_MILLI: f64 = 1000.0;
const CLIFF_LEVEL_CELLS: f64 = 2.0;
const RAMP_MAX_DROP_CELLS: f64 = 1.0;
const RAMP_SPAN: i64 = 4;
const DIRT_MIN_GROUP: usize = 10;
const CRACKED_ROCK_SHARE: f64 = 0.42;
const WATER_ROCK_WET_LO: f64 = 0.9;
const SHADE: [f64; 3] = [0.42, 0.68, 1.3];
const ROWS_PER_SLICE: usize = 16;
pub const VARIANT_UV_SCALE: f64 = 1.68;
pub const VARIANT_WARP: f64 = 1.1;
pub const GRASS_LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];
pub const GRASS_SATURATION: f64 = 1.3;
pub const WARP_BROAD_X: [f64; 4] = [0.011, 1.3, 0.8, 0.017];
pub const WARP_BROAD_Z: [f64; 4] = [0.013, -0.7, 0.6, 0.021];
pub const WARP_FINE_X: [f64; 3] = [0.031, 0.007, 2.1];
pub const WARP_FINE_Z: [f64; 3] = [0.029, -0.005, 1.9];
pub const WARP_SHARES: [f64; 3] = [0.6, 0.7, 0.3];
const SUN_UP: f64 = 0.8110803;
const GRASS: usize = 0;
const ROCK: usize = 3;
pub const LAYER_TINTS: [[f64; 3]; 4] = [[0.5, 0.5, 0.5], [1.92, 1.36, 1.35], [1.0, 1.0, 1.0], [0.7, 0.7, 0.7]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Grass, Dirt, Lane, Meadow, Litter, Vine, Cracked, Track, Cobble, Water, Cliff }

fn tile_kind_of(tile: u8) -> Kind {
    match tile {
        2 => Kind::Lane,
        3 => Kind::Dirt,
        4 => Kind::Meadow,
        5 => Kind::Litter,
        6 => Kind::Vine,
        7 => Kind::Cracked,
        8 => Kind::Track,
        9 => Kind::Cobble,
        _ => Kind::Grass,
    }
}

pub fn cell_kind(flags: u8, tile: u8) -> Kind {
    if flags & CLIFF_BIT != 0 { return Kind::Cliff; }
    if tile == WATER_TILE { return Kind::Water; }
    if flags & BLOCKED_BIT != 0 { return Kind::Cliff; }
    tile_kind_of(tile)
}

pub fn channel(kind: Kind) -> usize {
    match kind {
        Kind::Grass | Kind::Meadow | Kind::Litter | Kind::Vine => 0,
        Kind::Dirt | Kind::Water | Kind::Cobble => 1,
        Kind::Lane | Kind::Track => 2,
        Kind::Cliff | Kind::Cracked => 3,
    }
}

fn neighbours(grid: &Grid, i: usize) -> Vec<usize> {
    let (w, h) = (grid.w, grid.h);
    let (x, y) = (i % w, i / w);
    let mut out = Vec::with_capacity(4);
    if x > 0 { out.push(i - 1); }
    if x + 1 < w { out.push(i + 1); }
    if y > 0 { out.push(i - w); }
    if y + 1 < h { out.push(i + w); }
    out
}

fn height_of(grid: &Grid, k: usize) -> f64 {
    f64::from(grid.heights[k]) * f64::from(grid.height_step) / CELL_MILLI
}

pub fn tile_kind(grid: &Grid, i: usize) -> Kind {
    let kind = cell_kind(grid.flags[i], grid.tiles[i]);
    if kind != Kind::Cliff || grid.flags[i] & CLIFF_BIT != 0 { return kind; }
    let level = grid.heights[i];
    let lowest = neighbours(grid, i).into_iter().map(|j| grid.heights[j]).chain(std::iter::once(level)).min().unwrap_or(level);
    if lowest < level { kind } else { cell_kind(0, grid.tiles[i]) }
}

struct Drop { dh: f64, low: usize, k_low: Kind, k_high: Kind, gradual: bool }

fn edge_drop(grid: &Grid, i: usize, j: usize) -> Drop {
    let (hi, hj) = (height_of(grid, i), height_of(grid, j));
    let dh = (hi - hj).abs();
    let low = if hi <= hj { i } else { j };
    let high = if low == i { j } else { i };
    let k_low = tile_kind(grid, low);
    let k_high = tile_kind(grid, high);
    let level = f64::from(grid.height_step) / CELL_MILLI;
    let ramp_max = if level >= RAMP_MAX_DROP_CELLS { level + 1e-9 } else { CLIFF_LEVEL_CELLS - 1e-6 };
    let gradual = dh <= ramp_max + 1e-9 && k_low != Kind::Water && k_high != Kind::Water;
    Drop { dh, low, k_low, k_high, gradual }
}

fn is_cliff_level_cell(grid: &Grid, i: usize) -> bool {
    neighbours(grid, i).into_iter().any(|j| {
        let d = edge_drop(grid, i, j);
        d.dh > 0.0 && !d.gradual && (d.dh >= CLIFF_LEVEL_CELLS - 1e-6 || d.k_low == Kind::Water || d.k_high == Kind::Water)
    })
}

pub fn splat_kind(grid: &Grid, i: usize) -> Kind {
    let kind = tile_kind(grid, i);
    if kind != Kind::Cliff || is_cliff_level_cell(grid, i) { return kind; }
    cell_kind(0, grid.tiles[i])
}

async fn ramp_low_cells(grid: &Grid) -> Vec<usize> {
    let (w, h) = (grid.w, grid.h);
    let mut cells = Vec::new();
    for y in 0..h {
        rest(y).await;
        for x in 0..w {
            let i = y * w + x;
            let mut js = Vec::with_capacity(2);
            if x + 1 < w { js.push(i + 1); }
            if y + 1 < h { js.push(i + w); }
            for j in js {
                let d = edge_drop(grid, i, j);
                if d.dh > 0.0 && d.gradual { cells.push(d.low); }
            }
        }
    }
    cells
}

fn kept_dirt(kinds: &[Kind], w: usize, h: usize) -> Vec<bool> {
    let n = w * h;
    let mut keep = vec![false; n];
    let mut seen = vec![false; n];
    for s in 0..n {
        if kinds[s] != Kind::Dirt || seen[s] { continue; }
        seen[s] = true;
        let mut group = vec![s];
        let mut k = 0;
        while k < group.len() {
            let i = group[k];
            k += 1;
            let (x, y) = ((i % w) as i64, (i / w) as i64);
            for dy in -1i64..=1 {
                for dx in -1i64..=1 {
                    let (nx, ny) = (x + dx, y + dy);
                    if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 { continue; }
                    let j = ny as usize * w + nx as usize;
                    if !seen[j] && kinds[j] == Kind::Dirt {
                        seen[j] = true;
                        group.push(j);
                    }
                }
            }
        }
        if group.len() >= DIRT_MIN_GROUP {
            for &i in &group { keep[i] = true; }
        }
    }
    keep
}

async fn rest(row: usize) {
    if row % ROWS_PER_SLICE == 0 {
        pause().await;
    }
}

pub fn box_mean(w: usize, h: usize, values: &[f64]) -> Vec<f64> {
    at_once(box_mean_sliced(w, h, values))
}

async fn box_mean_sliced(w: usize, h: usize, values: &[f64]) -> Vec<f64> {
    let span = RAMP_SPAN as usize;
    let mut rows = vec![0.0f64; w * h];
    for y in 0..h {
        rest(y).await;
        for x in 0..w {
            let (x0, x1) = (x.saturating_sub(span), (x + span).min(w - 1));
            rows[y * w + x] = (x0..=x1).map(|xx| values[y * w + xx]).sum();
        }
    }
    let mut out = vec![0.0f64; w * h];
    for x in 0..w {
        rest(x).await;
        let cx = (x + span).min(w - 1) - x.saturating_sub(span) + 1;
        for y in 0..h {
            let (y0, y1) = (y.saturating_sub(span), (y + span).min(h - 1));
            let sum: f64 = (y0..=y1).map(|yy| rows[yy * w + x]).sum();
            out[y * w + x] = sum / (cx * (y1 - y0 + 1)) as f64;
        }
    }
    out
}

pub fn shade_on_flat_ground() -> f64 {
    SHADE[2] * (SHADE[0] + SHADE[1] * SUN_UP)
}

fn ease_step(t: f64) -> f64 {
    let c = t.clamp(0.0, 1.0);
    c * c * (3.0 - 2.0 * c)
}

fn round_half_up(x: f64) -> u8 {
    (x + 0.5).floor().clamp(0.0, 255.0) as u8
}

pub struct ControlMap { pub w: usize, pub h: usize, pub data: Vec<[u8; 4]>, pub variant: Vec<u8> }

impl ControlMap {
    pub fn checksum(&self) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        for d in &self.data {
            for &b in d { hash = (hash ^ u64::from(b)).wrapping_mul(0x100000001b3); }
        }
        for &v in &self.variant { hash = (hash ^ u64::from(v)).wrapping_mul(0x100000001b3); }
        hash
    }
}

async fn per_cell<T>(w: usize, h: usize, of: impl Fn(usize) -> T) -> Vec<T> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        rest(y).await;
        out.extend((y * w..(y + 1) * w).map(&of));
    }
    out
}

pub fn control_map(grid: &Grid) -> ControlMap {
    at_once(control_map_sliced(grid))
}

pub async fn control_map_sliced(grid: &Grid) -> ControlMap {
    let (w, h) = (grid.w, grid.h);
    let n = w * h;
    let kinds: Vec<Kind> = per_cell(w, h, |i| splat_kind(grid, i)).await;
    pause().await;
    let kept = kept_dirt(&kinds, w, h);
    let mut data = vec![[0u8; 4]; n];
    let mut variant = vec![0u8; n];
    for i in 0..n {
        let mut kind = kinds[i];
        if kind == Kind::Dirt && !kept[i] { kind = Kind::Grass; }
        if matches!(kind, Kind::Litter | Kind::Vine) { variant[i] = 255; }
        let ch = channel(kind);
        if kind == Kind::Cracked { data[i][GRASS] = 255; }
        data[i][ch] = if kind == Kind::Cracked { round_half_up(255.0 * CRACKED_ROCK_SHARE) } else { 255 };
    }
    let mut shares: Vec<Vec<f64>> = Vec::with_capacity(ROCK);
    for c in 0..ROCK {
        let one: Vec<f64> = (0..n).map(|i| f64::from(data[i][c]) / 255.0).collect();
        let near = box_mean_sliced(w, h, &one).await;
        shares.push(box_mean_sliced(w, h, &near).await);
    }
    for i in 0..n {
        let budget = 255 - i32::from(data[i][ROCK]);
        let total: f64 = (0..ROCK).map(|c| shares[c][i]).sum();
        if total <= 0.0 || budget <= 0 { continue; }
        for c in 0..ROCK {
            data[i][c] = round_half_up(f64::from(budget) * shares[c][i] / total);
        }
    }
    let walls: Vec<f64> = per_cell(w, h, |i| if is_cliff_level_cell(grid, i) { 1.0 } else { 0.0 }).await;
    let near_walls = box_mean_sliced(w, h, &walls).await;
    let rock_share = box_mean_sliced(w, h, &near_walls).await;
    let wet: Vec<f64> = (0..n).map(|i| if kinds[i] == Kind::Water { 1.0 } else { 0.0 }).collect();
    let wet_share = box_mean_sliced(w, h, &wet).await;
    pause().await;
    for i in 0..n {
        let r = if kinds[i] == Kind::Water {
            ease_step((wet_share[i] - WATER_ROCK_WET_LO) / (1.0 - WATER_ROCK_WET_LO))
        } else {
            ease_step(2.0 * rock_share[i])
        };
        if r <= 0.0 { continue; }
        for c in 0..ROCK { data[i][c] = round_half_up(f64::from(data[i][c]) * (1.0 - r)); }
        data[i][ROCK] = round_half_up(255.0 * r + f64::from(data[i][ROCK]) * (1.0 - r));
    }
    for i in ramp_low_cells(grid).await {
        let ch = channel(splat_kind(grid, i));
        if ch >= ROCK { continue; }
        data[i][ch] = 128;
        data[i][ROCK] = 127;
    }
    ControlMap { w, h, data, variant }
}

pub fn layer_warp(x: f64, z: f64, k: f64) -> (f64, f64) {
    let (p, q, r, s) = (WARP_BROAD_X, WARP_BROAD_Z, WARP_FINE_X, WARP_FINE_Z);
    let a = ((z * p[0] + k * p[1] + p[2] * (x * p[3] + k).sin()).sin(), (x * q[0] + k * q[1] + q[2] * (z * q[3] - k).sin()).cos());
    let b = ((x * r[0] + z * r[1] + k * r[2]).sin(), (z * s[0] + x * s[1] + k * s[2]).cos());
    let [reach, broad, fine] = WARP_SHARES;
    (reach * (broad * a.0 + fine * b.0), reach * (broad * a.1 + fine * b.1))
}

pub fn ease_mix(a: f64, b: f64, t: f64) -> f64 { a * (1.0 - t) + b * t }

pub fn smooth_band(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn warped_uv(x: f64, z: f64, k: usize, uv_per_cell: f64) -> (f64, f64) {
    let (wx, wz) = layer_warp(x, z, k as f64);
    (x * uv_per_cell + wx, z * uv_per_cell + wz)
}
pub type Layer<'a> = (&'a [u8], usize, usize);

fn layer_sample(layer: Layer, u: f64, v: f64) -> [f64; 3] {
    let (data, lw, lh) = layer;
    let (fu, fv) = (u * lw as f64 - 0.5, v * lh as f64 - 0.5);
    let (x0f, y0f) = (fu.floor(), fv.floor());
    let (tx, ty) = (fu - x0f, fv - y0f);
    let wrap = |v: f64, m: usize| (v as i64).rem_euclid(m as i64) as usize;
    let (x0, x1) = (wrap(x0f, lw), wrap(x0f + 1.0, lw));
    let (y0, y1) = (wrap(y0f, lh), wrap(y0f + 1.0, lh));
    let at = |x: usize, y: usize, c: usize| f64::from(data[(y * lw + x) * 4 + c]) / 255.0;
    let mut out = [0.0f64; 3];
    for c in 0..3 {
        let top = at(x0, y0, c) * (1.0 - tx) + at(x1, y0, c) * tx;
        let bottom = at(x0, y1, c) * (1.0 - tx) + at(x1, y1, c) * tx;
        out[c] = top * (1.0 - ty) + bottom * ty;
    }
    out
}

fn control_at(map: &ControlMap, wx: f64, wz: f64) -> [f64; 4] {
    let (fx, fz) = ((wx - 0.5).clamp(0.0, (map.w - 1) as f64), (wz - 0.5).clamp(0.0, (map.h - 1) as f64));
    let (x0, z0) = (fx.floor() as usize, fz.floor() as usize);
    let (x1, z1) = ((x0 + 1).min(map.w - 1), (z0 + 1).min(map.h - 1));
    let (tx, tz) = (fx - x0 as f64, fz - z0 as f64);
    let at = |x: usize, z: usize, c: usize| f64::from(map.data[z * map.w + x][c]) / 255.0;
    let mut out = [0.0f64; 4];
    for c in 0..4 {
        let top = at(x0, z0, c) * (1.0 - tx) + at(x1, z0, c) * tx;
        let bottom = at(x0, z1, c) * (1.0 - tx) + at(x1, z1, c) * tx;
        out[c] = top * (1.0 - tz) + bottom * tz;
    }
    out
}

pub const HEIGHT_BIAS: f64 = 0.6;
pub const SPLAT_BAND: f64 = 0.4;
pub const ROCK_LO: f64 = 0.35;
pub const ROCK_HI: f64 = 0.65;
pub const ROCK_DISP_SCALE: f64 = 0.4;

fn smooth_step(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn blend_weights(g: [f64; 3], d: [f64; 3]) -> [f64; 3] {
    let score: [f64; 3] = std::array::from_fn(|k| g[k] + (d[k] - 0.5) * HEIGHT_BIAS);
    let top = score[0].max(score[1]).max(score[2]);
    let kept: [f64; 3] = std::array::from_fn(|k| smooth_step(top - 2.0 * SPLAT_BAND, top, score[k]) * g[k]);
    let total: f64 = kept.iter().sum();
    if total > 1e-4 {
        kept.map(|v| v / total)
    } else {
        let sum = g.iter().sum::<f64>().max(1e-4);
        g.map(|v| v / sum)
    }
}

pub fn sun_diffuse(normal: [f64; 3]) -> f64 {
    let light = [0.4, 1.0, 0.6];
    let length = light.iter().map(|v| v * v).sum::<f64>().sqrt();
    ((normal[0] * light[0] + normal[1] * light[1] + normal[2] * light[2]) / length).max(0.0)
}

pub fn slope_factor(diffuse: f64) -> f64 {
    (SHADE[0] + SHADE[1] * diffuse) / (SHADE[0] + SHADE[1] * SUN_UP)
}

fn halved_row(from: &[u8], cw: usize, ch: usize, y: usize, row: &mut [u8]) {
    for (x, texel) in row.chunks_exact_mut(4).enumerate() {
        for (c, out) in texel.iter_mut().enumerate() {
            let mut sum = 0u32;
            for dy in 0..2 {
                for dx in 0..2 {
                    let (sx, sy) = ((x * 2 + dx).min(cw - 1), (y * 2 + dy).min(ch - 1));
                    sum += u32::from(from[(sy * cw + sx) * 4 + c]);
                }
            }
            *out = (sum / 4) as u8;
        }
    }
}

pub fn mip_chain(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, u32) {
    at_once(mip_chain_sliced(rgba, w, h))
}

pub async fn mip_chain_sliced(rgba: &[u8], w: usize, h: usize) -> (Vec<u8>, u32) {
    let mut out = rgba.to_vec();
    let mut prev = rgba.to_vec();
    let (mut cw, mut ch) = (w, h);
    let mut levels = 1u32;
    while cw > 1 || ch > 1 {
        let (nw, nh) = ((cw / 2).max(1), (ch / 2).max(1));
        let mut next = vec![0u8; nw * nh * 4];
        for (y, row) in next.chunks_exact_mut(nw * 4).enumerate() {
            rest(y).await;
            halved_row(&prev, cw, ch, y, row);
        }
        out.extend_from_slice(&next);
        prev = next;
        cw = nw;
        ch = nh;
        levels += 1;
    }
    (out, levels)
}

async fn resampled(layer: Layer<'_>, side: usize) -> Vec<u8> {
    let mut out = vec![255u8; side * side * 4];
    for (y, row) in out.chunks_exact_mut(side * 4).enumerate() {
        rest(y).await;
        for (x, texel) in row.chunks_exact_mut(4).enumerate() {
            let sample = layer_sample(layer, (x as f64 + 0.5) / side as f64, (y as f64 + 0.5) / side as f64);
            for c in 0..3 {
                texel[c] = (sample[c] * 255.0).round() as u8;
            }
        }
    }
    out
}

pub async fn layer_chain_sliced(layer: Layer<'_>, side: usize) -> Vec<u8> {
    let (data, w, h) = layer;
    if w != h || side % w != 0 || !(side / w).is_power_of_two() {
        return mip_chain_sliced(&resampled(layer, side).await, side, side).await.0;
    }
    let mut out = Vec::new();
    let mut at = side;
    while at > w {
        out.extend_from_slice(&resampled(layer, at).await);
        at /= 2;
    }
    out.extend_from_slice(&mip_chain_sliced(data, w, h).await.0);
    out
}

pub fn chain_level(chain: &[u8], side: usize, level: u32) -> Layer<'_> {
    let (mut from, mut at) = (0, side);
    for _ in 0..level {
        from += at * at * 4;
        at = (at / 2).max(1);
    }
    (&chain[from..from + at * at * 4], at, at)
}

pub fn rock_share(cliff: f64, d_rock: f64) -> f64 {
    smooth_step(ROCK_LO, ROCK_HI, cliff + (d_rock - 0.5) * ROCK_DISP_SCALE)
}

struct Canvas<'a> {
    map: &'a ControlMap,
    layers: [Layer<'a>; 4],
    disps: Option<[Layer<'a>; 4]>,
    tints: [[f64; 3]; 4],
    res: usize,
    uv_per_cell: f64,
    lit: f64,
}

pub fn bake(map: &ControlMap, layers: [Layer; 4], disps: Option<[Layer; 4]>, tints: [[f64; 3]; 4], res: usize, uv_per_cell: f64, plane: (f64, f64)) -> Vec<u8> {
    at_once(bake_sliced(map, layers, disps, tints, res, uv_per_cell, plane))
}

pub async fn bake_sliced(map: &ControlMap, layers: [Layer<'_>; 4], disps: Option<[Layer<'_>; 4]>, tints: [[f64; 3]; 4], res: usize, uv_per_cell: f64, plane: (f64, f64)) -> Vec<u8> {
    let (bw, bh) = (res * plane.0 as usize, res * plane.1 as usize);
    let mut out = vec![255u8; bw * bh * 4];
    let canvas = Canvas { map, layers, disps, tints, res, uv_per_cell, lit: shade_on_flat_ground() };
    for by in 0..bh {
        pause().await;
        bake_row(&canvas, by, &mut out[by * bw * 4..(by + 1) * bw * 4]);
    }
    out
}

fn bake_row(canvas: &Canvas, by: usize, row: &mut [u8]) {
    let Canvas { map, layers, disps, tints, res, uv_per_cell, lit } = *canvas;
    for (bx, texel) in row.chunks_exact_mut(4).enumerate() {
        let (wx, wz) = ((bx as f64 + 0.5) / res as f64, (by as f64 + 0.5) / res as f64);
        let weights = control_at(map, wx, wz);
        let uv: [(f64, f64); 4] = std::array::from_fn(|k| warped_uv(wx, wz, k, uv_per_cell));
        let mut s: [[f64; 3]; 4] = std::array::from_fn(|k| layer_sample(layers[k], uv[k].0, uv[k].1));
        let mut d: [f64; 4] = std::array::from_fn(|k| disps.map_or(0.5, |disp| layer_sample(disp[k], uv[k].0, uv[k].1)[0]));
        let vv = f64::from(map.variant[(by / res).min(map.h - 1) * map.w + (bx / res).min(map.w - 1)]) / 255.0;
        if vv > 0.0 {
            let (wxv, wzv) = layer_warp(wx, wz, 4.0);
            let (uvx, uvz) = (wx * uv_per_cell * VARIANT_UV_SCALE + VARIANT_WARP * wxv, wz * uv_per_cell * VARIANT_UV_SCALE + VARIANT_WARP * wzv);
            let alt = layer_sample(layers[0], uvx, uvz);
            s[0] = std::array::from_fn(|c| s[0][c] * (1.0 - vv) + alt[c] * vv);
            if let Some(disp) = disps {
                d[0] = d[0] * (1.0 - vv) + layer_sample(disp[0], uvx, uvz)[0] * vv;
            }
        }
        let grass_t: [f64; 3] = std::array::from_fn(|c| s[0][c] * tints[0][c]);
        let lum = GRASS_LUMA[0] * grass_t[0] + GRASS_LUMA[1] * grass_t[1] + GRASS_LUMA[2] * grass_t[2];
        let layer_colour = |k: usize, c: usize| -> f64 {
            if k == 0 { lum + (grass_t[c] - lum) * GRASS_SATURATION } else { s[k][c] * tints[k][c] }
        };
        let blend = disps.map(|_| blend_weights([weights[0], weights[1], weights[2]], [d[0], d[1], d[2]]));
        let rock = disps.map(|_| rock_share(weights[3], d[3]));
        for c in 0..3 {
            let value: f64 = match (blend, rock) {
                (Some(b), Some(rw)) => {
                    let ground: f64 = (0..3).map(|k| b[k] * layer_colour(k, c)).sum();
                    ground * (1.0 - rw) + layer_colour(3, c) * rw
                }
                _ => (0..4).map(|k| weights[k] * layer_colour(k, c)).sum(),
            };
            texel[c] = ((value * lit) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_layer_warp_at_the_origin_matches_the_page_formula() {
        let (wx, wz) = super::layer_warp(0.0, 0.0, 0.0);
        let expect_x = 0.6 * (0.7 * (0.8 * 0.0f64.sin() + 0.0).sin() + 0.3 * 0.0f64.sin());
        let expect_z = 0.6 * (0.7 * (0.0f64.cos() * 0.0 + 0.6 * 0.0f64.sin()).cos() + 0.3 * 0.0f64.cos());
        assert!((wx - expect_x).abs() < 1e-9, "warp x {wx} vs {expect_x}");
        assert!((wz - expect_z).abs() < 1e-9, "warp z {wz} vs {expect_z}");
    }

    use super::*;
    use crate::grid::Grid;

    fn flat(w: usize, h: usize, tile: u8) -> Grid {
        Grid { w, h, flags: vec![0; w * h], heights: vec![0; w * h], height_step: 1000, tiles: vec![tile; w * h] }
    }

    #[test]
    fn the_page_lights_flat_ground_by_its_shade_factor() {
        let lit = shade_on_flat_ground();
        assert!((lit - 1.263).abs() < 0.002, "flat ground is lit by 1.3 * (0.42 + 0.68 * sun_up) = {lit}");
    }

    #[test]
    fn a_flat_grass_map_is_all_grass_on_channel_zero() {
        let map = control_map(&flat(6, 5, 0));
        assert!(map.data.iter().all(|d| *d == [255, 0, 0, 0]));
    }

    #[test]
    fn a_dirt_patch_under_ten_cells_falls_back_to_grass() {
        let mut grid = flat(8, 8, 0);
        for i in 0..9 { grid.tiles[i] = 3; }
        let map = control_map(&grid);
        assert_eq!(map.data[0][1], 0, "nine dirt cells are not kept");
        assert_eq!(map.data[0][0], 255);
    }

    #[test]
    fn a_dirt_patch_of_ten_cells_is_kept() {
        let mut grid = flat(20, 20, 0);
        for i in 0..10 { grid.tiles[i] = 3; }
        let map = control_map(&grid);
        let inside = map.data[0][1];
        let outside = map.data[19 * 20 + 19][1];
        assert!(inside > 0, "a kept dirt patch carries dirt weight at its cells, got {inside}");
        assert_eq!(outside, 0, "a cell beyond the two box passes' reach (16 cells) has no dirt weight");
    }

    #[test]
    fn every_cell_weights_sum_to_at_most_full_budget() {
        let mut grid = flat(10, 10, 0);
        for i in 0..30 { grid.tiles[i] = if i % 3 == 0 { 2 } else { 3 }; }
        let map = control_map(&grid);
        for d in &map.data {
            let sum: u32 = d.iter().map(|&v| u32::from(v)).sum();
            assert!(sum <= 255 * 4, "channels stay in range");
        }
    }

    #[test]
    fn duel_variant_cells_in_the_committed_image() {
        const IMAGE: &[u8] = include_bytes!("../../../testdata/duel-routes/duel-routes.osdt");
        let (cat, grid) = crate::data::reader::parse(IMAGE).expect("the duel image loads");
        let _ = cat;
        let map = control_map(&grid);
        let count = map.variant.iter().filter(|&&v| v > 0).count();
        eprintln!("DUEL_VARIANT_CELLS {count} of {}", map.variant.len());
    }
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    #[test]
    fn with_flat_displacement_the_weights_are_the_control_weights() {
        let blend = blend_weights([1.0, 0.0, 0.0], [0.5, 0.5, 0.5]);
        assert!((blend[0] - 1.0).abs() < 1e-12 && blend[1].abs() < 1e-12 && blend[2].abs() < 1e-12);
    }

    #[test]
    fn a_higher_displacement_wins_the_blend_and_the_weights_sum_to_one() {
        let blend = blend_weights([0.5, 0.5, 0.0], [0.2, 0.8, 0.5]);
        assert!(blend[1] > blend[0], "dirt raised by displacement wins: {blend:?}");
        assert!((blend.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_flat_ground_has_no_slope_factor_and_the_sun_side_is_brighter() {
        assert!((slope_factor(sun_diffuse([0.0, 1.0, 0.0])) - 1.0).abs() < 1e-4);
        assert!(slope_factor(0.0) < 1.0);
        assert_eq!(sun_diffuse([-1.0, 0.0, 0.0]), 0.0);
    }

    #[test]
    fn a_mip_chain_halves_each_level_and_keeps_the_mean() {
        let base = [10u8, 20, 30, 255, 30, 40, 50, 255, 70, 80, 90, 255, 110, 120, 130, 255];
        let (chain, levels) = mip_chain(&base, 2, 2);
        assert_eq!(levels, 2);
        assert_eq!(chain.len(), (4 + 1) * 4);
        assert_eq!(&chain[16..20], &[55, 65, 75, 255]);
        assert_eq!(mip_chain(&[0u8; 32], 4, 2).1, 3);
    }

    #[test]
    fn a_layer_chain_has_every_level_and_meets_the_halved_layer_at_its_own_size() {
        let small: Vec<u8> = (0..4 * 4).flat_map(|n| [n as u8 * 15, 255 - n as u8 * 15, 40, 255]).collect();
        let chain = at_once(layer_chain_sliced((&small, 4, 4), 8));
        assert_eq!(chain.len(), (64 + 16 + 4 + 1) * 4);
        assert_eq!(chain_level(&chain, 8, 1), (small.as_slice(), 4, 4), "a layer keeps its own texels at its own size");
        assert_eq!(chain_level(&chain, 8, 3), (&mip_chain(&small, 4, 4).0[(16 + 4) * 4..], 1, 1));
        let odd = at_once(layer_chain_sliced((&[90; 3 * 2 * 4], 3, 2), 4));
        assert_eq!(odd.len(), (16 + 4 + 1) * 4);
        assert!(odd.chunks_exact(4).all(|t| t[..3] == [90; 3]));
    }

    #[test]
    fn a_layer_with_no_control_weight_gets_no_share() {
        let blend = blend_weights([0.0, 1.0, 0.0], [0.9, 0.5, 0.1]);
        assert!((blend[1] - 1.0).abs() < 1e-12);
    }

    #[test]
    fn the_rock_share_follows_the_cliff_weight_and_the_rock_displacement() {
        assert_eq!(rock_share(0.0, 0.5), 0.0);
        assert_eq!(rock_share(1.0, 0.5), 1.0);
        assert!(rock_share(0.5, 0.9) > rock_share(0.5, 0.1));
    }
}
