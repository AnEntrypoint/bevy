use super::SandView;
use super::lids::Lids;
use super::material::{Layered, SandArrivals};
use crate::planet_living::Living;
use crate::planet_living::chart::Chart;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_water::mesh::WaterMesh;
use crate::planet_water::surface::{WaterMaterialHandle, WaterSurface, water_mesh_asset};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::DVec3;
use bevy::prelude::*;
use jayzee_world::flood;
use jayzee_world::place::{ChunkKey, Ground, Place};
use jayzee_world::sand::{CELL_MM, CHUNK_CELLS, OFF_FACE_MM, Sand};
use std::collections::{BTreeMap, BTreeSet};

const LIFT_M: f64 = 0.004;
const LOOK_AGAIN_S: f64 = 2.0;
const SEEN_WITHIN_M: f64 = 600.0;
const MM_PER_M: f64 = 1000.0;

#[derive(Component)]
pub struct SandPool;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PoolSurface {
    dirs: Vec<DVec3>,
    land_m: Vec<f32>,
    indices: Vec<u32>,
}

impl PoolSurface {
    pub fn covering(cells: &BTreeSet<[i32; 2]>, key: ChunkKey, chart: &Chart, bed_mm: impl Fn(Place) -> i32) -> PoolSurface {
        let corner = key.origin();
        let mut surface = PoolSurface::default();
        let mut known: BTreeMap<[i32; 2], Option<u32>> = BTreeMap::new();
        for &[i, j] in cells {
            let corners = [[i, j], [i + 1, j], [i, j + 1], [i + 1, j + 1]].map(|post| {
                *known.entry(post).or_insert_with(|| {
                    let at = Place { face: key.face, u: corner.u + post[0] * CELL_MM, v: corner.v + post[1] * CELL_MM };
                    let bed_mm = bed_mm(at);
                    (bed_mm != OFF_FACE_MM).then(|| {
                        surface.dirs.push(chart.dir(at.face, f64::from(at.u), f64::from(at.v)));
                        surface.land_m.push((f64::from(bed_mm) / MM_PER_M) as f32);
                        surface.dirs.len() as u32 - 1
                    })
                })
            });
            if let [Some(a), Some(b), Some(c), Some(d)] = corners {
                surface.indices.extend([a, c, b, b, c, d]);
            }
        }
        surface
    }

    pub fn over(cells: &[(u8, u8)], key: ChunkKey, chart: &Chart, sand: &Sand, ground: &dyn Ground) -> PoolSurface {
        let wet: BTreeSet<[i32; 2]> = cells
            .iter()
            .flat_map(|&(i, j)| (-1..=1).flat_map(move |dj| (-1..=1).map(move |di| [i32::from(i) + di, i32::from(j) + dj])))
            .collect();
        PoolSurface::covering(&wet, key, chart, |at| sand.height_mm(ground, at))
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    pub fn mesh(&self, from_centre_m: f64, anchor_from_centre: DVec3) -> WaterMesh {
        WaterMesh {
            positions: self.dirs.iter().map(|dir| (*dir * from_centre_m - anchor_from_centre).as_vec3().to_array()).collect(),
            dirs: self.dirs.iter().map(|dir| dir.as_vec3().to_array()).collect(),
            land: self.land_m.iter().map(|land| [*land, 0.0]).collect(),
            indices: self.indices.clone(),
        }
    }
}

pub fn middle_of_chunk(chart: &Chart, key: ChunkKey) -> DVec3 {
    let corner = key.origin();
    let half = f64::from(CHUNK_CELLS * CELL_MM / 2);
    chart.centre + chart.dir(key.face, f64::from(corner.u) + half, f64::from(corner.v) + half) * chart.radius_m
}

#[derive(Default)]
pub struct Rounds(BTreeMap<ChunkKey, f64>);

impl Rounds {
    pub fn disturb<'a>(&mut self, changed: impl IntoIterator<Item = &'a ChunkKey>) {
        self.0.extend(changed.into_iter().map(|key| (*key, f64::NEG_INFINITY)));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn looked(&mut self, key: ChunkKey, now_s: f64) {
        self.0.insert(key, now_s);
    }

    pub fn leave(&mut self, key: ChunkKey) {
        self.0.remove(&key);
    }

    pub fn any_new_near(&self, away_m: impl Fn(&ChunkKey) -> f64) -> bool {
        self.0.iter().any(|(key, looked)| !looked.is_finite() && away_m(key) <= SEEN_WITHIN_M)
    }

    pub fn next(&self, now_s: f64, away_m: impl Fn(&ChunkKey) -> f64) -> Option<ChunkKey> {
        let due = self.0.iter().filter(|(_, looked)| now_s - **looked >= LOOK_AGAIN_S);
        let near = due.map(|(key, looked)| (looked.is_finite(), away_m(key), *key)).filter(|(seen, away, _)| !seen || *away <= SEEN_WITHIN_M);
        near.min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))).map(|(.., key)| key)
    }
}

struct Standing {
    drawn: Layered,
    surface: PoolSurface,
    anchor: DVec3,
}

#[derive(Resource, Default)]
pub struct Pools {
    rounds: Rounds,
    standing: BTreeMap<ChunkKey, Standing>,
}

impl Pools {
    pub fn disturb(&mut self, changed: &[ChunkKey]) {
        self.rounds.disturb(changed);
    }

    pub fn is_empty(&self) -> bool {
        self.rounds.is_empty() && self.standing.is_empty()
    }
}

fn holds_a_hole(sand: &Sand, key: ChunkKey) -> bool {
    sand.chunk(key).is_some_and(|chunk| chunk.deltas().iter().any(|delta| *delta < 0))
}

#[allow(clippy::too_many_arguments)]
pub fn tend_pools(
    mut commands: Commands,
    living: Res<Living>,
    view: Res<SandView>,
    time: Res<Time<Real>>,
    origin: Res<FloatingOrigin>,
    water: Option<Res<WaterMaterialHandle>>,
    surface: Option<Res<WaterSurface>>,
    eye: Query<&Transform, With<Camera3d>>,
    arrivals: Res<SandArrivals>,
    mut pools: ResMut<Pools>,
    mut lids: ResMut<Lids>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (Some(water), Some(surface), Some(eye)) = (water, surface, eye.iter().next()) else { return };
    let (chart, sand, ground) = (&view.chart, &living.world().sand, living.ground());
    let level_m = chart.radius_m + LIFT_M;
    let pools = &mut *pools;
    for pool in pools.standing.values_mut() {
        pool.drawn.settle(&mut commands, &arrivals);
        if pool.anchor != surface.origin {
            pool.anchor = surface.origin;
            pool.drawn.drop_older(&mut commands, &arrivals);
            let _ = meshes.insert(pool.drawn.mesh(), water_mesh_asset(pool.surface.mesh(level_m, pool.anchor)));
        }
    }
    let now_s = time.elapsed_secs_f64();
    let eye = origin.to_world(eye.translation);
    let Some(key) = pools.rounds.next(now_s, |key| middle_of_chunk(chart, *key).distance(eye)) else { return };
    if !holds_a_hole(sand, key) {
        pools.rounds.leave(key);
        if let Some(gone) = pools.standing.remove(&key) {
            gone.drawn.remove(&mut commands, &arrivals);
        }
        return;
    }
    pools.rounds.looked(key, now_s);
    let drawn = PoolSurface::over(&flood::pools(sand, ground, living.world().clock, key), key, chart, sand, ground);
    if drawn.is_empty() {
        if let Some(gone) = pools.standing.remove(&key) {
            gone.drawn.remove(&mut commands, &arrivals);
            lids.disturb([&key]);
        }
        return;
    }
    if pools.standing.get(&key).is_some_and(|pool| pool.surface == drawn) {
        return;
    }
    lids.disturb([&key]);
    let anchor = surface.origin;
    let mesh = meshes.add(water_mesh_asset(drawn.mesh(level_m, anchor)));
    let id = mesh.id();
    let entity = commands.spawn((SandPool, Mesh3d(mesh), MeshMaterial3d(water.0.clone()), Transform::IDENTITY, NoFrustumCulling)).id();
    match pools.standing.get_mut(&key) {
        Some(pool) => {
            pool.drawn.cover(entity, id, &arrivals);
            pool.surface = drawn;
        }
        None => {
            pools.standing.insert(key, Standing { drawn: Layered::new(entity, id, &arrivals), surface: drawn, anchor });
        }
    }
}
