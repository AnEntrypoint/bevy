pub mod body;
pub mod bridge;
pub mod chart;
pub mod figure;
pub mod ground;
pub mod lying;
pub mod messages;
pub mod player;
pub mod session;
pub mod shapes;
pub mod tools;
pub mod wading;
pub mod wire;

use crate::globe::{GlobeBody, GlobeWorld};
use crate::pipeline_budget::AppReady;
use crate::planet_bodies::BodiesPost;
use crate::planet_lod::collider::NearBody;
use crate::planet_lod::origin::{FloatingOrigin, OriginRelative, rebase_system};
use crate::planet_lod::stream::LeafSelection;
use crate::planet_lod::yield_slice::{background, sliced};
use crate::planet_poses::COAST;
use crate::planet_shore::{ShoreObstacle, ShoreObstacles, ShoreTouch};
use crate::planet_sky::sky::SkyPlanet;
use crate::planet_soft::SoftScene;
use crate::planet_veg::gpu::draw::FrozenAnimation;
use crate::planet_veg::trees_render::TreeRenderData;
use crate::planet_water::world_clock::{WorldClockNow, WorldClockPlugin};
use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, RigidBody};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::message::Messages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::DVec3;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures::check_ready};
use bevy::winit::WinitSettings;
use body::{BONES, LEVELS, Look};
use bridge::Controls;
use chart::{Chart, Fine};
use figure::{Cloth, Gait, Joint, LIMBS};
use ground::PlanetGround;
use jayzee_world::bodies::{self, Walked};
use jayzee_world::clock::{TICK_MS, WorldClock};
use jayzee_world::event::Act;
use jayzee_world::fire::Emitter;
use jayzee_world::flood;
use jayzee_world::material;
use jayzee_world::place::{Ground, Place, Shapes, Spot};
use jayzee_world::sand::OFF_FACE_MM;
use jayzee_world::state::{LivingWorld, Part};
use jayzee_world::weather::Front;
use jayzee_world::{sea, tide, walk};
use messages::{BodyChanged, FrontChanged, Happened, SandChanged, ShownTick};
use player::{Follow, Steer, Stride};
use session::{Ghost, Need, News, Role, Session, Stand};
use shapes::{Breeze, Mould, PlanetShapes, Planter, Plot, rock_moulds};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use tools::{Aim, Hand, Tool};
use wading::{Footing, Wader};

const OUT_OF_THE_WATER: f32 = 0.004;
const HELD_NEARER: f32 = 0.4;
const AROUND_MM: i32 = 20_000;
const AHEAD_MM: i32 = 48_000;
const PUBLISH_MS: f64 = 500.0;
const SURROUNDINGS_MM: i32 = 40_000;
const LOOSE_NAMES: [&str; bodies::KINDS.len()] = ["barrel", "log", "crate", "coconut", "buoy"];
const CARD_MS: f64 = 5_000.0;
const FOV_RAD: f32 = 1.13;
const FAR_RADII: f32 = 4.0;
const SPAWN_LOW_MM: i32 = 1_300;
const SPAWN_HIGH_MM: i32 = 6_000;
const SPAWN_RINGS: i32 = 120;
const SPAWN_RING_MM: f64 = 15_000.0;
const SPAWN_HEADINGS: i32 = 16;
const BESIDE_TURNS: u32 = 8;
const MIDDLE_M: f32 = 0.925;
const REHEARSAL_MS: f64 = 4_000.0;
const REHEARSAL_SCALE: f32 = 1e-4;
const MISS_SAY_MS: f64 = 4_000.0;
const MOST_LIFT_M: f64 = 30.0;
const SHORE_MM: i32 = 44_000;
const SHORE_HIGH_MM: i32 = 6_000;
const SHORE_LOW_MM: i32 = -12_000;
const SHORE_MS: f64 = 200.0;
const TRUNK_LEAST_M: f64 = 0.06;
const OBSTACLE_TOP_M: f64 = 4.0;
const WALKER_GRAIN_MM: i32 = 250;
const WALKER_OBSTACLE: (f32, f32) = (0.24, 1.75);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanetLivingPlugin {
    pub role: Role,
    pub name: String,
    pub seed: u64,
    pub lists_surroundings: bool,
    pub lifted_mm: u32,
}

impl PlanetLivingPlugin {
    pub fn asked(query: impl Fn(&str) -> Option<String>) -> Option<PlanetLivingPlugin> {
        let room = query("room").filter(|room| !room.is_empty());
        let role = match (&room, query("role").as_deref()) {
            (Some(_), Some("host")) => Role::Host,
            (Some(_), _) => Role::Guest,
            (None, _) => Role::Alone,
        };
        let playing = room.is_some() || query("play").as_deref() == Some("1");
        let seed = query("seed").and_then(|seed| seed.parse().ok()).unwrap_or(1337);
        playing.then(|| PlanetLivingPlugin { role, name: query("name").unwrap_or_else(|| "walker".into()), seed, lists_surroundings: query("near").as_deref() == Some("1"), lifted_mm: query("lift").and_then(|metres| metres.parse::<f64>().ok()).map_or(0, |metres| (metres.clamp(0.0, MOST_LIFT_M) * 1000.0) as u32) })
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LivingSet {
    Drive,
    Place,
}

struct Other {
    follow: Follow,
    name: String,
    gait: Gait,
    works: u8,
    worked_ms: Option<f64>,
    figure: Option<Entity>,
    drawn: Option<Drawn>,
    wader: Wader,
    look: Look,
}

#[derive(Clone, Copy, Debug)]
struct Drawn {
    at: Fine,
    grounded: bool,
}

#[derive(Resource)]
pub struct Living {
    session: Session,
    chart: Chart,
    ground: PlanetGround,
    shapes: PlanetShapes,
    planter: Planter,
    stride: Stride,
    walking: bool,
    hand: Hand,
    own_gait: Gait,
    own_wader: Wader,
    others: BTreeMap<u32, Other>,
    aim: Option<Aim>,
    strikes: u32,
    front: Option<Front>,
    drawn_front: Option<Front>,
    refusals: u32,
    said_ms: f64,
    seed: u64,
    published_ms: f64,
}

impl Living {
    pub fn world(&self) -> &LivingWorld {
        self.session.world()
    }

    pub fn chart(&self) -> &Chart {
        &self.chart
    }

    pub fn ground(&self) -> &PlanetGround {
        &self.ground
    }

    pub fn shapes(&self) -> &PlanetShapes {
        &self.shapes
    }

    pub fn ghosts(&self) -> &[Ghost] {
        self.session.ghosts()
    }

    pub fn walker(&self) -> &walk::Walker {
        self.stride.walker()
    }

    pub fn aim(&self) -> Option<&Aim> {
        self.aim.as_ref()
    }

    pub fn emitters(&self, tick: u64, out: &mut Vec<Emitter>) {
        messages::emitters(self.world(), &self.shapes, tick, out);
    }

    pub fn request(&mut self, act: Act, now_ms: f64) -> Option<u32> {
        self.session.act(act, now_ms)
    }
}

fn inland(ground: &dyn Ground, at: Place) -> f64 {
    let half = 4_000;
    let rise = |du: i32, dv: i32| f64::from(ground.height_mm(at.moved(du, dv)).max(-1_000_000)) - f64::from(ground.height_mm(at.moved(-du, -dv)).max(-1_000_000));
    let (east, north) = (rise(half, 0), rise(0, half));
    libm::atan2(east, north)
}

pub fn landing(chart: &Chart, ground: &dyn Ground, near: DVec3) -> Spot {
    let middle = chart.locate(near);
    let mut best: Option<Spot> = None;
    for ring in 0..SPAWN_RINGS {
        for heading in 0..if ring == 0 { 1 } else { SPAWN_HEADINGS } {
            let turn = f64::from(heading) * std::f64::consts::TAU / f64::from(SPAWN_HEADINGS);
            let reach = f64::from(ring) * SPAWN_RING_MM;
            let place = middle.moved(libm::cos(turn) * reach, libm::sin(turn) * reach).spot().place;
            let height_mm = ground.height_mm(place);
            if height_mm == OFF_FACE_MM {
                continue;
            }
            let spot = Spot { place, height_mm };
            if (SPAWN_LOW_MM..=SPAWN_HIGH_MM).contains(&height_mm) {
                return spot;
            }
            if best.is_none_or(|best| height_mm > best.height_mm) {
                best = Some(spot);
            }
        }
    }
    best.unwrap_or(middle.spot())
}

fn beside(ground: &dyn Ground, spot: Spot, who: u32) -> Spot {
    let reach = 1_200.0 + f64::from(who % 5) * 500.0;
    (0..BESIDE_TURNS)
        .map(|step| {
            let turn = f64::from(who % 4096) * 2.399 + f64::from(step) * std::f64::consts::TAU / f64::from(BESIDE_TURNS);
            let place = spot.place.moved((libm::cos(turn) * reach) as i32, (libm::sin(turn) * reach) as i32);
            Spot { place, height_mm: ground.height_mm(place) }
        })
        .find(|near| (SPAWN_LOW_MM..=SPAWN_HIGH_MM).contains(&near.height_mm))
        .unwrap_or(spot)
}

impl FromWorld for Living {
    fn from_world(world: &mut World) -> Living {
        let asked = world.resource::<Asked>().0.clone();
        let globe = world.resource::<GlobeWorld>();
        let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let ground = PlanetGround::new(globe.planet.clone(), chart);
        let life = bridge::wall_seconds() as u32;
        let spot = beside(&ground, landing(&chart, &ground, COAST.position), life);
        let yaw = inland(&ground, spot.place);
        Living {
            session: Session::new(asked.role, asked.seed, life, &asked.name),
            chart,
            shapes: PlanetShapes::new(chart),
            planter: Planter::new(globe.veg_stream_plugin().source),
            stride: Stride::new(spot, yaw),
            ground,
            walking: false,
            hand: Hand::default(),
            own_gait: Gait::default(),
            own_wader: Wader::default(),
            others: BTreeMap::new(),
            aim: None,
            strikes: 0,
            front: None,
            drawn_front: None,
            refusals: 0,
            said_ms: f64::NEG_INFINITY,
            seed: asked.seed,
            published_ms: f64::NEG_INFINITY,
        }
    }
}

#[derive(Resource, Clone)]
struct Asked(PlanetLivingPlugin);

#[derive(Component)]
struct HeldByPlayer;

#[derive(Component)]
struct FigureLimb {
    owner: u32,
    joint: Joint,
}

#[derive(Component)]
struct FigureCloth {
    owner: u32,
    cloth: usize,
}

#[derive(Component)]
struct InHand(Tool);

#[derive(Component)]
pub struct Flaming;

#[derive(Resource, Default)]
pub struct Solids(pub Vec<(bodies::Kind, bodies::Motion)>);

#[derive(Resource, Default)]
struct Wardrobe {
    limbs: Vec<Handle<Mesh>>,
    body: Vec<(Cloth, [Handle<Mesh>; LEVELS])>,
    bind: Handle<SkinnedMeshInverseBindposes>,
    cloths: HashMap<(Cloth, usize), Handle<StandardMaterial>>,
}

impl Wardrobe {
    fn cloth(&mut self, materials: &mut Assets<StandardMaterial>, cloth: Cloth, who: u32) -> Handle<StandardMaterial> {
        let dye = figure::dye(cloth, who);
        self.cloths.entry((cloth, dye)).or_insert_with(|| materials.add(figure::material(cloth, dye))).clone()
    }
}

impl Plugin for PlanetLivingPlugin {
    fn build(&self, app: &mut App) {
        WorldClockPlugin::ensure(app);
        if self.role != Role::Alone {
            app.insert_resource(WinitSettings::continuous());
        }
        app.insert_resource(Asked(self.clone()))
            .init_resource::<Living>()
            .init_resource::<Controls>()
            .init_resource::<Wardrobe>()
            .init_resource::<ShownTick>()
            .init_resource::<Solids>()
            .add_message::<Happened>()
            .add_message::<SandChanged>()
            .add_message::<BodyChanged>()
            .add_message::<FrontChanged>()
            .configure_sets(Update, (LivingSet::Drive.before(rebase_system).before(LeafSelection), LivingSet::Place.after(rebase_system).after(LivingSet::Drive)))
            .add_systems(PostStartup, dress_hand)
            .add_systems(Update, (cast_shapes, bridge::read_controls, drive, use_tool, tell_changes, stand_in_the_sea, aim_camera, hold_body).chain().in_set(LivingSet::Drive))
            .add_systems(Update, rehearse.run_if(in_company))
            .add_systems(Update, (centre_sky, dress_others, pose_others, fit_others, wade, pose_hand, publish).chain().in_set(LivingSet::Place));
    }
}

fn now_ms(time: &Time<Real>) -> f64 {
    time.elapsed_secs_f64() * 1000.0
}

fn cast_shapes(living: Res<Living>, trees: Option<Res<TreeRenderData>>, mut rocks: Local<Option<Task<Vec<Mould>>>>) {
    if living.shapes.moulded() {
        return;
    }
    let task = rocks.get_or_insert_with(|| AsyncComputeTaskPool::get().spawn(background(sliced(rock_moulds()))));
    let Some(trees) = trees else { return };
    if let Some(moulds) = check_ready(task) {
        *rocks = None;
        living.shapes.cast_from(&trees.assets, moulds);
    }
}

fn drive(
    time: Res<Time<Real>>,
    controls: Res<Controls>,
    frozen: Option<Res<FrozenAnimation>>,
    mut living: ResMut<Living>,
    mut clock: ResMut<WorldClockNow>,
    mut shown: ResMut<ShownTick>,
    mut happened: MessageWriter<Happened>,
    solids: Res<Solids>,
    bodies_post: Option<ResMut<BodiesPost>>,
    mut carded_ms: Local<f64>,
) {
    let mut post = bodies_post.map(|post| &mut post.into_inner().0);
    let (now, delta_ms) = (now_ms(&time), time.delta_secs_f64() * 1000.0);
    let living = &mut *living;
    for (peer, mail) in bridge::mail() {
        living.session.receive(peer, mail, now);
    }

    let spot = living.stride.spot();
    let mut wanted: Vec<Plot> = living.shapes.plots_of(Need::Around(spot.place, AROUND_MM));
    for need in living.session.needs() {
        wanted.extend(living.shapes.plots_of(need));
    }
    wanted.extend(living.shapes.plots_of(Need::Around(spot.place, AHEAD_MM)));
    for need in living.session.needs_later() {
        wanted.extend(living.shapes.plots_of(need));
    }
    let mut known = BTreeSet::new();
    wanted.retain(|plot| known.insert(*plot));
    living.planter.tend(&living.shapes, &wanted);

    let events = living.session.update(now, &living.ground, &living.shapes);
    happened.write_batch(events.into_iter().map(|(tick, happening)| Happened { tick, happening }));
    *shown = shown.advanced(delta_ms / TICK_MS, living.world().clock.tick);

    if let Some(room_ms) = living.session.room_ms(now) {
        let ticks = room_ms / TICK_MS;
        if frozen.is_none() {
            let world = living.session.world();
            let drawn = WorldClock { seed: world.clock.seed, tick: ticks as u64 };
            let front = messages::drawn_front(living.drawn_front, world.front, drawn);
            living.drawn_front = living.session.joined().then_some(front);
            clock.set_if_neq(WorldClockNow { clock: drawn, fraction: ticks.fract(), front });
        }
        for news in living.session.news() {
            match news {
                News::Moved(peer, pose) => {
                    let name = living.session.name_of(peer).to_owned();
                    let other = living.others.entry(peer).or_insert_with(|| Other { follow: Follow::default(), name, gait: Gait::default(), works: pose.works, worked_ms: None, figure: None, drawn: None, wader: Wader::default(), look: Look::default() });
                    other.follow.hear(pose, room_ms);
                    if let Some(post) = post.as_deref_mut() {
                        post.walked.push(Walked { peer, room_ms: pose.room_ms, spot: pose.spot });
                    }
                }
                News::Named(peer, name) => {
                    if let Some(other) = living.others.get_mut(&peer) {
                        other.name = name;
                    }
                }
                News::Left(peer) => {
                    if let Some(post) = post.as_deref_mut() {
                        post.closed.push(peer);
                    }
                }
                News::Joined(peer) => {
                    if let Some(post) = post.as_deref_mut() {
                        post.opened.push(peer);
                    }
                }
                News::Bodies(bytes) => {
                    if let Some(post) = post.as_deref_mut() {
                        post.arrived.push(bytes);
                    }
                }
            }
        }
        let hand = living.hand;
        if let Some(pose) = living.stride.pose_due(now, room_ms, hand.tool.index(), hand.works) {
            living.session.tell_pose(&pose);
        }
    }
    if now - *carded_ms > CARD_MS {
        *carded_ms = now;
        living.session.tell_card();
    }
    if let Some(post) = post {
        if living.session.role() == Role::Host {
            post.epoch = living.session.epoch();
        }
        for parcel in post.leaving.drain(..) {
            living.session.post_bodies(parcel.to, parcel.reliable, parcel.bytes);
        }
    }
    for parcel in living.session.outgoing(now) {
        bridge::send(&parcel);
    }

    living.stride.look(controls.look_right, controls.look_up);
    let is_clear = lying::may_walk(living.session.world(), &living.shapes, spot.place);
    living.walking |= is_clear;
    if is_clear {
        let steer = Steer { right: controls.right, ahead: controls.ahead, jump: controls.jump };
        living.stride.advance(delta_ms, steer, &living.chart, living.session.world(), &living.ground, &living.shapes, &solids.0);
    }
    let speed = living.stride.walker().velocity;
    let level = libm::hypot(f64::from(speed[0]), f64::from(speed[2])) / 1000.0;
    living.own_gait.phase = (living.own_gait.phase + (level * delta_ms / 1000.0 * 4.3) as f32).rem_euclid(std::f32::consts::TAU);
    living.own_gait.stride += ((level / 2.6).min(1.0) as f32 - living.own_gait.stride) * (1.0 - (-delta_ms as f32 / 110.0).exp());
}

fn use_tool(time: Res<Time<Real>>, controls: Res<Controls>, soft: Option<Res<SoftScene>>, clock: Res<WorldClockNow>, frozen: Option<Res<FrozenAnimation>>, mut living: ResMut<Living>, mut told: Local<Option<Tool>>) {
    let now = now_ms(&time);
    let living = &mut *living;
    living.hand.tool = Tool::of(controls.tool);
    let tool = living.hand.tool;
    if *told != Some(tool) {
        *told = Some(tool);
        bridge::hold(tool.index());
    }
    let eye = living.stride.eye();
    let gaze = living.chart.gaze(eye, living.stride.yaw, living.stride.pitch);
    living.aim = None;
    if living.session.refusals() != living.refusals {
        living.refusals = living.session.refusals();
        if let Some(why) = living.session.last_refusal() {
            bridge::say(why.reason());
        }
    }
    if !controls.using || !living.hand.swing(now) {
        return;
    }
    let breeze = Breeze { now: *clock, is_still: frozen.is_some() };
    let hard = tools::aim(&living.chart, living.session.world(), &living.ground, &living.shapes, &breeze, eye, gaze, tool.reach_m());
    let cloth = soft.and_then(|soft| soft.aim(&living.chart, living.chart.world(eye), gaze, tool.reach_m()));
    living.aim = tools::nearer(&living.chart, eye, gaze, hard, cloth);
    let act = living.aim.as_ref().and_then(|aim| tool.act(aim, controls.heap));
    let Some(act) = act else {
        if now - living.said_ms > MISS_SAY_MS {
            living.said_ms = now;
            bridge::say(tool.miss());
        }
        return;
    };
    if living.session.act(act, now).is_none() {
        bridge::say(if living.session.joined() { "Too many actions are waiting for the host." } else { "Still joining the room." });
        return;
    }
    living.strikes = living.strikes.wrapping_add(1);
}

fn tell_changes(
    mut living: ResMut<Living>,
    mut sand: MessageWriter<SandChanged>,
    mut bodies: MessageWriter<BodyChanged>,
    mut fronts: MessageWriter<FrontChanged>,
    mut waiting: Local<BTreeSet<jayzee_world::place::BodyKey>>,
) {
    let (_, chunks, changed) = messages::sorted(living.session.changed());
    let moved: Vec<_> = chunks.into_iter().map(|chunk| SandChanged { chunk, has_moved_sand: messages::has_moved_sand(living.world(), chunk) }).collect();
    sand.write_batch(moved);
    waiting.extend(changed);
    waiting.retain(|body| match messages::body_changed(living.world(), &living.chart, &living.shapes, *body) {
        Some(change) => {
            bodies.write(change);
            false
        }
        None => !living.shapes.has(Need::Body(*body)),
    });
    let front = living.world().front;
    if living.front != Some(front) {
        living.front = Some(front);
        fronts.write(FrontChanged { front });
    }
}

fn obstacles(living: &Living, own: Spot) -> Vec<ShoreObstacle> {
    let by_the_sea = |spot: &Spot| (SHORE_LOW_MM..=SHORE_HIGH_MM).contains(&spot.height_mm);
    let world = living.world();
    let grown = living
        .shapes
        .standing(own.place, SHORE_MM)
        .into_iter()
        .filter(|standing| by_the_sea(&standing.root) && !world.has_fallen(standing.body))
        .map(|standing| ShoreObstacle { place: standing.root.place, radius_m: standing.radius_m.max(TRUNK_LEAST_M) as f32, top_m: standing.top_m.min(OBSTACLE_TOP_M) as f32 });
    let others = living.others.values().filter_map(|other| other.drawn).map(|drawn| drawn.at.spot());
    let walkers = std::iter::once(own).chain(others).filter(by_the_sea).map(|spot| {
        let grain = |mm: i32| (mm + WALKER_GRAIN_MM / 2).div_euclid(WALKER_GRAIN_MM) * WALKER_GRAIN_MM;
        let place = Place { u: grain(spot.place.u), v: grain(spot.place.v), ..spot.place };
        ShoreObstacle { place, radius_m: WALKER_OBSTACLE.0, top_m: WALKER_OBSTACLE.1 }
    });
    grown.chain(walkers).collect()
}

fn stand_in_the_sea(time: Res<Time<Real>>, living: Res<Living>, shore: Option<ResMut<ShoreObstacles>>, mut due_ms: Local<f64>) {
    let Some(mut shore) = shore else { return };
    let now = now_ms(&time);
    if now < *due_ms {
        return;
    }
    *due_ms = now + SHORE_MS;
    let standing = obstacles(&living, living.stride.spot());
    if *shore.standing() != standing {
        shore.set(standing);
    }
}

fn drawn_water_mm(living: &Living, now: &WorldClockNow, at: Place) -> Option<i32> {
    let floor = living.ground.height_mm(at);
    if floor != OFF_FACE_MM && floor < tide::level_mm(now.clock) {
        return Some(sea::height_mm(now.clock, now.front, at));
    }
    flood::water_mm(&living.world().sand, &living.ground, now.clock, at)
}

fn wade(time: Res<Time<Real>>, clock: Res<WorldClockNow>, mut living: ResMut<Living>, touches: Option<ResMut<Messages<ShoreTouch>>>) {
    let Some(mut touches) = touches else { return };
    let now = now_ms(&time);
    let living = &mut *living;
    let footing = |living: &Living, at: Fine, phase: f32, grounded: bool| {
        let spot = at.spot();
        let depth_mm = drawn_water_mm(living, &clock, spot.place).map_or(-1, |water| water - spot.height_mm);
        Footing { place: spot.place, world: living.chart.world(at), up: living.chart.tangents(at).up, depth_mm, phase, grounded }
    };
    let seen: &Living = living;
    let own = footing(seen, seen.stride.at(), seen.own_gait.phase, seen.stride.walker().grounded);
    let walkers: Vec<(u32, Footing)> = seen.others.iter().filter_map(|(peer, other)| other.drawn.map(|drawn| (*peer, footing(seen, drawn.at, other.gait.phase, drawn.grounded)))).collect();
    touches.write_batch(living.own_wader.step(now, &own));
    for (peer, footing) in walkers {
        if let Some(other) = living.others.get_mut(&peer) {
            touches.write_batch(other.wader.step(now, &footing));
        }
    }
}

fn aim_camera(asked: Res<Asked>, living: Res<Living>, globe: Res<GlobeWorld>, origin: Res<FloatingOrigin>, mut commands: Commands, mut cameras: Query<(Entity, &mut Transform, &mut Projection, &mut Tonemapping, Has<OriginRelative>), With<Camera3d>>) {
    let eye = living.stride.eye().raised(f64::from(asked.0.lifted_mm));
    let forward = living.chart.gaze(eye, living.stride.yaw, living.stride.pitch);
    let up = living.chart.tangents(eye).up;
    let place = Transform::from_translation(origin.to_local(living.chart.world(eye))).looking_to(forward.as_vec3(), up.as_vec3());
    for (camera, mut transform, mut projection, mut tonemapping, relative) in &mut cameras {
        if !relative {
            commands.entity(camera).insert(OriginRelative);
        }
        *transform = place;
        tonemapping.set_if_neq(Tonemapping::None);
        let far = globe.radius * FAR_RADII;
        if let Projection::Perspective(perspective) = projection.bypass_change_detection()
            && (perspective.far != far || perspective.fov != FOV_RAD)
        {
            (perspective.far, perspective.fov) = (far, FOV_RAD);
            projection.set_changed();
        }
    }
}

fn hold_body(living: Res<Living>, mut commands: Commands, mut bodies: Query<(Entity, &mut Position, &mut Transform, Has<HeldByPlayer>, Has<NearBody>), (With<GlobeBody>, Without<Camera3d>)>) {
    let at = living.chart.world(living.stride.at()).as_vec3();
    for (body, mut position, mut transform, held, near) in &mut bodies {
        if !held {
            commands.entity(body).insert((HeldByPlayer, RigidBody::Kinematic, LinearVelocity::ZERO, AngularVelocity::ZERO, Visibility::Hidden));
        }
        if near {
            commands.entity(body).remove::<NearBody>();
        }
        position.0 = at;
        transform.translation = at;
    }
}

fn centre_sky(living: Res<Living>, origin: Res<FloatingOrigin>, sky: Option<ResMut<SkyPlanet>>) {
    if let Some(mut sky) = sky {
        let centre = origin.to_local(living.chart.centre);
        let radius = sky.radius;
        sky.set_if_neq(SkyPlanet { centre, radius });
    }
}

fn dress_hand(mut commands: Commands, mut wardrobe: ResMut<Wardrobe>, mut meshes: ResMut<Assets<Mesh>>, mut binds: ResMut<Assets<SkinnedMeshInverseBindposes>>, asked: Res<Asked>, mut materials: ResMut<Assets<StandardMaterial>>) {
    wardrobe.limbs = LIMBS.iter().map(|limb| meshes.add(figure::limb_mesh(limb))).collect();
    if asked.0.role != Role::Alone {
        wardrobe.body = body::CLOTHS.iter().map(|cloth| (*cloth, std::array::from_fn(|level| meshes.add(body::mesh(*cloth, level))))).collect();
        wardrobe.bind = binds.add(body::bind());
    }
    for (index, limb) in LIMBS.iter().enumerate() {
        if let Joint::Held(tool) = limb.joint {
            let material = materials.add(StandardMaterial { specular_transmission: OUT_OF_THE_WATER, ..figure::material(limb.cloth, 0) });
            let mut held = commands.spawn((InHand(tool), Mesh3d(wardrobe.limbs[index].clone()), MeshMaterial3d(material), Transform::default(), Visibility::Hidden, NotShadowCaster, NotShadowReceiver, NoFrustumCulling));
            if tool == Tool::Light {
                held.insert(Flaming);
            }
        }
    }
}

fn dress_others(mut commands: Commands, mut living: ResMut<Living>, mut wardrobe: ResMut<Wardrobe>, mut materials: ResMut<Assets<StandardMaterial>>, time: Res<Time<Real>>) {
    let Some(room_ms) = living.session.room_ms(now_ms(&time)) else { return };
    living.others.retain(|_, other| {
        let stays = !other.follow.gone(room_ms);
        if let Some(figure) = other.figure.filter(|_| !stays) {
            commands.entity(figure).despawn();
        }
        stays
    });
    for (&owner, other) in &mut living.others {
        if other.figure.is_some() {
            continue;
        }
        let figure = commands.spawn((Transform::default(), Visibility::Hidden, Name::new("planet-walker"))).id();
        let joints: Vec<Entity> = BONES.iter().map(|joint| commands.spawn((FigureLimb { owner, joint: *joint }, Transform::default(), Visibility::Inherited, ChildOf(figure))).id()).collect();
        for (index, (cloth, levels)) in wardrobe.body.clone().into_iter().enumerate() {
            let material = wardrobe.cloth(&mut materials, cloth, owner);
            let skin = SkinnedMesh { inverse_bindposes: wardrobe.bind.clone(), joints: joints.clone() };
            commands.spawn((FigureCloth { owner, cloth: index }, Mesh3d(levels[0].clone()), MeshMaterial3d(material), skin, NoFrustumCulling, Transform::default(), Visibility::Inherited, ChildOf(figure)));
        }
        for (index, limb) in LIMBS.iter().enumerate() {
            let material = wardrobe.cloth(&mut materials, limb.cloth, 0);
            let mut held = commands.spawn((FigureLimb { owner, joint: limb.joint }, Mesh3d(wardrobe.limbs[index].clone()), MeshMaterial3d(material), Transform::default(), Visibility::Hidden, ChildOf(figure)));
            if limb.joint == Joint::Held(Tool::Light) {
                held.insert(Flaming);
            }
        }
        other.figure = Some(figure);
        other.look = Look::default();
    }
}

fn in_company(asked: Res<Asked>) -> bool {
    asked.0.role != Role::Alone
}

fn rehearse(
    mut commands: Commands,
    time: Res<Time<Real>>,
    ready: Option<Res<AppReady>>,
    mut wardrobe: ResMut<Wardrobe>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut stage: Local<Option<(Entity, f64)>>,
    mut is_over: Local<bool>,
) {
    if *is_over || !ready.is_some_and(|ready| ready.0) {
        return;
    }
    let now = now_ms(&time);
    if let Some((figure, since_ms)) = *stage {
        if now - since_ms > REHEARSAL_MS {
            commands.entity(figure).despawn();
            *is_over = true;
        }
        return;
    }
    let figure = commands.spawn((Transform::from_scale(Vec3::splat(REHEARSAL_SCALE)), Visibility::Visible)).id();
    let joints: Vec<Entity> = BONES.iter().map(|joint| commands.spawn((figure::pose(*joint, &Gait::default(), Tool::Dig).unwrap_or_default(), Visibility::Inherited, ChildOf(figure))).id()).collect();
    for (cloth, levels) in wardrobe.body.clone() {
        let material = wardrobe.cloth(&mut materials, cloth, 0);
        for mesh in levels {
            let skin = SkinnedMesh { inverse_bindposes: wardrobe.bind.clone(), joints: joints.clone() };
            commands.spawn((Mesh3d(mesh), MeshMaterial3d(material.clone()), skin, NoFrustumCulling, Transform::default(), Visibility::Inherited, ChildOf(figure)));
        }
    }
    for (index, limb) in LIMBS.iter().enumerate() {
        let material = wardrobe.cloth(&mut materials, limb.cloth, 0);
        commands.spawn((Mesh3d(wardrobe.limbs[index].clone()), MeshMaterial3d(material), NoFrustumCulling, Transform::default(), Visibility::Inherited, ChildOf(figure)));
    }
    *stage = Some((figure, now));
}

fn fit_others(
    mut commands: Commands,
    mut living: ResMut<Living>,
    wardrobe: Res<Wardrobe>,
    cameras: Query<(&Camera, &Projection, &Transform), With<Camera3d>>,
    figures: Query<&Transform, Without<Camera3d>>,
    mut cloths: Query<(Entity, &FigureCloth, &mut Mesh3d)>,
    held: Query<(Entity, &FigureLimb), (With<Mesh3d>, Without<FigureCloth>)>,
) {
    let Some((camera, Projection::Perspective(perspective), eye)) = cameras.iter().next() else { return };
    let Some(size) = camera.physical_viewport_size() else { return };
    let px_per_radian = size.y as f32 / (2.0 * (perspective.fov / 2.0).tan());
    let mut changed: BTreeMap<u32, Look> = BTreeMap::new();
    for (&owner, other) in &mut living.others {
        let Some(place) = other.figure.and_then(|figure| figures.get(figure).ok()) else { continue };
        let middle = place.translation + place.up() * MIDDLE_M;
        let look = other.look.seen_at(body::tall_px(middle.distance(eye.translation), px_per_radian));
        if look != other.look {
            other.look = look;
            changed.insert(owner, look);
        }
    }
    if changed.is_empty() {
        return;
    }
    let mut shade = |entity: Entity, look: &Look| {
        if look.casts_shadow {
            commands.entity(entity).remove::<NotShadowCaster>();
        } else {
            commands.entity(entity).insert(NotShadowCaster);
        }
    };
    for (entity, cloth, mut mesh) in &mut cloths {
        if let Some(look) = changed.get(&cloth.owner) {
            mesh.0 = wardrobe.body[cloth.cloth].1[look.level].clone();
            shade(entity, look);
        }
    }
    for (entity, limb) in &held {
        if let Some(look) = changed.get(&limb.owner) {
            shade(entity, look);
        }
    }
}

fn pose_others(
    time: Res<Time<Real>>,
    origin: Res<FloatingOrigin>,
    mut living: ResMut<Living>,
    mut figures: Query<(&mut Transform, &mut Visibility), Without<FigureLimb>>,
    mut limbs: Query<(&FigureLimb, &mut Transform, &mut Visibility)>,
) {
    let now = now_ms(&time);
    let delta_s = time.delta_secs().min(0.1);
    let living = &mut *living;
    let Some(room_ms) = living.session.room_ms(now) else { return };
    let mut poses: BTreeMap<u32, (Gait, Tool)> = BTreeMap::new();
    for (&owner, other) in &mut living.others {
        let seen = other.follow.show(room_ms);
        other.drawn = seen.filter(|seen| seen.presence > 0.0).map(|seen| Drawn { at: seen.at, grounded: seen.grounded });
        let (Some(figure), Some(seen)) = (other.figure, seen) else { continue };
        let Ok((mut transform, mut visibility)) = figures.get_mut(figure) else { continue };
        visibility.set_if_neq(if seen.presence > 0.0 { Visibility::Visible } else { Visibility::Hidden });
        let spot = seen.at.spot();
        let water = flood::surface_mm(living.session.world(), &living.ground, spot.place);
        let afloat = !seen.grounded && water.is_some_and(|level| level - spot.height_mm > walk::FLOAT_MM / 2);
        if seen.works != other.works {
            other.works = seen.works;
            other.worked_ms = Some(now);
        }
        other.gait.moved(&seen, delta_s, afloat);
        other.gait.work = other.worked_ms.map(|since| ((now - since) / tools::SWING_MS) as f32).filter(|share| *share < 1.0);
        let (forward, up) = (living.chart.gaze(seen.at, seen.yaw, 0.0), living.chart.tangents(seen.at).up);
        *transform = Transform::from_translation(origin.to_local(living.chart.world(seen.at))).looking_to(forward.as_vec3(), up.as_vec3()).with_scale(Vec3::splat(seen.presence as f32));
        poses.insert(owner, (other.gait, Tool::of(usize::from(seen.tool))));
    }
    for (limb, mut transform, mut visibility) in &mut limbs {
        let Some((gait, tool)) = poses.get(&limb.owner) else { continue };
        let posed = figure::pose(limb.joint, gait, *tool);
        visibility.set_if_neq(if posed.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(posed) = posed {
            *transform = posed;
        }
    }
}

fn pose_hand(time: Res<Time<Real>>, living: Res<Living>, cameras: Query<&Transform, (With<Camera3d>, Without<InHand>)>, mut tools: Query<(&InHand, &mut Transform, &mut Visibility)>) {
    let Some(camera) = cameras.iter().next() else { return };
    let work = living.hand.progress(now_ms(&time)).map(|share| share as f32);
    let nearer = if living.hand.tool == Tool::Light { 1.0 } else { HELD_NEARER };
    let held = *camera * Transform::from_scale(Vec3::splat(nearer)) * figure::in_hand(living.hand.tool, work, living.own_gait.stride, living.own_gait.phase);
    for (tool, mut transform, mut visibility) in &mut tools {
        let used = tool.0 == living.hand.tool;
        visibility.set_if_neq(if used { Visibility::Visible } else { Visibility::Hidden });
        if used {
            *transform = held;
        }
    }
}

fn surroundings(living: &Living, solids: &Solids, soft: Option<&SoftScene>) -> Vec<serde_json::Value> {
    let here = living.stride.spot();
    let mut seen: Vec<(f64, &str, Spot)> = Vec::new();
    let mut see = |name: &'static str, spot: Spot| {
        if spot.place.face == here.place.face {
            let away = libm::hypot(f64::from(spot.place.u - here.place.u), f64::from(spot.place.v - here.place.v));
            if away < f64::from(SURROUNDINGS_MM) {
                seen.push((away, name, spot));
            }
        }
    };
    for shape in living.shapes.near(here.place, SURROUNDINGS_MM).into_iter().filter_map(|body| living.shapes.shape(body)) {
        see(material::of(shape.material).name, shape.root);
    }
    for (kind, motion) in &solids.0 {
        see(LOOSE_NAMES[kind.index()], bodies::spot_of(motion.at));
    }
    for thing in soft.into_iter().flat_map(SoftScene::things) {
        see("soft", thing.root);
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    seen.into_iter().map(|(_, name, spot)| serde_json::json!([name, spot.place.u - here.place.u, spot.place.v - here.place.v, spot.height_mm - here.height_mm])).collect()
}

fn publish(time: Res<Time<Real>>, asked: Res<Asked>, solids: Res<Solids>, soft: Option<Res<SoftScene>>, mut living: ResMut<Living>, shown: Res<ShownTick>, clock: Res<WorldClockNow>) {
    let now = now_ms(&time);
    if now - living.published_ms < PUBLISH_MS {
        return;
    }
    living.published_ms = now;
    let lag_ms = living.session.lag_ms(now);
    let world = living.session.world();
    if living.session.joined() && world.clock.seed != living.seed {
        bridge::say(&format!("This room is on another planet. Open the page with seed={}.", world.clock.seed));
    }
    let parts: Vec<_> = world
        .chunk_hashes()
        .into_iter()
        .map(|(part, hash)| {
            let name = match part {
                Part::Clock => "clock".to_owned(),
                Part::Sand(key) => format!("sand:{}:{}:{}", key.face, key.i, key.j),
                Part::Body(key) => format!("body:{:x}", key.0),
            };
            serde_json::json!([name, format!("{hash:016x}")])
        })
        .collect();
    let players: Vec<_> = living.others.iter().map(|(peer, other)| serde_json::json!({ "peer": peer, "name": other.name, "delayMs": other.follow.lag_ms() })).collect();
    let spot = living.stride.spot();
    let wading_mm = drawn_water_mm(&living, &clock, spot.place).map(|water| water - spot.height_mm);
    let role = match living.session.role() {
        Role::Alone => "alone",
        Role::Host => "host",
        Role::Guest => "guest",
    };
    let state = serde_json::json!({
        "role": role,
        "joined": living.session.joined(),
        "host": living.session.kept_host().unwrap_or(0),
        "hostHere": living.session.host_is_here(),
        "rivalHost": living.session.rival_host().unwrap_or(0),
        "tick": world.clock.tick,
        "shownTick": shown.tick,
        "hash": format!("{:016x}", world.hash()),
        "parts": parts,
        "players": players,
        "lagMs": lag_ms,
        "repairs": living.session.repairs(),
        "refusals": living.session.refusals(),
        "refusedFor": living.session.last_refusal().map(|why| why.reason()),
        "ghosts": living.session.ghosts().len(),
        "broken": world.bodies().filter(|(body, _)| world.is_broken(*body)).count(),
        "burning": world.fires().count(),
        "alight": world.fires().filter(|(_, burn)| burn.burning() > 0).count(),
        "burntOut": world.bodies().filter(|(body, _)| world.is_burnt(*body)).count() - world.fires().count(),
        "dugChunks": world.sand.chunks().filter(|(key, _)| messages::has_moved_sand(world, **key)).count(),
        "front": { "from": world.front.from, "to": world.front.to, "since": world.front.since },
        "tideMm": tide::level_mm(world.clock),
        "ready": living.walking,
        "wadingMm": wading_mm,
        "strikes": living.strikes,
        "near": asked.0.lists_surroundings.then(|| surroundings(&living, &solids, soft.as_deref())),
        "self": { "face": spot.place.face, "u": spot.place.u, "v": spot.place.v, "heightMm": spot.height_mm, "grounded": living.stride.walker().grounded, "yaw": living.stride.yaw, "pitch": living.stride.pitch },
    });
    bridge::publish(&state.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(query: &'static str) -> Option<PlanetLivingPlugin> {
        PlanetLivingPlugin::asked(|name| query.split('&').find_map(|pair| pair.split_once('=').filter(|(key, _)| *key == name).map(|(_, value)| value.to_owned())))
    }

    #[test]
    fn the_plugin_is_asked_for_only_by_play_or_a_room() {
        assert_eq!(asked(""), None);
        assert_eq!(asked("play=0&seed=7&role=host"), None);
        assert_eq!(asked("play=1&seed=7").map(|plugin| (plugin.role, plugin.seed)), Some((Role::Alone, 7)));
        assert_eq!(asked("play=1").map(|plugin| plugin.lifted_mm), Some(0));
        assert_eq!(asked("play=1&lift=2.5").map(|plugin| plugin.lifted_mm), Some(2_500));
        assert_eq!(asked("play=1&lift=900").map(|plugin| plugin.lifted_mm), Some(30_000));
        assert_eq!(asked("room=reef").map(|plugin| plugin.role), Some(Role::Guest));
        assert_eq!(asked("room=reef&role=host").map(|plugin| plugin.role), Some(Role::Host));
    }

    #[test]
    fn a_player_lands_dry_near_the_coast_and_looks_up_the_beach() {
        let globe = GlobeWorld::default();
        let chart = Chart { centre: globe.center.as_dvec3(), radius_m: f64::from(globe.radius) };
        let ground = PlanetGround::new(globe.planet.clone(), chart);
        let spot = landing(&chart, &ground, COAST.position);
        assert!((SPAWN_LOW_MM..=SPAWN_HIGH_MM).contains(&spot.height_mm), "{spot:?}");
        let yaw = inland(&ground, spot.place);
        let ahead = spot.place.moved((libm::sin(yaw) * 4_000.0) as i32, (libm::cos(yaw) * 4_000.0) as i32);
        let behind = spot.place.moved((-libm::sin(yaw) * 4_000.0) as i32, (-libm::cos(yaw) * 4_000.0) as i32);
        assert!(ground.height_mm(ahead) >= ground.height_mm(behind));
        for who in 0..40 {
            assert!((SPAWN_LOW_MM..=SPAWN_HIGH_MM).contains(&beside(&ground, spot, who).height_mm));
        }
    }
}
