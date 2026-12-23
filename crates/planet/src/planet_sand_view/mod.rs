pub mod collider;
pub mod draw;
pub mod lids;
pub mod material;
pub mod pools;
pub mod relief;
pub mod surface;

#[cfg(test)]
mod tests;

use crate::globe::GlobeWorld;
use crate::height::Planet;
use crate::planet_living::chart::Chart;
use crate::planet_living::messages::SandChanged;
use crate::planet_living::{Living, LivingSet};
use crate::planet_lod::dug::DugGround;
use crate::planet_lod::quadtree::{NodeKey, QuadtreeConfig};
use crate::planet_lod::stream::{KeySet, LeafSelection};
use crate::planet_shore::ShoreSand;
use bevy::asset::AssetEventSystems;
use bevy::camera::visibility::VisibilitySystems;
use bevy::math::DVec3;
use bevy::prelude::*;
use collider::DugColliders;
use draw::{Patches, Primer};
use jayzee_world::event::Act;
use jayzee_world::place::{CHUNK_MM, ChunkKey, Ground, Place};
use jayzee_world::sand::{Sand, dig_reach_mm};
use lids::{LidMaterialPlugin, Lids};
use material::SandMaterialPlugin;
use pools::Pools;
use relief::{Rect, Relief, Sheet};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

pub const TICK_S: f64 = 0.0625;
const SLOWEST_TICK_S: f64 = 0.25;
const GHOST_APPEARS_S: f64 = 0.12;
const CONFIRMED_S: f64 = 0.2;
const REFUSED_S: f64 = 0.45;
const DRAWN_LEVELS: u8 = 6;
const ROW_MARGIN_MM: f64 = 4_000.0;
const DIG_SPILL_MM: i32 = 250;

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SandDetail {
    pub coarseness: f64,
}

impl SandDetail {
    pub const FULL: SandDetail = SandDetail { coarseness: 1.0 };
    pub const LOW: SandDetail = SandDetail { coarseness: 2.0 };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GhostDig {
    pub seq: u32,
    pub at: Place,
    pub radius_mm: i32,
    pub depth_mm: i32,
}

impl GhostDig {
    pub fn of(seq: u32, act: &Act) -> Option<GhostDig> {
        match *act {
            Act::Dig { at, radius_mm, depth_mm } => Some(GhostDig { seq, at, radius_mm: i32::from(radius_mm), depth_mm: i32::from(depth_mm) }),
            _ => None,
        }
    }

    pub fn chunks(&self) -> BTreeSet<ChunkKey> {
        let reach = dig_reach_mm(self.radius_mm) + DIG_SPILL_MM;
        let across = |mm: i32| (mm - reach).div_euclid(CHUNK_MM)..=(mm + reach).div_euclid(CHUNK_MM);
        across(self.at.v).flat_map(|j| across(self.at.u).map(move |i| (i, j))).map(|(i, j)| ChunkKey { face: self.at.face, i, j }).collect()
    }
}

pub fn dug_m(sand: &Sand, chart: &Chart, world: DVec3) -> f64 {
    if sand.chunks().next().is_none() {
        return 0.0;
    }
    f64::from(sand.delta_mm(chart.locate(world).spot().place)) / 1000.0
}

#[derive(Resource)]
pub struct SandView {
    pub relief: Relief,
    pub chart: Chart,
    planet: Arc<Planet>,
    config: QuadtreeConfig,
    ghosts: Vec<GhostDig>,
    scratch: Sand,
    changed_s: f64,
    keys: KeySet,
    stale: Vec<Rect>,
    retargeted: bool,
    queued: BTreeMap<ChunkKey, Option<Sheet>>,
    queued_s: f64,
    disturbed: BTreeSet<ChunkKey>,
}

impl SandView {
    pub fn new(planet: Arc<Planet>, config: QuadtreeConfig, chart: Chart) -> SandView {
        SandView {
            relief: Relief::default(),
            chart,
            planet,
            config,
            ghosts: Vec::new(),
            scratch: Sand::new(),
            changed_s: f64::NEG_INFINITY,
            keys: KeySet::default(),
            stale: Vec::new(),
            retargeted: false,
            queued: BTreeMap::new(),
            queued_s: 0.0,
            disturbed: BTreeSet::new(),
        }
    }

    pub fn is_idle(&self) -> bool {
        self.relief.is_flat() && self.ghosts.is_empty() && self.keys.is_empty() && self.queued.is_empty()
    }

    pub fn follow(&mut self, sand: &Sand, ground: &dyn Ground, changed: &[ChunkKey], ghosts: Vec<GhostDig>, now_s: f64) {
        let gone: Vec<GhostDig> = self.ghosts.iter().filter(|old| !ghosts.iter().any(|new| new.seq == old.seq)).copied().collect();
        let came = ghosts.iter().any(|new| !self.ghosts.iter().any(|old| old.seq == new.seq));
        if changed.is_empty() && gone.is_empty() && !came {
            return;
        }
        let refused = gone.iter().any(|ghost| ghost.chunks().iter().all(|key| !changed.contains(key)));
        let haunted: BTreeSet<ChunkKey> = ghosts.iter().flat_map(GhostDig::chunks).collect();
        let mut due: BTreeSet<ChunkKey> = changed.iter().copied().chain(gone.iter().flat_map(GhostDig::chunks)).collect();
        due.extend(&haunted);
        for key in &haunted {
            self.scratch.adopt(*key, sand.chunk(*key).cloned().unwrap_or_default());
        }
        for ghost in &ghosts {
            self.scratch.dig(ground, ghost.at, ghost.radius_mm, ghost.depth_mm);
        }
        self.scratch.changed();
        let source = |key: &ChunkKey| if haunted.contains(key) { &self.scratch } else { sand };
        let targets = due.iter().map(|key| (*key, source(key).chunk(*key).and_then(Sheet::of))).collect();
        let tick_s = (now_s - self.changed_s).clamp(TICK_S, SLOWEST_TICK_S);
        let duration_s = match (gone.is_empty(), refused) {
            (false, true) => REFUSED_S,
            (false, false) => CONFIRMED_S,
            _ if came => GHOST_APPEARS_S,
            _ => tick_s,
        };
        self.ghosts = ghosts;
        self.disturbed.extend(changed);
        self.aim(targets, now_s, duration_s);
    }

    pub fn aim(&mut self, targets: Vec<(ChunkKey, Option<Sheet>)>, now_s: f64, duration_s: f64) {
        self.queued.extend(targets);
        self.queued_s = self.queued_s.max(duration_s);
        self.advance(now_s);
    }

    pub fn advance(&mut self, now_s: f64) {
        if self.queued.is_empty() || self.relief.waiting() {
            return;
        }
        let targets = std::mem::take(&mut self.queued).into_iter().collect();
        let moved = self.relief.aim(targets, std::mem::take(&mut self.queued_s));
        if !moved.is_empty() {
            self.changed_s = now_s;
            self.retargeted = true;
            self.disturbed.extend(&moved);
            self.stale.extend(moved.into_iter().map(Rect::of_chunk));
        }
    }

    pub fn keys_over(&self, margin_mm: f64) -> KeySet {
        let span_mm = std::f64::consts::FRAC_PI_2 * self.config.radius * 1000.0;
        let deepest = self.config.max_level;
        let mut keys = KeySet::default();
        for rect in self.relief.dug_rects() {
            let rect = rect.grown(margin_mm);
            for level in deepest.saturating_sub(DRAWN_LEVELS - 1)..=deepest {
                let cells = 1u32 << level;
                let across = |axis: usize| {
                    let at = |mm: f64| ((mm / span_mm * f64::from(cells)).floor() as i64).clamp(0, i64::from(cells) - 1) as u32;
                    at(rect.low[axis])..=at(rect.high[axis])
                };
                keys.extend(across(1).flat_map(|y| across(0).map(move |x| NodeKey { face: rect.face, level, x, y })));
            }
        }
        keys
    }
}

impl FromWorld for SandView {
    fn from_world(world: &mut World) -> SandView {
        let globe = world.resource::<GlobeWorld>();
        let source = globe.lod_plugin();
        SandView::new(source.planet, source.config, Chart { centre: source.centre, radius_m: f64::from(globe.radius) })
    }
}

fn wants_following(living: Option<Res<Living>>, view: Res<SandView>, mut told: MessageReader<SandChanged>) -> bool {
    let news = told.read().count() > 0;
    living.is_some_and(|living| news || !view.is_idle() || !living.ghosts().is_empty())
}

fn follow_sand(
    living: Res<Living>,
    time: Res<Time<Real>>,
    mut told: MessageReader<SandChanged>,
    mut view: ResMut<SandView>,
    mut dug: ResMut<DugGround>,
    mut pools: ResMut<Pools>,
    mut colliders: ResMut<DugColliders>,
    shore: Option<ResMut<ShoreSand>>,
) {
    let now_s = time.elapsed_secs_f64();
    let changed: Vec<ChunkKey> = told.read().map(|told| told.chunk).collect::<BTreeSet<_>>().into_iter().collect();
    let sand = &living.world().sand;
    if !changed.is_empty() {
        if let Some(mut shore) = shore {
            shore.follow(sand, &changed);
        }
        pools.disturb(&changed);
        colliders.disturb(&changed);
    }
    let ghosts = living.ghosts().iter().filter_map(|ghost| GhostDig::of(ghost.seq, &ghost.act)).collect();
    let finished = view.relief.finish(now_s);
    view.advance(now_s);
    view.follow(sand, living.ground(), &changed, ghosts, now_s);
    if finished || view.retargeted {
        view.keys = view.keys_over(0.0);
        dug.want(view.keys_over(ROW_MARGIN_MM));
        dug.open(view.keys.clone());
    }
}

fn is_active(living: Option<Res<Living>>, view: Res<SandView>, patches: Res<Patches>, pools: Res<Pools>, lids: Res<Lids>, colliders: Res<DugColliders>) -> bool {
    living.is_some() && (!view.is_idle() || !patches.is_empty() || !pools.is_empty() || !lids.is_empty() || !colliders.is_empty())
}

fn is_priming(primer: Res<Primer>) -> bool {
    *primer != Primer::Done
}

pub struct PlanetSandViewPlugin {
    pub detail: SandDetail,
}

impl Plugin for PlanetSandViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((SandMaterialPlugin, LidMaterialPlugin))
            .add_message::<SandChanged>()
            .insert_resource(self.detail)
            .init_resource::<SandView>()
            .init_resource::<DugGround>()
            .init_resource::<Patches>()
            .init_resource::<Primer>()
            .init_resource::<Pools>()
            .init_resource::<Lids>()
            .init_resource::<DugColliders>()
            .add_systems(Update, follow_sand.run_if(wants_following).after(LivingSet::Drive).before(LeafSelection))
            .add_systems(
                PostUpdate,
                (
                    (
                        (draw::wear, lids::wear_lids).run_if(is_active.or_else(is_priming)),
                        draw::prime.run_if(is_priming),
                        (pools::tend_pools, lids::tend_lids, draw::draw_sand).chain().run_if(is_active),
                    )
                        .chain(),
                    collider::dig_colliders.run_if(is_active),
                )
                    .before(TransformSystems::Propagate)
                    .before(VisibilitySystems::CalculateBounds)
                    .before(VisibilitySystems::VisibilityPropagate)
                    .before(AssetEventSystems),
            );
    }
}
