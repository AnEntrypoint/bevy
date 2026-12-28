mod body;
mod cut;
mod debris;
mod field;
mod fire_gpu;
mod gpu;
mod hearth;
mod marks;
mod placement;
mod pose;
mod round;
mod sound;
#[cfg(test)]
mod tests;

pub use body::MatterView;
pub(crate) use cut::{Geometry, Look, shore_kind};
pub(crate) use round::rounded_within;

use crate::planet_living::messages::{BodyChanged, Happened, ShownTick};
use crate::planet_living::{Flaming, Living, LivingSet, figure};
use crate::planet_lod::origin::{FloatingOrigin, rebase_system};
use crate::planet_sky::light::Quality;
use crate::planet_veg::gpu::buffers::{VegGpuConfig, VegKind};
use crate::planet_veg::gpu::draw::{FrozenAnimation, VegCamera, VegDrawSet};
use crate::planet_veg::gpu::store::VegStore;
use crate::planet_veg::stream::VegStream;
use crate::planet_veg::trees_render::TreeRenderData;
use crate::planet_water::world_clock::WorldClockNow;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::render_resource::TextureUsages;
use bevy::shader::Shader;
use body::{Meshes, Plants, Tick};
use gpu::MatterFrame;
use hearth::{Lit, Torch};
use jayzee_world::fire::Emitter;
use jayzee_world::place::{Ground, Spot};
use jayzee_world::sand::OFF_FACE_MM;
use jayzee_world::state::Happening;
use jayzee_world::wind;
use crate::planet_living::chart::Fine;

const FLOOR_MOST_M: f64 = 40.0;
const FLOOR_UNKNOWN_M: f32 = 0.4;

pub struct PlanetMatterViewPlugin;

impl Plugin for PlanetMatterViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MatterView>()
            .init_resource::<MatterFrame>()
            .add_message::<BodyChanged>()
            .add_message::<Happened>()
            .add_plugins(ExtractResourcePlugin::<MatterFrame>::default())
            .add_systems(
                Update,
                (take_changes, tend_bodies, feed_fires, carry_torches, compose, let_depth_be_read).chain().run_if(resource_exists::<Living>).after(rebase_system).after(LivingSet::Drive).after(LivingSet::Place),
            );
        app.add_systems(Last, keep_shore_meshes);
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            gpu::insert_shaders(&mut shaders);
            fire_gpu::insert_shaders(&mut shaders);
        }
        crate::pipeline_budget::warm_in_play(app, gpu::KEYS);
        crate::pipeline_budget::warm_in_play(app, fire_gpu::KEYS);
        gpu::add(app);
        fire_gpu::add(app);
    }
}

fn keep_shore_meshes(config: Option<Res<VegGpuConfig>>, sets: Query<&VegDrawSet, Added<VegDrawSet>>, meshes: Res<Assets<Mesh>>, mut view: ResMut<MatterView>) {
    let Some(config) = config else { return };
    let base = config.rock_base();
    let shore = || (0..config.shore.len() as u32).filter(|class| placement::breaks(*class));
    for tier in sets.iter().filter(|set| set.kind == VegKind::Rock).flat_map(|set| &set.tiers) {
        let near = shore().find(|class| base + class == tier.slot).map(|class| (class, false));
        let Some((class, far)) = near.or_else(|| shore().find(|class| config.far_slot(base + class) == Some(tier.slot)).map(|class| (class, true))) else { continue };
        if let Some(geometry) = meshes.get(&tier.mesh).and_then(Geometry::of) {
            view.bypass_change_detection().keep_shore(class, far, geometry);
        }
    }
}

fn density(quality: Option<&Quality>) -> f32 {
    match quality.copied().unwrap_or_default() {
        Quality::Low => 0.6,
        Quality::Medium => 0.8,
        _ => 1.0,
    }
}

fn blown(clock: &WorldClockNow, centre: DVec3, at: DVec3) -> DVec3 {
    DVec3::from_array(wind::over(clock.clock, clock.fraction, clock.front, (at - centre).normalize_or(DVec3::Y).to_array()))
}

fn take_changes(
    living: Res<Living>,
    clock: Res<WorldClockNow>,
    quality: Option<Res<Quality>>,
    cameras: Query<&Transform, With<VegCamera>>,
    origin: Res<FloatingOrigin>,
    mut view: ResMut<MatterView>,
    mut changes: MessageReader<BodyChanged>,
    mut happened: MessageReader<Happened>,
) {
    if changes.is_empty() && happened.is_empty() {
        return;
    }
    let now = clock.seconds();
    let view = view.bypass_change_detection();
    view.awake = true;
    let chart = living.chart();
    let floor = |at: DVec3| {
        let place = chart.locate(at);
        let ground = living.ground().height_mm(place.spot().place);
        let above = (place.height - f64::from(ground)) / 1000.0;
        if ground == OFF_FACE_MM || !(-1.0..=FLOOR_MOST_M).contains(&above) { FLOOR_UNKNOWN_M } else { above.max(0.02) as f32 }
    };
    for change in changes.read() {
        let world = living.world();
        view.take(change, world.broken(change.body), world.burn_of(change.body), now, blown(&clock, chart.centre, change.left_handed_body_to_world.translation).as_vec3());
    }
    let ear = cameras.iter().next().map(|camera| (origin.to_world(camera.translation), camera.right().as_dvec3()));
    for Happened { tick, happening } in happened.read() {
        if let Happening::Dug { at, radius_mm, depth_mm } = *happening {
            let height_mm = living.ground().height_mm(at).saturating_add(depth_mm.max(0) / 2);
            let world = chart.world(Fine::of(Spot { place: at, height_mm }));
            view.dug(world, (world - chart.centre).normalize_or(DVec3::Y).as_vec3(), radius_mm as f32 / 1000.0, *tick, now, density(quality.as_deref()));
        }
        let calls = view.react(*tick, happening, &floor, |at| blown(&clock, chart.centre, at).as_vec3(), now, density(quality.as_deref()));
        for (cue, at, made_of) in calls {
            let Some((eye, right)) = ear else { continue };
            let from = at - eye;
            sound::play(cue, &made_of, sound::heard(from.length()), from.normalize_or_zero().dot(right) * 0.8);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn tend_bodies(
    living: Res<Living>,
    mut view: ResMut<MatterView>,
    mut stream: Option<ResMut<VegStream>>,
    mut store: Option<ResMut<VegStore>>,
    origin: Res<FloatingOrigin>,
    config: Option<Res<VegGpuConfig>>,
    trees: Option<Res<TreeRenderData>>,
    cameras: Query<&Transform, With<VegCamera>>,
    sets: Query<&VegDrawSet>,
    mut meshes: ResMut<Assets<Mesh>>,
    frame: Res<MatterFrame>,
) {
    if !view.has_bodies() {
        return;
    }
    let (Some(stream), Some(store), Some(config), Some(camera)) = (stream.as_mut(), store.as_mut(), config, cameras.iter().next()) else { return };
    let eye = origin.to_world(camera.translation);
    let whole = |kind: VegKind, geometry: u32, tier: usize| {
        let slot = match kind {
            VegKind::Tree => config.tree_slot(geometry, tier as u32),
            _ if tier == 1 => config.far_slot(geometry).unwrap_or(geometry),
            _ => geometry,
        };
        sets.iter().filter(|set| set.kind == kind).flat_map(|set| &set.tiers).find(|drawn| drawn.slot == slot).map(|drawn| drawn.mesh.clone())
    };
    let plants = Plants { source: stream.source().clone(), centre: stream.centre(), species: config.tree_species, trees: trees.map(|trees| trees.assets.clone()) };
    let view = view.bypass_change_detection();
    let hidden = view.tend(eye, &plants, &mut Meshes { assets: &mut meshes, whole: &whole }, &frame.ready);
    let chart = living.chart();
    view.survey(eye, &|at| {
        let place = chart.locate(at);
        let ground = living.world().sand.height_mm(living.ground(), place.spot().place);
        (ground != OFF_FACE_MM).then(|| ((f64::from(ground) - place.height) / 1000.0) as f32)
    });
    for (seat, hide) in hidden {
        stream.set_hidden(store, seat.kind, seat.chunk, seat.index, hide);
    }
}

fn lit(living: &Living, emitter: &Emitter) -> Lit {
    let Spot { place, height_mm } = emitter.at;
    let chart = living.chart();
    let fine = Fine::of(emitter.at);
    Lit {
        key: Lit::key(place.face, place.u, place.v, height_mm),
        at: chart.world(fine),
        up: chart.tangents(fine).up,
        radius: emitter.radius_mm as f32 / 1000.0,
        power: emitter.power as f32 / 1024.0,
        leaf: emitter.leaf as f32 / 1024.0,
    }
}

fn feed_fires(living: Res<Living>, clock: Res<WorldClockNow>, shown: Res<ShownTick>, frozen: Option<Res<FrozenAnimation>>, mut view: ResMut<MatterView>, mut seen: Local<Vec<Lit>>, mut fed: Local<Option<(u64, f64)>>) {
    let view = view.bypass_change_detection();
    if !view.awake {
        return;
    }
    let now = clock.seconds();
    if fed.is_none_or(|(tick, _)| tick != shown.tick) {
        let mut emitters = Vec::new();
        living.emitters(shown.tick, &mut emitters);
        *seen = emitters.iter().map(|emitter| lit(&living, emitter)).collect();
    }
    let elapsed = fed.map_or(0.0, |(_, last)| now - last);
    *fed = Some((shown.tick, now));
    if !seen.is_empty() || !view.fires.is_out() {
        view.fires.feed(&seen, frozen.is_none().then_some(elapsed));
    }
}

fn carry_torches(
    living: Res<Living>,
    time: Res<Time>,
    frozen: Option<Res<FrozenAnimation>>,
    origin: Res<FloatingOrigin>,
    held: Query<(Entity, &Transform, &Visibility, Option<&ChildOf>), With<Flaming>>,
    carriers: Query<(&Transform, &Visibility), Without<Flaming>>,
    mut view: ResMut<MatterView>,
) {
    let centre = living.chart().centre;
    let burning = held.iter().filter(|(_, _, visibility, _)| **visibility != Visibility::Hidden).filter_map(|(entity, transform, _, carrier)| {
        let place = match carrier.map(|carrier| carriers.get(carrier.parent())) {
            Some(Ok((_, Visibility::Hidden)) | Err(_)) => return None,
            Some(Ok((carrier, _))) => carrier.mul_transform(*transform),
            None => *transform,
        };
        let at = origin.to_world(place * (Vec3::Y * figure::TORCH_TIP_M));
        Some(Torch { name: entity.to_bits(), at, up: (at - centre).normalize_or(DVec3::Y) })
    });
    let seen: Vec<Torch> = burning.collect();
    let view = view.bypass_change_detection();
    if seen.is_empty() && view.torches.are_out() {
        return;
    }
    view.awake = true;
    view.torches.carry(&seen, if frozen.is_some() { 0.0 } else { time.delta_secs_f64() });
}

fn compose(
    clock: Res<WorldClockNow>,
    shown: Res<ShownTick>,
    living: Res<Living>,
    quality: Option<Res<Quality>>,
    origin: Res<FloatingOrigin>,
    cameras: Query<&Transform, With<VegCamera>>,
    mut view: ResMut<MatterView>,
    mut frame: ResMut<MatterFrame>,
    mut heard: Local<bool>,
) {
    if !view.awake {
        return;
    }
    let Some(camera) = cameras.iter().next() else { return };
    let view = view.bypass_change_detection();
    let now = clock.seconds();
    let eye = origin.to_world(camera.translation);
    let centre = living.chart().centre;
    view.debris.expire(now);
    let drawn = view.compose(&origin, Tick { tick: shown.tick, fraction: shown.fraction, seconds: now, eye });
    let fire = fire_gpu::FireFrame::of(view, &origin, [eye, (eye - centre).normalize_or(DVec3::Y)], now, |at| blown(&clock, centre, at), density(quality.as_deref()));
    let (level, pan) = fire.as_ref().map_or((0.0, 0.0), |fire| fire.heard(camera.right().as_dvec3()));
    if level > 0.0 || *heard {
        sound::fire(level, pan);
        *heard = level > 0.0;
    }
    let (flecks, puffs) = view.debris.packed(&origin);
    let next = MatterFrame { items: drawn.items, wanted: drawn.wanted, pieces: drawn.pieces, chars: drawn.chars, marks: drawn.marks, flecks, puffs, fire, seconds: debris::wrapped(now), ready: frame.ready.clone() };
    if !frame.is_idle() || !next.is_idle() {
        *frame = next;
    }
}

fn let_depth_be_read(frame: Res<MatterFrame>, mut cameras: Query<&mut Camera3d, With<VegCamera>>) {
    if frame.fire.is_none() {
        return;
    }
    let binding = TextureUsages::TEXTURE_BINDING.bits();
    for mut camera in &mut cameras {
        if camera.depth_texture_usages.0 & binding == 0 {
            camera.depth_texture_usages.0 |= binding;
        }
    }
}
