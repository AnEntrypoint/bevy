use super::lids::{LidLook, Lids, SandLid};
use super::material::{SandArrivals, SandFrame, SandLook, SandMaterial, SandWarm, dress, mesh_asset};
use super::relief::Rect;
use super::surface::{Plot, SandMesh, Touched, kept_divisions, sand_mesh, wanted_divisions};
use super::{SandDetail, SandView};
use crate::planet_lod::atlas::{InstanceTable, NEVER_MORPHED};
use crate::planet_lod::dug::DugGround;
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_lod::patch::{PatchRow, build_patch_sliced};
use crate::planet_lod::quadtree::NodeKey;
use crate::planet_lod::stream::{ClimateBake, KeyMap, KeySet, PatchKey};
use crate::planet_lod::yield_slice::sliced;
use crate::planet_material::terrain::{TerrainFrame, TerrainMaterial, TerrainMaterialHandle};
use crate::pipeline_budget::AppReady;
use crate::planet_sky::light::Sun;
use crate::planet_water::mesh::WaterMesh;
use crate::planet_water::surface::{WaterParamsBuffer, water_mesh_asset};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{NoAutoAabb, NoFrustumCulling, RenderLayers};
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};

pub const SEEN_WITHIN_M: f32 = 800.0;
const FORGOTTEN_BEYOND: f32 = 1.1;
const ROWS_IN_FLIGHT: usize = 6;
const LATER_BUILDS_PER_FRAME: usize = 2;
const FIRST_BUILDS_PER_FRAME: usize = 8;
const MESH_BYTES_PER_FRAME: usize = 2_500_000;
const BOUNDS_MARGIN_M: f32 = 2.0;

#[derive(Component)]
pub struct SandPatch;

#[derive(Component)]
pub struct SandPrimer;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Primer {
    #[default]
    Waiting,
    Compiling,
    Done,
}

struct Version {
    entity: Entity,
    mesh: AssetId<Mesh>,
    divisions: usize,
    moving: bool,
    flat_after: bool,
}

impl Version {
    fn remove(self, commands: &mut Commands, arrivals: &SandArrivals) {
        commands.entity(self.entity).despawn();
        arrivals.forget(self.mesh);
    }
}

#[derive(Default)]
struct Built {
    shown: Option<Version>,
    next: Option<Version>,
    outdated: bool,
    leaving: bool,
}

impl Built {
    fn versions(&self) -> impl Iterator<Item = &Version> {
        self.shown.iter().chain(&self.next)
    }

    fn divisions(&self) -> Option<usize> {
        self.versions().last().map(|version| version.divisions)
    }

    fn is_prepared(&self, arrivals: &SandArrivals) -> bool {
        !self.outdated && (self.leaving || self.next.as_ref().is_none_or(|next| arrivals.has(next.mesh)))
    }

    fn rests_flat(&self) -> bool {
        !self.outdated && self.next.is_none() && self.shown.as_ref().is_some_and(|shown| shown.flat_after)
    }
}

#[derive(Resource, Default)]
pub struct Patches {
    built: KeyMap<Built>,
    flat: KeySet,
    rows: Vec<(NodeKey, Task<PatchRow>)>,
}

impl Patches {
    pub fn is_empty(&self) -> bool {
        self.built.is_empty() && self.rows.is_empty()
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.built.len()
    }

    #[cfg(test)]
    pub fn shown_and_next(&self, key: &NodeKey) -> [Option<AssetId<Mesh>>; 2] {
        self.built.get(key).map_or([None; 2], |built| [&built.shown, &built.next].map(|version| version.as_ref().map(|version| version.mesh)))
    }

    fn outdate(&mut self, view: &SandView, stale: &[Rect], commands: &mut Commands, arrivals: &SandArrivals) {
        let is_hit = |key: &NodeKey| {
            let plot = Plot::of(*key, view.config.radius);
            let reach = plot.rect().grown(plot.reach_mm(1));
            stale.iter().any(|rect| rect.meets(&reach))
        };
        self.flat.retain(|key| view.keys.contains(key) && !is_hit(key));
        for (key, built) in &mut self.built {
            if is_hit(key) || built.versions().any(|version| version.moving) {
                (built.outdated, built.leaving) = (true, false);
                if let Some(next) = built.next.take() {
                    next.remove(commands, arrivals);
                }
            }
        }
    }

    fn missing(&self, view: &SandView, patch: &Live) -> bool {
        patch.is_near() && view.keys.contains(&patch.key) && !self.flat.contains(&patch.key)
    }
}

#[derive(Clone, Copy)]
struct Base {
    entity: Entity,
    veiled: bool,
}

#[derive(Clone, Copy)]
struct Live {
    key: NodeKey,
    centre: Vec3,
    morph_start: f32,
    drawn: bool,
    base: Option<Base>,
    distance_m: f32,
}

impl Live {
    fn is_near(&self) -> bool {
        self.distance_m <= SEEN_WITHIN_M
    }
}

struct Planned {
    live: Live,
    divisions: usize,
    touched: Touched,
}

pub fn wear(
    mut commands: Commands,
    terrain: Option<Res<TerrainMaterialHandle>>,
    terrains: Res<Assets<TerrainMaterial>>,
    look: Option<Res<SandLook>>,
    mut materials: ResMut<Assets<SandMaterial>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let Some(terrain) = terrain.and_then(|handle| terrains.get(&handle.0)) else { return };
    if let Some(look) = dress(look.as_deref(), terrain, &mut materials, &mut buffers) {
        commands.insert_resource(look);
    }
}

fn unseen_sand() -> SandMesh {
    let up = vec![[0.0, 1.0, 0.0]; 3];
    SandMesh {
        positions: vec![[0.0; 3]; 3],
        normals: up.clone(),
        climate: vec![[0.0; 2]; 3],
        height_and_before: vec![[0.0; 2]; 3],
        coarse: vec![[0.0, 1.0, 0.0, 0.0]; 3],
        facing_before: up.clone(),
        facing_after: up,
        after_and_fresh: vec![[0.0; 2]; 3],
        indices: vec![0, 1, 2],
        moving: false,
        flat_after: false,
    }
}

fn unseen_lid() -> WaterMesh {
    WaterMesh { positions: vec![[0.0; 3]; 3], dirs: vec![[0.0, 1.0, 0.0]; 3], land: vec![[0.0; 2]; 3], indices: vec![0, 1, 2] }
}

#[allow(clippy::too_many_arguments)]
pub fn prime(
    mut commands: Commands,
    ready: Option<Res<AppReady>>,
    warm: Res<SandWarm>,
    look: Option<Res<SandLook>>,
    lid: Option<Res<LidLook>>,
    water: Option<Res<WaterParamsBuffer>>,
    primers: Query<Entity, With<SandPrimer>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut primer: ResMut<Primer>,
) {
    match *primer {
        Primer::Waiting => {
            let Some(look) = look.filter(|_| ready.is_none_or(|ready| ready.0) && (water.is_none() || lid.is_some())) else { return };
            let sand = meshes.add(mesh_asset(unseen_sand()));
            commands.spawn((SandPrimer, Mesh3d(sand), MeshMaterial3d(look.material.clone()), MeshTag::new(NEVER_MORPHED.to_bits()), NoFrustumCulling));
            if let Some(lid) = lid {
                let mesh = meshes.add(water_mesh_asset(unseen_lid()));
                commands.spawn((SandPrimer, SandLid, Mesh3d(mesh), MeshMaterial3d(lid.0.clone()), NoFrustumCulling));
            }
            warm.ask();
            *primer = Primer::Compiling;
        }
        Primer::Compiling if warm.ready() => {
            for entity in &primers {
                commands.entity(entity).despawn();
            }
            *primer = Primer::Done;
        }
        _ => {}
    }
}

fn start_rows(view: &SandView, dug: &DugGround, climate: Option<&ClimateBake>, patches: &mut Patches, wanted: &[NodeKey]) {
    let Some(baked) = climate.and_then(ClimateBake::ready) else { return };
    for &key in wanted {
        if patches.rows.len() >= ROWS_IN_FLIGHT {
            return;
        }
        if patches.rows.iter().any(|(other, _)| *other == key) {
            continue;
        }
        let (planet, config, baked) = (view.planet.clone(), view.config.clone(), baked.clone());
        let task = AsyncComputeTaskPool::get().spawn(async move {
            #[cfg(target_arch = "wasm32")]
            if crate::planet_lod::offload::available()
                && let Some(row) = crate::planet_lod::offload::build_patch(key).await
            {
                return row;
            }
            sliced(build_patch_sliced(&planet, &baked, &config, key)).await
        });
        patches.rows.push((key, task));
    }
}

fn finish_rows(dug: &mut DugGround, patches: &mut Patches) {
    let mut index = 0;
    while index < patches.rows.len() {
        match check_ready(&mut patches.rows[index].1) {
            Some(row) => {
                let (key, _) = patches.rows.swap_remove(index);
                dug.keep(key, &row);
            }
            None => index += 1,
        }
    }
}

fn thinned(planned: &mut [Planned]) {
    planned.sort_by(|a, b| b.live.distance_m.total_cmp(&a.live.distance_m));
    let bytes = |planned: &[Planned]| planned.iter().map(|plan| plan.touched.mesh_bytes(plan.divisions)).sum::<usize>();
    while bytes(planned) > MESH_BYTES_PER_FRAME && planned.iter().any(|plan| plan.divisions > 1) {
        for index in 0..planned.len() {
            planned[index].divisions = (planned[index].divisions / 2).max(1);
            if bytes(planned) <= MESH_BYTES_PER_FRAME {
                break;
            }
        }
    }
}

fn bounds(mesh: &SandMesh) -> Aabb {
    let (low, high) = mesh.positions.iter().map(|position| Vec3::from_array(*position)).fold((Vec3::MAX, Vec3::MIN), |(low, high), at| (low.min(at), high.max(at)));
    let rise = mesh.coarse.iter().map(|coarse| coarse[3].abs()).fold(0.0, f32::max);
    let margin = Vec3::splat(BOUNDS_MARGIN_M + rise);
    Aabb::from_min_max(low - margin, high + margin)
}

type BasePatches<'w, 's> = Query<'w, 's, (Entity, &'static PatchKey, &'static Transform, &'static Visibility, Has<RenderLayers>), Without<SandPatch>>;
type SandPatches<'w, 's> = Query<'w, 's, (&'static mut Transform, &'static mut Visibility, &'static mut MeshTag), With<SandPatch>>;
type Eye<'w, 's> = Query<'w, 's, &'static Transform, (With<Camera3d>, Without<SandPatch>, Without<PatchKey>)>;

#[derive(bevy::ecs::system::SystemParam)]
pub struct Scene<'w, 's> {
    origin: Res<'w, FloatingOrigin>,
    frame: Res<'w, TerrainFrame>,
    detail: Res<'w, SandDetail>,
    warm: Res<'w, SandWarm>,
    arrivals: Res<'w, SandArrivals>,
    lids: Option<Res<'w, Lids>>,
    time: Res<'w, Time<Real>>,
    climate: Option<Res<'w, ClimateBake>>,
    bases: BasePatches<'w, 's>,
    eye: Eye<'w, 's>,
    sun: Query<'w, 's, &'static Transform, (With<DirectionalLight>, With<Sun>, Without<SandPatch>)>,
}

fn live_patches(view: &SandView, patches: &Patches, scene: &Scene, instances: Option<&InstanceTable>, eye: Vec3) -> Vec<Live> {
    let keys: Vec<NodeKey> = view.keys.iter().chain(patches.built.keys().filter(|key| !view.keys.contains(*key))).copied().collect();
    let bases: KeyMap<(Base, Vec3, bool)> = scene
        .bases
        .iter()
        .filter(|(_, key, ..)| view.keys.contains(&key.0) || patches.built.contains_key(&key.0))
        .map(|(entity, key, transform, visibility, veiled)| (key.0, (Base { entity, veiled }, transform.translation, *visibility != Visibility::Hidden)))
        .collect();
    let mut live: Vec<Live> = keys
        .into_iter()
        .filter_map(|key| {
            let seen = |centre: Vec3| (centre.distance(eye) - key.size_m(view.config.radius) as f32).max(0.0);
            let in_atlas = instances.and_then(|table| table.placement(&key).map(|(centre, morph_start)| Live { key, centre, morph_start, drawn: table.is_drawn(&key), base: None, distance_m: seen(centre) }));
            in_atlas.or_else(|| bases.get(&key).map(|&(base, centre, drawn)| Live { key, centre, morph_start: NEVER_MORPHED, drawn, base: Some(base), distance_m: seen(centre) }))
        })
        .collect();
    live.sort_by(|a, b| b.drawn.cmp(&a.drawn).then(a.distance_m.total_cmp(&b.distance_m)).then((a.key.level, a.key.x, a.key.y).cmp(&(b.key.level, b.key.x, b.key.y))));
    live
}

fn plan(view: &SandView, dug: &DugGround, patches: &mut Patches, live: &[Live], coarseness: f64) -> Vec<Planned> {
    let mut planned: Vec<Planned> = Vec::new();
    let (mut later, mut first) = (0, 0);
    for patch in live {
        let missing = patches.missing(view, patch);
        let plot = Plot::of(patch.key, view.config.radius);
        let distance_m = f64::from(patch.distance_m);
        let mut built = patches.built.get_mut(&patch.key);
        let divisions = match built.as_deref().and_then(Built::divisions) {
            Some(current) => kept_divisions(current, plot.cell_mm, distance_m, coarseness),
            None => wanted_divisions(plot.cell_mm, distance_m, coarseness),
        };
        let due = match built.as_deref() {
            Some(built) if built.outdated => true,
            Some(built) if built.leaving || built.next.is_some() || built.divisions() == Some(divisions) => false,
            None if !missing => false,
            None if patch.drawn => {
                first += 1;
                first <= FIRST_BUILDS_PER_FRAME
            }
            _ => {
                later += 1;
                later <= LATER_BUILDS_PER_FRAME
            }
        };
        if !due {
            continue;
        }
        let touched = plot.touched(&view.relief, divisions);
        if touched.count() == 0 || !dug.wants(&patch.key) {
            match built.as_deref_mut() {
                Some(built) => (built.outdated, built.leaving) = (false, true),
                None => {
                    patches.flat.insert(patch.key);
                }
            }
        } else if dug.row(&patch.key).is_some() {
            planned.push(Planned { live: *patch, divisions, touched });
        }
    }
    thinned(&mut planned);
    planned
}

#[allow(clippy::too_many_arguments)]
pub fn draw_sand(
    mut commands: Commands,
    scene: Scene,
    mut view: ResMut<SandView>,
    mut dug: ResMut<DugGround>,
    mut patches: ResMut<Patches>,
    look: Option<ResMut<SandLook>>,
    mut instances: Option<ResMut<InstanceTable>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut placed: SandPatches,
) {
    let (Some(mut look), Some(camera)) = (look, scene.eye.iter().next()) else { return };
    let (view, patches, arrivals) = (&mut *view, &mut *patches, &*scene.arrivals);
    let now_s = scene.time.elapsed_secs_f64();
    finish_rows(&mut dug, patches);
    if std::mem::take(&mut view.retargeted) {
        let stale = std::mem::take(&mut view.stale);
        patches.outdate(view, &stale, &mut commands, arrivals);
    }
    let live = live_patches(view, patches, &scene, instances.as_deref(), camera.translation);
    let rowless: Vec<NodeKey> = live
        .iter()
        .filter(|patch| patches.built.contains_key(&patch.key) || patches.missing(view, patch))
        .map(|patch| patch.key)
        .filter(|key| dug.wants(key) && dug.row(key).is_none())
        .collect();
    start_rows(view, &dug, scene.climate.as_deref(), patches, &rowless);

    for plan in plan(view, &dug, patches, &live, scene.detail.coarseness) {
        let key = plan.live.key;
        let Some(row) = dug.row(&key) else { continue };
        let mesh = sand_mesh(row, key, plan.divisions, &view.relief, &view.chart, &plan.touched);
        let (aabb, moving, flat_after) = (bounds(&mesh), mesh.moving, mesh.flat_after);
        if flat_after && !moving {
            match patches.built.get_mut(&key) {
                Some(built) => (built.outdated, built.leaving) = (false, true),
                None => {
                    patches.flat.insert(key);
                }
            }
            continue;
        }
        let handle = meshes.add(mesh_asset(mesh));
        let mesh = handle.id();
        let entity = commands
            .spawn((
                SandPatch,
                Mesh3d(handle),
                MeshMaterial3d(look.material.clone()),
                Transform::from_translation(plan.live.centre),
                Visibility::Hidden,
                MeshTag::new(plan.live.morph_start.to_bits()),
                aabb,
                NoAutoAabb,
            ))
            .id();
        arrivals.watch(mesh);
        scene.warm.ask();
        let built = patches.built.entry(key).or_default();
        built.outdated = false;
        if let Some(superseded) = built.next.replace(Version { entity, mesh, divisions: plan.divisions, moving, flat_after }) {
            superseded.remove(&mut commands, arrivals);
        }
    }

    let warm = scene.warm.ready();
    let is_prepared = |patch: &Live| match patches.built.get(&patch.key) {
        Some(built) if !patch.drawn && built.shown.is_none() => !built.outdated,
        Some(built) => built.is_prepared(arrivals) && (warm || built.next.is_none()),
        None => !patch.drawn || !patches.missing(view, patch),
    };
    let lands = view.relief.ripe(now_s) && scene.lids.as_ref().is_none_or(|lids| lids.at_rest()) && live.iter().all(is_prepared);
    if lands {
        view.relief.land(now_s);
    }
    let settled = !view.relief.moving();
    let kept: KeySet = live.iter().filter(|patch| patch.distance_m <= SEEN_WITHIN_M * FORGOTTEN_BEYOND).map(|patch| patch.key).collect();
    let is_free = !view.relief.waiting();
    let mut gone: Vec<NodeKey> = Vec::new();
    for (key, built) in &mut patches.built {
        if is_free
            && !built.outdated
            && warm
            && built.next.as_ref().is_some_and(|next| arrivals.has(next.mesh))
            && let Some(old) = std::mem::replace(&mut built.shown, built.next.take())
        {
            old.remove(&mut commands, arrivals);
        }
        if !kept.contains(key) || (is_free && (built.leaving || (settled && built.rests_flat()))) {
            gone.push(*key);
        }
    }
    for key in &gone {
        let Some(built) = patches.built.remove(key) else { continue };
        for version in built.shown.into_iter().chain(built.next) {
            version.remove(&mut commands, arrivals);
        }
        if kept.contains(key) && view.keys.contains(key) {
            patches.flat.insert(*key);
        }
        if let Some(table) = instances.as_deref_mut().filter(|table| table.is_replaced(key)) {
            table.set_replaced(*key, false);
        }
    }

    for patch in &live {
        let shown = patches.built.get(&patch.key).and_then(|built| built.shown.as_ref());
        for version in patches.built.get(&patch.key).into_iter().flat_map(|built| built.versions()) {
            if let Ok((mut transform, mut visibility, mut tag)) = placed.get_mut(version.entity) {
                let is_shown = patch.drawn && shown.is_some_and(|shown| shown.entity == version.entity);
                transform.set_if_neq(Transform::from_translation(patch.centre));
                visibility.set_if_neq(if is_shown { Visibility::Visible } else { Visibility::Hidden });
                tag.set_if_neq(MeshTag::new(patch.morph_start.to_bits()));
            }
        }
        match patch.base {
            None => {
                if let Some(table) = instances.as_deref_mut().filter(|table| table.is_replaced(&patch.key) != shown.is_some()) {
                    table.set_replaced(patch.key, shown.is_some());
                }
            }
            Some(base) if base.veiled && shown.is_none() => {
                commands.entity(base.entity).remove::<RenderLayers>();
            }
            Some(base) if !base.veiled && shown.is_some() => {
                commands.entity(base.entity).insert(RenderLayers::none());
            }
            Some(_) => {}
        }
    }
    let is_dressed = |patch: &&Live| !patch.is_near() || patches.flat.contains(&patch.key) || patches.built.get(&patch.key).is_some_and(|built| built.shown.is_some());
    dug.dress(live.iter().filter(is_dressed).map(|patch| patch.key).collect(), warm);

    if let Some(sun) = scene.sun.iter().next() {
        let clock = instances.as_deref().map_or(0.0, InstanceTable::morph_clock);
        let frame = SandFrame::seen(&scene.frame, &scene.origin, camera.translation, sun.forward().as_vec3(), clock, view.relief.share(now_s));
        if look.frame != frame {
            look.frame = frame;
        }
    }
}
