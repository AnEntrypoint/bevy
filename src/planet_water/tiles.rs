use super::leaves::WaterInstance;
use super::mesh::{EMPTY_TILE, TileVertices, tile_vertices};
use crate::planet_lod::quadtree::NodeKey;
use bevy::math::DVec3;
use bevy::platform::hash::FixedHasher;
use std::collections::{HashMap, HashSet};

pub const CAPACITY_STEP: usize = 64;
const SHRINK_FACTOR: usize = 4;
const ANCHOR_REACH_M: f64 = 1024.0;
const ANCHOR_REACH_SHARE: f64 = 0.125;

pub enum TileChange {
    None,
    Rebuild,
    Write(Vec<(u32, TileVertices)>),
}

#[derive(Default)]
pub struct WaterTiles {
    slots: Vec<Option<WaterInstance>>,
    index: HashMap<NodeKey, u32, FixedHasher>,
    free: Vec<u32>,
    anchor: Option<DVec3>,
}

pub fn capacity_for(tiles: usize) -> usize {
    (tiles + tiles / 4).max(1).next_multiple_of(CAPACITY_STEP)
}

impl WaterTiles {
    pub fn slots(&self) -> &[Option<WaterInstance>] {
        &self.slots
    }

    pub fn anchor(&self) -> DVec3 {
        self.anchor.unwrap_or_default()
    }

    fn fits(&self, tiles: usize) -> bool {
        tiles <= self.slots.len() && self.slots.len() <= capacity_for(tiles) * SHRINK_FACTOR
    }

    fn refill(&mut self, instances: &[WaterInstance], camera: DVec3) {
        let capacity = capacity_for(instances.len());
        self.anchor = Some(camera);
        self.slots = instances.iter().copied().map(Some).chain(std::iter::repeat(None)).take(capacity).collect();
        self.index = instances.iter().zip(0..).map(|(instance, slot)| (instance.key, slot)).collect();
        self.free = (instances.len() as u32..capacity as u32).rev().collect();
    }

    fn vertices(&self, slot: u32, radius: f64) -> TileVertices {
        self.slots[slot as usize].as_ref().map_or(EMPTY_TILE, |instance| tile_vertices(instance, radius, self.anchor()))
    }

    pub fn update(&mut self, instances: &[WaterInstance], radius: f64, camera: DVec3) -> TileChange {
        if self.anchor.is_none() || !self.fits(instances.len()) {
            self.refill(instances, camera);
            return TileChange::Rebuild;
        }
        let wanted: HashSet<NodeKey, FixedHasher> = instances.iter().map(|instance| instance.key).collect();
        let mut changed: Vec<u32> = self.index.iter().filter(|(key, _)| !wanted.contains(*key)).map(|(_, slot)| *slot).collect();
        changed.sort_unstable_by(|a, b| b.cmp(a));
        for &slot in &changed {
            if let Some(instance) = self.slots[slot as usize].take() {
                self.index.remove(&instance.key);
            }
            self.free.push(slot);
        }
        for instance in instances {
            if self.index.contains_key(&instance.key) {
                continue;
            }
            let Some(slot) = self.free.pop() else { break };
            self.slots[slot as usize] = Some(*instance);
            self.index.insert(instance.key, slot);
            changed.push(slot);
        }
        if (camera - self.anchor()).length() > ANCHOR_REACH_M.max((camera.length() - radius) * ANCHOR_REACH_SHARE) {
            self.anchor = Some(camera);
            changed.extend(self.index.values());
        }
        changed.sort_unstable();
        changed.dedup();
        if changed.is_empty() {
            return TileChange::None;
        }
        TileChange::Write(changed.into_iter().map(|slot| (slot, self.vertices(slot, radius))).collect())
    }
}

pub fn write_runs(mut writes: Vec<(u32, TileVertices)>) -> Vec<(u32, Vec<TileVertices>)> {
    writes.sort_by_key(|(slot, _)| *slot);
    let mut runs: Vec<(u32, Vec<TileVertices>)> = Vec::new();
    for (slot, vertices) in writes {
        match runs.last_mut() {
            Some((first, tiles)) if *first + tiles.len() as u32 == slot => tiles.push(vertices),
            Some((first, tiles)) if *first + tiles.len() as u32 == slot + 1 => *tiles.last_mut().expect("a run holds a tile") = vertices,
            _ => runs.push((slot, vec![vertices])),
        }
    }
    runs
}
