use std::sync::atomic::{AtomicBool, Ordering};

use bevy::app::MainScheduleOrder;
use bevy::camera::visibility::VisibilitySystems;
use bevy::core_pipeline::fullscreen_material::WRITE_OUTPUT_DIRECTLY;
use bevy::ecs::schedule::ScheduleLabel;
use bevy::prelude::*;
use bevy_jayzee::shell::lobby::Lobby;
use bevy_jayzee::shell::map_frame::MapFrame;
use bevy_jayzee::shell::plugin::AppState;
use bevy_jayzee::shell::seam::EngineHandle;
use jayzee_planet::globe::{GlobeFocus, align_lights_with_focus, equip_camera};
use jayzee_planet::map_sky::{self, ShownClock};
use jayzee_planet::pipeline_budget::{GAME_SHADER_KEYS, PipelineBudgetPlugin, warm_after_hold};
use jayzee_planet::planet_lod::atlas::{AtlasEnabled, InstanceTable};
use jayzee_planet::planet_lod::origin::{FloatingOrigin, PinnedOrigin, StreamHold};
use jayzee_planet::planet_lod::stream::{LeafSelection, PlanetLodStats};
use jayzee_planet::planet_lod::yield_slice;
use jayzee_planet::planet_scene::{add_planet, unsettled};
use jayzee_planet::planet_shore::{ShorePlugin, ShoreState, ShoreTier};
use jayzee_planet::planet_sky::air;
use jayzee_planet::planet_sky::light::TimeOfDayClock;
use jayzee_planet::planet_sky::loose::{SkyLightGain, WHOLE_SKY_LIGHT};
use jayzee_planet::planet_sky::sky::SkyPlanet;
use jayzee_planet::planet_veg::stream::VegStreamStats;
use jayzee_planet::planet_water::world_clock::{WorldClockNow, WorldClockSet};
use jayzee_planet::{frame_clock, map_place};
use wasm_bindgen::prelude::wasm_bindgen;

use crate::page_state;
use crate::scene::{GroundPaint, Library, Placed, SceneItem, SceneSet, Skirt};

const SPAWN_BUDGET_MS: f64 = 2.0;
const PUMP_FLOOR_MS: f64 = 1.0;
const FIRST_VIEW_PUMP_FLOOR_MS: f64 = 3.0;
const PLAYABLE_FRAMES: u32 = 30;
const PUBLISH_FRAMES: u32 = 30;
const UNWATCHED_PUBLISH_FRAMES: u32 = 120;

static PLAYABLE: AtomicBool = AtomicBool::new(false);
static RELEASED: AtomicBool = AtomicBool::new(false);

#[wasm_bindgen]
pub fn planet_playable() -> bool {
    PLAYABLE.load(Ordering::Relaxed)
}

#[wasm_bindgen]
pub fn release_planet() {
    RELEASED.store(true, Ordering::Relaxed);
}

#[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct PumpFrame;

#[derive(Resource)]
struct MapSide([f32; 2]);

#[derive(Component)]
struct MapRoot;

#[derive(Component)]
struct Bank;

pub struct EnvironmentPlugin {
    map_side: [f32; 2],
}

fn asked_off() -> bool {
    let search = web_sys::window().and_then(|window| window.location().search().ok()).unwrap_or_default();
    web_sys::UrlSearchParams::new_with_str(&search).ok().and_then(|query| query.get("planet")).as_deref() == Some("0")
}

impl EnvironmentPlugin {
    pub fn around(cells: (usize, usize)) -> Option<EnvironmentPlugin> {
        let map_side = [cells.0 as f32, cells.1 as f32];
        let fits = map_side.iter().all(|side| f64::from(*side) == map_place::MAP_SIDE_M);
        (fits && !asked_off()).then_some(EnvironmentPlugin { map_side })
    }
}

impl Plugin for EnvironmentPlugin {
    fn build(&self, app: &mut App) {
        air::enable();
        WRITE_OUTPUT_DIRECTLY.store(false, Ordering::Relaxed);
        frame_clock::set_budget_ms(SPAWN_BUDGET_MS);
        yield_slice::configure_pump(false, PUMP_FLOOR_MS, false);
        yield_slice::set_first_view_floor(FIRST_VIEW_PUMP_FLOOR_MS);
        app.world_mut().resource_mut::<MainScheduleOrder>().insert_before(First, PumpFrame);
        app.add_systems(PumpFrame, yield_slice::pump_frame_begin);

        let globe = map_place::globe();
        let origin = FloatingOrigin { position: map_place::origin(&globe) };
        let frame = MapFrame::new(map_place::map_to_origin(self.map_side));
        app.insert_resource(AtlasEnabled(true))
            .init_resource::<InstanceTable>()
            .insert_resource(StreamHold)
            .insert_resource(PinnedOrigin)
            .insert_resource(origin)
            .insert_resource(globe.clone())
            .insert_resource(GlobeFocus(origin.position.as_vec3()))
            .insert_resource(TimeOfDayClock { fraction: map_sky::light_fraction(0.0), paused: true, ..default() })
            .insert_resource(SkyLightGain(WHOLE_SKY_LIGHT))
            .insert_resource(frame)
            .insert_resource(MapSide(self.map_side))
            .add_plugins(PipelineBudgetPlugin { prewarm_keys: "" });
        warm_after_hold(app, GAME_SHADER_KEYS);
        app.world_mut().spawn((MapRoot, frame.transform(), Visibility::default()));

        add_planet(app, &globe);
        let water = globe.water_plugin();
        app.add_plugins(ShorePlugin { planet: water.planet, centre: water.centre, radius: water.config.radius, tier: ShoreTier::Medium })
            .insert_resource(SkyPlanet { centre: origin.to_local(globe.center.as_dvec3()), radius: globe.radius })
            .configure_sets(Update, SceneSet.before(LeafSelection))
            .add_systems(PreUpdate, drive_sky.after(WorldClockSet))
            .add_systems(Update, (equip_camera, note_playable, release_hold.run_if(resource_exists::<StreamHold>).before(LeafSelection), open_the_land.after(SceneSet)))
            .add_systems(PostUpdate, stand_on_the_map.before(TransformSystems::Propagate).before(VisibilitySystems::VisibilityPropagate))
            .add_systems(PostUpdate, align_lights_with_focus.before(TransformSystems::Propagate))
            .add_systems(Last, publish_planet);
    }
}

fn drive_sky(time: Res<Time>, state: Res<State<AppState>>, engine: Res<EngineHandle>, lobby: Res<Lobby>, mut shown: Local<ShownClock>, mut now: ResMut<WorldClockNow>, mut day: ResMut<TimeOfDayClock>) {
    let game = lobby.pack().name();
    let (seed, ticks) = if *state.get() == AppState::Lobby {
        *shown = ShownClock::default();
        (map_sky::match_seed(game, &[]), 0.0)
    } else {
        (map_sky::match_seed(game, &lobby.assigned), shown.follow(u64::from(engine.0.tick_number()), time.delta_secs_f64()))
    };
    now.set_if_neq(map_sky::sky_at(seed, ticks));
    day.fraction = map_sky::light_fraction(ticks);
}

fn note_playable(state: Res<State<AppState>>, library: Res<Library>, mut drawn: Local<u32>) {
    if PLAYABLE.load(Ordering::Relaxed) || *state.get() == AppState::Lobby || !library.is_loaded() {
        return;
    }
    *drawn += 1;
    if *drawn >= PLAYABLE_FRAMES {
        PLAYABLE.store(true, Ordering::Relaxed);
    }
}

fn release_hold(mut commands: Commands) {
    if RELEASED.load(Ordering::Relaxed) {
        commands.remove_resource::<StreamHold>();
    }
}

fn open_the_land(mut commands: Commands, land: Res<PlanetLodStats>, side: Res<MapSide>, paint: Option<Res<GroundPaint>>, banks: Query<(), With<Bank>>, mut skirts: Query<&mut Visibility, With<Skirt>>, mut meshes: ResMut<Assets<Mesh>>) {
    if !land.first_view_done {
        return;
    }
    for mut skirt in &mut skirts {
        skirt.set_if_neq(Visibility::Hidden);
    }
    if let Some(paint) = paint.filter(|_| banks.is_empty()) {
        commands.spawn((SceneItem, Bank, Mesh3d(meshes.add(map_place::bank_mesh(side.0))), MeshMaterial3d(paint.material.clone()), Transform::default()));
    }
}

fn stand_on_the_map(mut commands: Commands, root: Single<Entity, With<MapRoot>>, loose: Query<Entity, (Added<SceneItem>, Without<ChildOf>, Without<Placed>)>) {
    for item in &loose {
        commands.entity(item).insert(ChildOf(*root));
    }
}

fn publish_planet(world: &World, mut frames: Local<u32>) {
    *frames += 1;
    if *frames % PUBLISH_FRAMES != 0 || (*frames % UNWATCHED_PUBLISH_FRAMES != 0 && !page_state::watched()) {
        return;
    }
    let Some(body) = web_sys::window().and_then(|window| window.document()).and_then(|document| document.body()) else { return };
    let _ = body.dataset().set("planetState", &planet_state(world));
}

fn planet_state(world: &World) -> String {
    let lod = world.resource::<PlanetLodStats>();
    let veg = world.resource::<VegStreamStats>();
    let now = world.resource::<WorldClockNow>();
    let land = serde_json::json!({
        "livePatches": lod.live_patches,
        "vertices": lod.vertices,
        "triangles": lod.triangles,
        "tasksInFlight": lod.tasks_in_flight,
        "waitingOnClimate": lod.waiting_on_climate,
        "highestLevel": lod.highest_level,
        "stage": lod.stage,
        "atlasPeak": lod.atlas_peak,
        "atlasRefused": lod.atlas_refused,
        "selected": lod.selected,
        "unready": lod.unready,
        "built": lod.built,
        "firstViewDone": lod.first_view_done,
        "visibleLeaves": lod.visible_leaves,
        "holes": lod.holes,
        "overlaps": lod.overlaps,
        "drawnPatches": lod.drawn_patches,
        "nearDeficit": lod.near_deficit,
        "nearExpected": lod.near_expected,
        "nearDrawn": lod.near_drawn,
        "nearStalled": lod.near_stalled,
        "nearAhead": lod.near_ahead,
    });
    let plants = serde_json::json!({
        "residentChunks": veg.resident_chunks,
        "queuedChunks": veg.queued_chunks,
        "refusedChunks": veg.refused_chunks,
        "tasksInFlight": veg.tasks_in_flight,
    });
    let shore = world.get_resource::<ShoreState>().map(|shore| serde_json::json!({ "stage": shore.stage, "strength": shore.strength, "drawn": shore.drawn, "watched": shore.watched }));
    serde_json::json!({
        "lod": land,
        "veg": plants,
        "shore": shore,
        "held": world.contains_resource::<StreamHold>(),
        "sky": { "seed": now.clock.seed.to_string(), "tick": now.clock.tick },
        "unsettled": unsettled(world),
    })
    .to_string()
}
