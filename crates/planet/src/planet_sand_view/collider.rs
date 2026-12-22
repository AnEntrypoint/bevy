use super::SandView;
use super::relief::{Rect, Sheet, tile_rect};
use crate::planet_living::Living;
use crate::planet_living::chart::{Chart, Fine};
use crate::planet_lod::collider::{ColliderLattice, ColliderReach, GroundField, GroundFieldOf, Lattice};
use avian3d::parry::shape::{HeightField, HeightFieldCellStatus};
use avian3d::prelude::{Collider, RigidBody};
use bevy::math::DVec3;
use bevy::prelude::*;
use jayzee_world::place::ChunkKey;
use jayzee_world::sand::Sand;
use std::collections::{BTreeMap, BTreeSet, HashMap};

const BLOCK_CELLS: usize = 2;
const DIVISIONS: usize = 32;
const BLOCKS_PER_FRAME: usize = 2;
const REACH_M: f64 = 0.6;
const MM_PER_M: f64 = 1000.0;

pub type Block = [usize; 2];

#[derive(Clone, Copy)]
pub struct Bed<'a> {
    pub lattice: Lattice,
    pub centre: [f64; 2],
    pub pose: Transform,
    pub chart: &'a Chart,
    pub sand: &'a Sand,
}

fn block_cells(lattice: &Lattice, at: usize) -> std::ops::Range<usize> {
    at * BLOCK_CELLS..((at + 1) * BLOCK_CELLS).min(lattice.n - 1)
}

impl Bed<'_> {
    fn from_field(&self, x: f64, height: f64, z: f64) -> DVec3 {
        self.pose.translation.as_dvec3() + self.pose.rotation.as_dquat() * DVec3::new(self.centre[0] + x, height, self.centre[1] + z)
    }

    fn on_field(&self, world: DVec3) -> [f64; 2] {
        let local = self.pose.rotation.as_dquat().inverse() * (world - self.pose.translation.as_dvec3());
        [local.x - self.centre[0], local.z - self.centre[1]]
    }

    fn along(&self, step: f64) -> f64 {
        step * self.lattice.spacing - self.lattice.extent / 2.0
    }

    pub fn blocks_over(&self, rect: &Rect) -> Vec<Block> {
        let height = self.chart.locate(self.pose.translation.as_dvec3()).height;
        let corners = [[rect.low[0], rect.low[1]], [rect.high[0], rect.low[1]], [rect.low[0], rect.high[1]], [rect.high[0], rect.high[1]]]
            .map(|[u, v]| self.on_field(self.chart.world(Fine { face: rect.face, u, v, height })));
        let half = self.lattice.extent / 2.0;
        let spans = [0, 1].map(|axis| {
            let low = corners.iter().map(|corner| corner[axis]).fold(f64::INFINITY, f64::min) - REACH_M;
            let high = corners.iter().map(|corner| corner[axis]).fold(f64::NEG_INFINITY, f64::max) + REACH_M;
            let block = |at: f64| ((at + half) / self.lattice.spacing).clamp(0.0, (self.lattice.n - 2) as f64) as usize / BLOCK_CELLS;
            (low <= half && high >= -half).then(|| block(low)..=block(high))
        });
        let [Some(across), Some(along)] = spans else { return Vec::new() };
        across.flat_map(|x| along.clone().map(move |z| [x, z])).collect()
    }

    pub fn dug_heights(&self, coarse: &HeightField, [bx, bz]: Block) -> Option<Vec<Vec<f32>>> {
        let (cells_x, cells_z) = (block_cells(&self.lattice, bx), block_cells(&self.lattice, bz));
        let mut dug = false;
        let columns = (0..=cells_x.len() * DIVISIONS)
            .map(|i| {
                (0..=cells_z.len() * DIVISIONS)
                    .map(|j| {
                        let (cx, cz) = ((i / DIVISIONS).min(cells_x.len() - 1), (j / DIVISIONS).min(cells_z.len() - 1));
                        let (s, t) = ((i - cx * DIVISIONS) as f64 / DIVISIONS as f64, (j - cz * DIVISIONS) as f64 / DIVISIONS as f64);
                        let (x, z) = (cells_x.start + cx, cells_z.start + cz);
                        let at = |dx: usize, dz: usize| f64::from(coarse.heights()[(z + dz, x + dx)]);
                        let flat = if s + t <= 1.0 {
                            at(0, 0) + (at(1, 0) - at(0, 0)) * s + (at(0, 1) - at(0, 0)) * t
                        } else {
                            at(1, 1) + (at(0, 1) - at(1, 1)) * (1.0 - s) + (at(1, 0) - at(1, 1)) * (1.0 - t)
                        };
                        let place = self.chart.locate(self.from_field(self.along(x as f64 + s), flat, self.along(z as f64 + t))).spot().place;
                        let delta = self.sand.delta_mm(place);
                        dug |= delta != 0;
                        (flat + f64::from(delta) / MM_PER_M) as f32
                    })
                    .collect()
            })
            .collect();
        dug.then_some(columns)
    }

    pub fn tile(&self, heights: Vec<Vec<f32>>, [bx, bz]: Block) -> (Collider, Transform) {
        let (cells_x, cells_z) = (block_cells(&self.lattice, bx), block_cells(&self.lattice, bz));
        let middle = |cells: &std::ops::Range<usize>| self.along((cells.start + cells.end) as f64 / 2.0);
        let wide = |cells: &std::ops::Range<usize>| (cells.len() as f64 * self.lattice.spacing) as f32;
        let field = self.pose * Transform::from_xyz(self.centre[0] as f32, 0.0, self.centre[1] as f32);
        let seat = field * Transform::from_xyz(middle(&cells_x) as f32, 0.0, middle(&cells_z) as f32);
        (Collider::heightfield(heights, Vec3::new(wide(&cells_x), 1.0, wide(&cells_z))), seat)
    }
}

pub fn open_block(coarse: &mut Collider, lattice: &Lattice, [bx, bz]: Block, open: bool) {
    let status = if open { HeightFieldCellStatus::CELL_REMOVED } else { HeightFieldCellStatus::default() };
    let cells = || block_cells(lattice, bx).flat_map(|x| block_cells(lattice, bz).map(move |z| (z, x)));
    if coarse.shape().as_heightfield().is_none_or(|field| cells().all(|(i, j)| field.cell_status(i, j) == status)) {
        return;
    }
    let mut shape = coarse.shape().clone();
    if let Some(field) = shape.make_mut().as_heightfield_mut() {
        for (i, j) in cells() {
            field.set_cell_status(i, j, status);
        }
    }
    coarse.set_shape(shape);
}

struct Cut {
    centre: [f64; 2],
    pose: Transform,
    due: BTreeSet<Block>,
    tiles: BTreeMap<Block, Entity>,
}

#[derive(Resource, Default)]
pub struct DugColliders {
    changed: BTreeSet<ChunkKey>,
    dug: BTreeMap<ChunkKey, Vec<Rect>>,
    cuts: HashMap<Entity, Cut>,
}

impl DugColliders {
    pub fn disturb(&mut self, changed: &[ChunkKey]) {
        self.changed.extend(changed);
    }

    pub fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.dug.is_empty() && self.cuts.is_empty()
    }
}

pub fn dig_colliders(
    mut commands: Commands,
    living: Res<Living>,
    view: Res<SandView>,
    lattice: Option<Res<ColliderLattice>>,
    mut state: ResMut<DugColliders>,
    fields: Query<(&GroundField, &Transform)>,
    mut coarse: Query<&mut Collider, With<GroundFieldOf>>,
) {
    let Some(lattice) = lattice.map(|lattice| lattice.0) else { return };
    let sand = &living.world().sand;
    let DugColliders { changed, dug, cuts } = &mut *state;
    let mut stale: Vec<Rect> = Vec::new();
    for key in std::mem::take(changed) {
        stale.extend(dug.remove(&key).unwrap_or_default());
        if let Some(sheet) = sand.chunk(key).and_then(Sheet::of) {
            let rects: Vec<Rect> = sheet.dug_tiles().map(|tile| tile_rect(key, tile)).collect();
            stale.extend(&rects);
            dug.insert(key, rects);
        }
    }
    let standing: Vec<Entity> = fields.iter().map(|(field, _)| field.collider_entity).collect();
    cuts.retain(|entity, cut| {
        let keep = standing.contains(entity);
        if !keep {
            cut.tiles.values().for_each(|tile| commands.entity(*tile).despawn());
        }
        keep
    });
    let mut budget = BLOCKS_PER_FRAME;
    for (field, body) in &fields {
        let Ok(mut ground) = coarse.get_mut(field.collider_entity) else { continue };
        let bed = Bed { lattice, centre: field.centre, pose: field.pose, chart: &view.chart, sand };
        let cut = cuts.entry(field.collider_entity).or_insert_with(|| Cut { centre: [f64::NAN; 2], pose: field.pose, due: BTreeSet::new(), tiles: BTreeMap::new() });
        if cut.centre != field.centre || cut.pose != field.pose {
            cut.tiles.values().for_each(|tile| commands.entity(*tile).despawn());
            let due = dug.values().flatten().flat_map(|rect| bed.blocks_over(rect)).collect();
            *cut = Cut { centre: field.centre, pose: field.pose, due, tiles: BTreeMap::new() };
        } else {
            cut.due.extend(stale.iter().flat_map(|rect| bed.blocks_over(rect)));
        }
        let [x, z] = bed.on_field(body.translation.as_dvec3());
        let away = |block: &Block| {
            let middle = |at: usize| bed.along((at * BLOCK_CELLS) as f64 + BLOCK_CELLS as f64 / 2.0);
            (middle(block[0]) - x).abs().max((middle(block[1]) - z).abs())
        };
        while budget > 0 {
            let Some(block) = cut.due.iter().copied().min_by(|a, b| away(a).total_cmp(&away(b))) else { break };
            cut.due.remove(&block);
            budget -= 1;
            let heights = ground.shape().as_heightfield().and_then(|field| bed.dug_heights(field, block));
            open_block(&mut ground, &lattice, block, heights.is_some());
            match heights {
                Some(heights) => {
                    let (collider, seat) = bed.tile(heights, block);
                    let reach = ColliderReach::of(&collider, &seat);
                    let tile = *cut.tiles.entry(block).or_insert_with(|| commands.spawn(RigidBody::Static).id());
                    let mut tile = commands.entity(tile);
                    tile.insert((collider, seat));
                    if let Some(reach) = reach {
                        tile.insert(reach);
                    }
                }
                None => {
                    if let Some(tile) = cut.tiles.remove(&block) {
                        commands.entity(tile).despawn();
                    }
                }
            }
        }
    }
    if dug.is_empty() {
        cuts.retain(|_, cut| !cut.due.is_empty() || !cut.tiles.is_empty());
    }
}
