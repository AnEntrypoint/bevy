pub mod dress;
pub mod host;
pub mod marks;
pub mod yard;

#[cfg(test)]
mod tests;

use crate::planet_living::messages::{BodyChanged, SandChanged};
use crate::planet_living::session::Role;
use crate::planet_living::{Living, LivingSet, PlanetLivingPlugin, Solids};
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_shore::ShoreTouch;
use crate::planet_soft::{SoftPusher, SoftPushers};
use crate::planet_water::world_clock::WorldClockNow;
use bevy::camera::visibility::VisibilityRange;
use bevy::math::DVec3;
use bevy::prelude::*;
use dress::{Detail, Skin, VARIANTS, variant_of};
use host::{Changes, Field, Host};
use jayzee_world::bodies::turn::{self, length, scaled, sub, unit};
use jayzee_world::bodies::{Id, Kind, Mode, Motion, Post, Pusher, Receiver, Scene, State, holds_still, litter, point_of, shove};
use jayzee_world::clock::TICK_MS;
use jayzee_world::place::{CHUNK_MM, ChunkKey, Ground, Place};
use jayzee_world::walk::edge;
use marks::{Dampness, TOUCHES_PER_FRAME, WETNESS_STEPS};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use yard::single_turn;

pub const DRAWN_M: f64 = 130.0;
pub const FADES_FROM_M: f64 = 98.0;
pub const FADED_M: f64 = 118.0;
const GROWS_S: f64 = 0.5;
const PUSHES_CLOTH_M: f64 = 30.0;
const LITTER_REACH_MM: i32 = 96_000;
const STREWN_MM: i32 = 230_000;
const LITTER_KEPT_CHUNKS: usize = 512;
const PREDICT_M: f64 = 3.5;
const PREDICT_STEP_MAX_S: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlanetBodiesPlugin {
    pub hosting: bool,
}

impl PlanetBodiesPlugin {
    pub fn beside(living: &PlanetLivingPlugin) -> PlanetBodiesPlugin {
        PlanetBodiesPlugin { hosting: living.role != Role::Guest }
    }
}

#[derive(Resource, Default)]
pub struct BodiesPost(pub Post);

#[derive(Default)]
pub struct Litter {
    seed: Option<u64>,
    chunks: BTreeMap<ChunkKey, Vec<(Id, Kind, State)>>,
    middles: Vec<ChunkKey>,
    wanted: Vec<ChunkKey>,
}

#[derive(Resource, Default)]
pub struct Bodies {
    host: Option<Host>,
    litter: Litter,
    receiver: Receiver,
    generation: u64,
}

struct Shown {
    entity: Entity,
    parts: Vec<(Entity, Skin)>,
    damp: Dampness,
    dressed: u8,
    placed: Option<(State, DVec3)>,
    pushers: Vec<SoftPusher>,
    grown: f64,
}

#[derive(Resource)]
struct Wardrobe {
    grain: Handle<Image>,
    meshes: HashMap<(Kind, u32), Vec<(Skin, Detail, Handle<Mesh>)>>,
    materials: HashMap<(Skin, u8), Handle<StandardMaterial>>,
}

impl Plugin for PlanetBodiesPlugin {
    fn build(&self, app: &mut App) {
        let bodies = Bodies { host: self.hosting.then(|| Host::new(0)), ..Bodies::default() };
        app.insert_resource(bodies)
            .init_resource::<BodiesPost>()
            .add_message::<ShoreTouch>()
            .add_message::<SandChanged>()
            .add_message::<BodyChanged>()
            .add_systems(PostStartup, weave)
            .add_systems(Update, (strew, exchange).chain().after(LivingSet::Drive).before(LivingSet::Place))
            .add_systems(Update, show.in_set(LivingSet::Place));
    }
}

pub fn chunks_around(place: Place, reach_mm: i32) -> Vec<ChunkKey> {
    let span = edge::span_mm();
    let mut found: Vec<(i64, ChunkKey)> = Vec::new();
    for seen in std::iter::once(place).chain(edge::neighbours(place, reach_mm)) {
        let middle = seen.chunk();
        let rings = reach_mm / CHUNK_MM + 1;
        for (di, dj) in (-rings..=rings).flat_map(|dj| (-rings..=rings).map(move |di| (di, dj))) {
            let key = ChunkKey { i: middle.i + di, j: middle.j + dj, ..middle };
            let origin = key.origin();
            let gap = |from: i32, at: i32| i64::from((from - at).max(at - from - CHUNK_MM).max(0));
            let (du, dv) = (gap(origin.u, seen.u), gap(origin.v, seen.v));
            let is_on_face = (0..=span).contains(&origin.u) && (0..=span).contains(&origin.v);
            let apart = du * du + dv * dv;
            if is_on_face && apart < i64::from(reach_mm) * i64::from(reach_mm) && Id::new(key, 0).is_some() {
                found.push((apart, key));
            }
        }
    }
    found.sort_unstable();
    let mut known = BTreeSet::new();
    found.into_iter().map(|(_, key)| key).filter(|key| known.insert(*key)).collect()
}

impl Litter {
    pub fn tend(&mut self, seed: u64, middles: &[Place], ground: &dyn Ground, receiver: &mut Receiver) {
        if self.seed != Some(seed) {
            if self.seed.is_some() {
                *receiver = Receiver::default();
            }
            *self = Litter { seed: Some(seed), ..Litter::default() };
        }
        let chunks: Vec<ChunkKey> = middles.iter().map(Place::chunk).collect();
        if chunks != self.middles {
            let around: Vec<Vec<ChunkKey>> = middles.iter().map(|place| chunks_around(*place, STREWN_MM)).collect();
            let near: BTreeSet<ChunkKey> = around.iter().flatten().copied().collect();
            if self.chunks.len() > LITTER_KEPT_CHUNKS {
                self.chunks.retain(|key, _| near.contains(key) || {
                    receiver.forget(*key);
                    false
                });
            }
            let deepest = around.iter().map(Vec::len).max().unwrap_or(0);
            let mut asked = BTreeSet::new();
            let turns = (0..deepest).flat_map(|n| around.iter().filter_map(move |list| list.get(n).copied()));
            self.wanted = turns.filter(|key| !self.chunks.contains_key(key) && asked.insert(*key)).collect();
            self.wanted.reverse();
            self.middles = chunks;
        }
        if let Some(key) = self.wanted.pop() {
            let found = litter(seed, key, ground);
            found.iter().for_each(|(id, kind, state)| receiver.expect(*id, *kind, *state));
            self.chunks.insert(key, found);
        }
    }

    pub fn remind(&self, receiver: &mut Receiver) {
        for (id, kind, state) in self.chunks.values().flatten() {
            receiver.expect(*id, *kind, *state);
        }
    }

    pub fn within(&self, places: &[Place], reach_mm: i32) -> Vec<(Id, Kind, State)> {
        let keys: BTreeSet<ChunkKey> = places.iter().flat_map(|place| chunks_around(*place, reach_mm)).collect();
        keys.iter().filter_map(|key| self.chunks.get(key)).flatten().copied().collect()
    }
}

fn ticks_of(now: &WorldClockNow) -> f64 {
    now.clock.tick as f64 + now.fraction
}

fn strew(living: Res<Living>, mut bodies: ResMut<Bodies>) {
    let Bodies { host, litter, receiver, generation } = &mut *bodies;
    let mut middles = vec![living.walker().spot.place];
    middles.extend(host.iter().flat_map(Host::guests).map(|spot| spot.place));
    litter.tend(living.world().clock.seed, &middles, living.ground(), receiver);
    if *generation != receiver.generation() {
        *generation = receiver.generation();
        litter.remind(receiver);
    }
}

fn exchange(
    time: Res<Time<Real>>,
    living: Res<Living>,
    now: Res<WorldClockNow>,
    mut bodies: ResMut<Bodies>,
    mut post: ResMut<BodiesPost>,
    mut solids: ResMut<Solids>,
    mut sand: MessageReader<SandChanged>,
    mut fallen: MessageReader<BodyChanged>,
) {
    let changes = Changes { dug: sand.read().map(|change| change.chunk).collect(), bodies: fallen.read().map(|change| change.body).collect() };
    let post = &mut post.bypass_change_detection().0;
    let Bodies { host, litter, receiver, .. } = &mut *bodies;
    let walker = living.walker();
    let own = Pusher::of(walker.spot, walker.velocity);
    let ticks = ticks_of(&now);
    let scene = Scene { world: living.world(), ground: living.ground(), front: now.front, ticks };
    let Some(host) = host else {
        post.arrived.drain(..).for_each(|bytes| {
            receiver.accept(&bytes);
        });
        (post.opened.clear(), post.closed.clear(), post.walked.clear());
        predict(receiver, &scene, &own, time.delta_secs_f64().min(PREDICT_STEP_MAX_S));
        gather_solids(receiver, &scene, &own, &mut solids.0);
        return;
    };
    let room_ms = ticks * TICK_MS;
    host.hear(post, room_ms);
    let field = Field { world: living.world(), ground: living.ground(), shapes: living.shapes(), chart: living.chart() };
    let mut middles = vec![walker.spot.place];
    middles.extend(host.guests().map(|spot| spot.place));
    let near = if host.wants_litter(living.world().clock.tick) { litter.within(&middles, LITTER_REACH_MM) } else { Vec::new() };
    for (id, kind, state) in host.advance(&field, own, &near, &changes) {
        receiver.learn(id, kind, state, f64::NEG_INFINITY);
    }
    host.tell(post, room_ms);
    gather_solids(receiver, &scene, &own, &mut solids.0);
}

pub fn gather_solids(receiver: &mut Receiver, scene: &Scene, own: &Pusher, solids: &mut Vec<(Kind, Motion)>) {
    solids.clear();
    for id in receiver.around(own.feet, PREDICT_M) {
        solids.extend(receiver.draw(id, scene).map(|drawn| (drawn.kind, drawn.motion)));
    }
}

pub fn predict(receiver: &mut Receiver, scene: &Scene, own: &Pusher, seconds: f64) {
    if seconds <= 0.0 {
        return;
    }
    for id in receiver.around(own.feet, PREDICT_M) {
        let Some((kind, state)) = receiver.state(id) else { continue };
        let Some(drawn) = receiver.draw(id, scene) else { continue };
        let Some(shoved) = shove(kind, &drawn.motion, [0.0; 3], own, seconds) else { continue };
        let moves = length(drawn.motion.velocity) > 0.05 || state.mode != Mode::Rest || !holds_still(kind, &state, &shoved, seconds);
        if moves {
            receiver.push(id, scene.ticks, scaled(shoved.impulse, 1.0 / kind.make().mass_kg));
        }
    }
}

pub fn soft_pushers(kind: Kind, motion: &Motion, centre: DVec3) -> Vec<SoftPusher> {
    let up = unit(motion.at);
    let make = kind.make();
    let tall_m = kind.extent_m(turn::turned_back(motion.turn, up));
    let shares: &[f64] = if kind == Kind::Log { &[-0.75, -0.25, 0.25, 0.75] } else { &[0.0] };
    let radius_m = (if kind == Kind::Log { make.length_m / 8.0 } else { make.radius_m * 1.3 }) as f32;
    let middles = shares.iter().map(|share| turn::add(motion.at, turn::turned(motion.turn, [0.0, share * make.length_m / 2.0, 0.0])));
    middles.map(|middle| SoftPusher { foot: DVec3::from_array(sub(middle, scaled(up, tall_m / 2.0))) + centre, radius_m, tall_m: tall_m as f32 }).collect()
}

fn weave(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(Wardrobe { grain: images.add(dress::grain()), meshes: HashMap::new(), materials: HashMap::new() });
}

pub fn seen_between(kind: Kind, detail: Detail) -> VisibilityRange {
    let swaps_m = (12.0 + 24.0 * kind.reach_m()) as f32;
    let swap = swaps_m..swaps_m * 1.2;
    let (start_margin, end_margin) = match detail {
        Detail::Near => (0.0..0.0, swap),
        Detail::Far => (swap, FADES_FROM_M as f32..FADED_M as f32),
    };
    VisibilityRange { start_margin, end_margin, use_aabb: false }
}

pub fn grown(before: Option<f64>, far_m: f64, seconds: f64) -> f64 {
    match before {
        Some(before) => (before + seconds / GROWS_S).min(1.0),
        None => f64::from(u8::from(far_m >= FADED_M)),
    }
}

impl Wardrobe {
    fn meshes(&mut self, kind: Kind, variant: u32, meshes: &mut Assets<Mesh>) -> Vec<(Skin, Detail, Handle<Mesh>)> {
        let made = self.meshes.entry((kind, variant % VARIANTS));
        made.or_insert_with(|| {
            let forms = [Detail::Near, Detail::Far].into_iter().flat_map(|detail| dress::forms(kind, variant % VARIANTS, detail).into_iter().map(move |(skin, form)| (skin, detail, form)));
            forms.map(|(skin, detail, form)| (skin, detail, meshes.add(form.mesh()))).collect()
        })
        .clone()
    }

    fn material(&mut self, skin: Skin, step: u8, materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        let grain = &self.grain;
        let wetness = f32::from(step) / f32::from(WETNESS_STEPS - 1);
        self.materials.entry((skin, step)).or_insert_with(|| materials.add(dress::material(skin, wetness, grain))).clone()
    }
}

fn show(
    mut commands: Commands,
    time: Res<Time<Real>>,
    living: Res<Living>,
    now: Res<WorldClockNow>,
    origin: Res<FloatingOrigin>,
    wardrobe: Option<ResMut<Wardrobe>>,
    mut bodies: ResMut<Bodies>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut places: Query<&mut Transform>,
    mut touches: MessageWriter<ShoreTouch>,
    soft: Option<ResMut<SoftPushers>>,
    mut shown: Local<BTreeMap<Id, Shown>>,
) {
    let Some(mut wardrobe) = wardrobe else { return };
    let eye = point_of(living.walker().spot);
    let centre = living.chart().centre;
    let seconds = time.delta_secs_f64().min(0.25);
    let scene = Scene { world: living.world(), ground: living.ground(), front: now.front, ticks: ticks_of(&now) };
    let receiver = &mut bodies.receiver;
    let near: BTreeSet<Id> = receiver.around(eye, DRAWN_M).into_iter().collect();
    shown.retain(|id, body| {
        let stays = near.contains(id);
        if !stays {
            commands.entity(body.entity).despawn();
        }
        stays
    });
    let mut splashes: Vec<(f64, ShoreTouch)> = Vec::new();
    for id in near {
        if let Some(body) = shown.get_mut(&id)
            && body.damp.is_dry()
            && body.placed.is_some()
            && receiver.still(id).map(|state| (state, origin.position)) == body.placed
        {
            continue;
        }
        let Some(drawn) = receiver.draw(id, &scene) else { continue };
        let at = DVec3::from_array(drawn.motion.at) + centre;
        let far_m = length(sub(drawn.motion.at, eye));
        let grown = grown(shown.get(&id).map(|body| body.grown), far_m, seconds);
        let size = drawn.presence * grown * grown * (3.0 - 2.0 * grown);
        let place = Transform { translation: origin.to_local(at), rotation: single_turn(drawn.motion.turn), scale: Vec3::splat((size as f32).max(0.001)) };
        let body = shown.entry(id).or_insert_with(|| {
            let damp = Dampness::new(id, drawn.mode);
            let entity = commands.spawn((place, Visibility::default(), Name::new("planet-body"))).id();
            let parts = wardrobe
                .meshes(drawn.kind, variant_of(id), &mut meshes)
                .into_iter()
                .map(|(skin, detail, mesh)| {
                    let material = wardrobe.material(skin, damp.step(), &mut materials);
                    (commands.spawn((Mesh3d(mesh), MeshMaterial3d(material), seen_between(drawn.kind, detail), Transform::default(), Visibility::Inherited, ChildOf(entity))).id(), skin)
                })
                .collect();
            Shown { entity, parts, damp, dressed: damp.step(), placed: None, pushers: Vec::new(), grown }
        });
        body.grown = grown;
        if let Ok(mut transform) = places.get_mut(body.entity) {
            transform.set_if_neq(place);
            body.placed = receiver.still(id).filter(|_| grown >= 1.0).map(|state| (state, origin.position));
        }
        body.pushers = if far_m < PUSHES_CLOTH_M { soft_pushers(drawn.kind, &drawn.motion, centre) } else { Vec::new() };
        if let Some(touch) = body.damp.follow(&drawn, seconds) {
            splashes.push((far_m, touch));
        }
        if body.dressed != body.damp.step() {
            body.dressed = body.damp.step();
            for (part, skin) in &body.parts {
                commands.entity(*part).insert(MeshMaterial3d(wardrobe.material(*skin, body.dressed, &mut materials)));
            }
        }
    }
    if let Some(mut soft) = soft {
        soft.0.clear();
        soft.0.extend(shown.values().flat_map(|body| &body.pushers));
    }
    splashes.sort_by(|a, b| a.0.total_cmp(&b.0));
    touches.write_batch(splashes.into_iter().take(TOUCHES_PER_FRAME).map(|(_, touch)| touch));
}
