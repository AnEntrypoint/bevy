#![allow(dead_code)]
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::app::{First, Last, MainScheduleOrder, PostUpdate, PreUpdate, Update};
use bevy::platform::time::Instant;

use bevy::asset::{AssetMetaCheck, AssetPlugin, LoadState, RecursiveDependencyLoadState};
use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
use bevy::render::renderer::RenderAdapterInfo;
use bevy::math::DVec3;
use bevy::prelude::*;
use bevy::render::settings::{RenderCreation, WgpuFeatures, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::diagnostic::{DiagnosticsStore, EntityCountDiagnosticsPlugin, FrameTimeDiagnosticsPlugin};
use bevy::window::{PrimaryWindow, WindowResolution};
use bevy::world_serialization::{WorldAsset, WorldAssetRoot};
use wasm_bindgen::prelude::*;
use crate::globe::GlobeWorld;
use crate::offscreen::Frame;
use crate::planet_lod::collider::NearBody;
use crate::planet_lod::stream::PlanetLodStats;
use crate::planet_poses::{CENSUS_ANCHOR, Pose, STRAIGHT_DOWN_DEG, TELEPORT_CLEARANCE_M};
use crate::planet_scene::{SETTLED_STREAK, unsettled};
use crate::planet_veg::stream::VegStreamStats;
use crate::planet_veg::trees_render::TreesWitness;
use crate::planet_veg::context::PlacementContext;
use crate::planet_veg::tree::{CHUNK_M, GRID, place_tree_chunk};

use jayzee_planet::{frame_clock, globe, offscreen, pipeline_budget, planet_bodies, planet_living, planet_lod, planet_material, planet_matter_view, planet_poses, planet_sand_view, planet_scene, planet_shore, planet_sky, planet_soft, planet_veg, startup_warmup};

#[path = "../../src/render_stats.rs"]
mod render_stats;
mod systrace;
use render_stats::{is_gpu_pass, RenderStatsPlugin, SharedFrameStats};
use bevy::render::diagnostic::RenderDiagnosticsPlugin;

#[derive(Component)]
struct OrbitCamera;

#[derive(Component)]
struct Spinner;

#[derive(Resource)]
struct ReadySent(bool);

#[derive(Resource)]
struct ModelRequest(Option<String>);

const BC7_CACHE: &str = "target/gltf-cache/";
const RGBA8_CACHE: &str = "target/gltf-cache-rgba8/";
const ETC2_CACHE: &str = "target/gltf-cache-etc2/";
const ASTC_CACHE: &str = "target/gltf-cache-astc/";

#[derive(Resource)]
struct ModelHandle(Handle<WorldAsset>);

#[derive(Resource, Default)]
struct ModelReported(bool);

#[derive(Resource)]
struct Still(bool);

#[derive(Resource)]
struct InspectorState {
    enabled: bool,
    last_update: f64,
    gpu_pass_timers: bool,
}

fn report_panics() {
    static REPORTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    std::panic::set_hook(Box::new(|info| {
        if !REPORTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            if let Some(window) = web_sys::window() {
                let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__bevyPanic"), &JsValue::from_str(&info.to_string()));
            }
        }
        console_error_panic_hook::hook(info);
    }));
}

#[wasm_bindgen]
pub fn worker_configure(seed: Option<u32>) {
    crate::planet_lod::offload::worker_configure(seed);
}

#[wasm_bindgen]
pub fn worker_queue(words: Vec<u32>) {
    crate::planet_lod::offload::worker_queue(&words);
}

#[wasm_bindgen]
pub fn worker_run_next() -> bool {
    crate::planet_lod::offload::worker_run_next()
}

#[wasm_bindgen]
pub fn worker_take_results() -> Vec<u8> {
    crate::planet_lod::offload::worker_take_results()
}

#[wasm_bindgen]
pub fn worker_ready(index: usize) {
    crate::planet_lod::offload::worker_ready(index);
}

#[wasm_bindgen]
pub fn worker_lost(index: usize) {
    crate::planet_lod::offload::worker_lost(index);
}

#[wasm_bindgen]
pub fn take_worker_jobs(index: usize) -> Vec<u32> {
    crate::planet_lod::offload::take_worker_jobs(index)
}

#[wasm_bindgen]
pub fn accept_worker_results(packed: &[u8]) {
    crate::planet_lod::offload::accept_worker_results(packed);
}

#[wasm_bindgen]
pub fn lease_worker(weight: u32) -> Option<usize> {
    crate::planet_lod::offload::lease_worker(weight)
}

#[wasm_bindgen]
pub fn release_worker(index: usize, weight: u32) {
    crate::planet_lod::offload::release_worker(index, weight);
}

#[wasm_bindgen]
pub fn worker_job_counts() -> Vec<u32> {
    crate::planet_lod::offload::worker_job_counts()
}

#[wasm_bindgen]
pub fn worker_set_climate(res: u32, bytes: Vec<u8>) {
    crate::planet_lod::offload::worker_set_climate(res, bytes)
}

#[wasm_bindgen]
pub fn worker_terrain_layers(assets: Vec<u8>) -> Vec<u8> {
    crate::planet_lod::offload::worker_terrain_layers(assets)
}

#[wasm_bindgen]
pub fn worker_climate_face(seed: i32, face: u32, res: u32, max_level: u32) -> Vec<u8> {
    crate::planet_lod::offload::worker_climate_face(seed, face, res, max_level)
}

#[wasm_bindgen]
pub async fn start() {
    report_panics();
    let inspector_enabled = js_sys::Reflect::get(
        &web_sys::window().expect("window"),
        &JsValue::from_str("__BEVY_INSPECTOR_ENABLED"),
    )
    .ok()
    .and_then(|value| value.as_bool())
    .unwrap_or(false);
    let model = model_request();
    let planet = model.is_none();
    let clear_only = query_value("clearonly").as_deref() == Some("1");
    let pose = if planet { pose_request() } else { None };
    let asset_root = if model.is_some() { "/" } else { "assets" };
    let budget_ms = query_value("budget").and_then(|value| value.parse::<f64>().ok()).unwrap_or(DEFAULT_BUDGET_MS);
    crate::frame_clock::set_budget_ms(budget_ms);
    crate::planet_lod::yield_slice::configure_pump(query_value("pump").as_deref() == Some("0"), budget_ms, query_value("gate").as_deref() == Some("rest"));
    crate::planet_lod::atlas::COARSE_LEVELS_FIRST.store(query_value("atlasorder").as_deref() == Some("level"), std::sync::atomic::Ordering::Relaxed);
    crate::planet_veg::grass_render::GRASS_TRIM.store(query_value("grasstrim").as_deref() != Some("0"), std::sync::atomic::Ordering::Relaxed);
    crate::planet_veg::trees_render::TREE_SAMPLE_MODE.store(query_value("treesample").and_then(|value| value.parse::<u8>().ok()).unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    crate::planet_veg::gpu::draw::VEG_KIND_MASK.store(query_value("vegkinds").and_then(|value| value.parse::<u8>().ok()).unwrap_or(7), std::sync::atomic::Ordering::Relaxed);
    crate::planet_lod::yield_slice::record_build("start", "call");
    crate::systrace::ENABLED.store(cfg!(feature = "systrace") && query_value("systrace").as_deref() == Some("1"), std::sync::atomic::Ordering::Relaxed);
    crate::systrace::install();
    next_frame().await;
    if halted_at("start") {
        return;
    }
    let mut app = App::new();
    if halted_at("app") {
        std::mem::forget(app);
        return;
    }
    call_static_constructors();
    if halted_at("ctors") {
        std::mem::forget(app);
        return;
    }
    register_derived_types_sliced(&app, if model.is_some() { 1.0 } else { 0.0 }).await;
    if halted_at("registered") {
        std::mem::forget(app);
        return;
    }
    app.add_plugins(crate::planet_lod::yield_slice::BuildMark("beforeDefaultPlugins"));
    install_pump_frame(&mut app);
    let inspector_at_boot = inspector_enabled || query_value("inspector").is_some();
    if inspector_at_boot {
        install_schedule_markers(&mut app);
    }
    app.insert_resource(crate::planet_lod::atlas::AtlasEnabled(atlas_flag_on())).insert_resource(VegBatchFlag(vegbatch_flag_on())).init_resource::<crate::planet_lod::atlas::InstanceTable>();
    publish_flags_at_start();
    let mut steps = default_plugin_steps(asset_root, planet);
    steps.push(Box::new(move |app: &mut App| {
        app.add_plugins((
            FrameTimeDiagnosticsPlugin::default(),
            EntityCountDiagnosticsPlugin::default(),
            RenderStatsPlugin,
        ))
        .insert_resource(ClearColor(Color::srgb(0.025, 0.04, 0.07)))
        .insert_resource(ReadySent(false))
        .add_plugins(pipeline_budget::PipelineBudgetPlugin { prewarm_keys: include_str!("../../crates/planet/src/planet_shader_keys.txt"), publish_misses: true, makers: None })
        .insert_resource(ModelRequest(model))
        .insert_resource(ModelReported(false))
        .insert_resource(Still(query_value("still").as_deref() == Some("1")))
        .insert_resource(crate::planet_sky::light::TimeOfDayClock {
            fraction: query_value("tod").and_then(|value| value.parse::<f64>().ok()).unwrap_or(crate::planet_sky::light::START_FRACTION),
            paused: query_value("still").as_deref() == Some("1"),
            ..default()
        })
        .insert_resource(InspectorState { enabled: inspector_enabled, last_update: 0.0, gpu_pass_timers: inspector_at_boot })
        .add_systems(Update, (spawn_model, orbit, spin, mark_ready, report_model, publish_diagnostics))
        .add_systems(First, crate::systrace::frame_mark);
        if query_value("recordshaders").as_deref() == Some("1") {
            app.sub_app_mut(bevy::render::RenderApp).insert_resource(pipeline_budget::RecordShaderKeys);
        }
        if inspector_at_boot {
            app.add_plugins(RenderDiagnosticsPlugin);
        }
        app.add_plugins(crate::planet_lod::yield_slice::BuildMark("afterDefaultPlugins"));
    }));
    if clear_only {
        steps.push(Box::new(|app: &mut App| {
            app.add_systems(Startup, spawn_clear_only);
            if query_value("clusters").as_deref() == Some("cpu") {
                app.add_systems(Startup, clear_only_cpu_clusters);
            }
        }));
    } else if planet {
        steps.extend(planet_steps(pose));
    } else {
        steps.push(Box::new(|app: &mut App| {
            app.add_systems(Startup, setup);
        }));
    }
    let _ = js_sys::Reflect::set(&js_sys::global(), &JsValue::from_str("__buildSteps"), &JsValue::from_f64(steps.len() as f64));
    let halt_step = query_value("haltstep").and_then(|value| value.parse::<usize>().ok());
    let halted_early = run_sliced(&mut app, steps, halt_step).await;
    if halted_early || halted_at("built") {
        let _ = js_sys::Reflect::set(&js_sys::global(), &JsValue::from_str("__floorReady"), &JsValue::TRUE);
        if query_value("dropapp").as_deref() == Some("1") {
            drop(app);
        } else {
            std::mem::forget(app);
        }
        return;
    }
    app.add_plugins(crate::planet_lod::yield_slice::BuildMark("beforeRun"));
    crate::startup_warmup::begin_stepping(&mut app, bevy::ecs::schedule::ScheduleLabel::intern(&Render));
    app.insert_resource(bevy::winit::WinitStartupWarmup(warmup_step)).insert_resource(bevy::winit::WinitUpdateGate { open: crate::planet_lod::yield_slice::frame_gate_open, finished: crate::planet_lod::yield_slice::frame_finished });
    app.run();
}

type BuildStep = Box<dyn FnOnce(&mut App)>;

fn halted_at(stage: &str) -> bool {
    let halted = query_value("haltat").as_deref() == Some(stage);
    if halted {
        let _ = js_sys::Reflect::set(&js_sys::global(), &JsValue::from_str("__floorReady"), &JsValue::TRUE);
    }
    halted
}

unsafe extern "C" {
    fn __wasm_call_ctors();
}

fn call_static_constructors() {
    unsafe {
        __wasm_call_ctors();
    }
}

async fn register_derived_types_sliced(app: &App, default_share: f64) {
    let derived = crate::startup_warmup::derived_registrations();
    let share = query_value("regshare").and_then(|value| value.parse::<f64>().ok()).unwrap_or(default_share).clamp(0.0, 1.0);
    let applied = (derived.len() as f64 * share).round() as usize;
    let registrations = &derived[..applied];
    if query_value("regdrop").as_deref() == Some("1") {
        let mut scratch = bevy::reflect::TypeRegistry::empty();
        for registration in registrations {
            registration(&mut scratch);
        }
        drop(scratch);
    } else {
        let mut pending = registrations.iter();
        loop {
            next_frame().await;
            if crate::startup_warmup::register_some(app, &mut pending, REGISTRATION_SLICE) {
                break;
            }
        }
    }
    let registry = app.world().resource::<AppTypeRegistry>().read().iter().count();
    let counts = format!("{{\"derived\":{},\"applied\":{applied},\"registry\":{registry}}}", derived.len());
    let _ = js_sys::Reflect::set(&js_sys::global(), &JsValue::from_str("__typeRegistrations"), &JsValue::from_str(&counts));
    next_frame().await;
}

const BUILD_SLICE_MS: f64 = 50.0;

const REGISTRATION_SLICE: std::time::Duration = std::time::Duration::from_millis(10);

async fn run_sliced(app: &mut App, steps: Vec<BuildStep>, halt_step: Option<usize>) -> bool {
    let mut slice_start = js_sys::Date::now();
    for (index, step) in steps.into_iter().enumerate() {
        if halt_step == Some(index) {
            return true;
        }
        step(app);
        if js_sys::Date::now() - slice_start >= BUILD_SLICE_MS {
            next_frame().await;
            slice_start = js_sys::Date::now();
        }
    }
    next_frame().await;
    false
}

async fn next_frame() {
    let promise = js_sys::Promise::new(&mut |resolve, _| {
        let _ = web_sys::window().expect("window").request_animation_frame(&resolve);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

fn warmup_step(app: &mut App) -> bool {
    if let Some(stage) = crate::startup_warmup::current_stage(app) {
        if query_value("haltwarm").as_deref() == Some(crate::startup_warmup::stage_name(stage)) {
            let _ = js_sys::Reflect::set(&js_sys::global(), &JsValue::from_str("__floorReady"), &JsValue::TRUE);
            return false;
        }
        crate::planet_lod::yield_slice::record_build(crate::startup_warmup::stage_name(stage), "warmup");
    }
    crate::startup_warmup::step(app)
}

fn default_plugin_steps(asset_root: &'static str, planet: bool) -> Vec<BuildStep> {
    let lean = planet && query_value("fullplugins").as_deref() != Some("1");
    let mut steps: Vec<BuildStep> = vec![
        Box::new(move |app: &mut App| {
            crate::planet_material::terrain::TERM_SKIP.store(skip_mask(query_value("skip").as_deref()), std::sync::atomic::Ordering::Relaxed);
            crate::planet_material::terrain::FLAT_SHADE.store(query_value("shade").as_deref() == Some("flat"), std::sync::atomic::Ordering::Relaxed);
            let frame_latency = query_value("latency").and_then(|value| value.parse::<u32>().ok()).and_then(std::num::NonZero::new);
            let defaults = DefaultPlugins
                    .set(bevy::log::LogPlugin { filter: format!("{},bevy_ecs=warn", bevy::log::DEFAULT_FILTER), ..default() })
                    .set(AssetPlugin { file_path: asset_root.to_string(), meta_check: AssetMetaCheck::Never, ..default() })
                    .set(WindowPlugin {
                        primary_window: Some(Window {
                            title: "bevy-jayzee WebGPU WASM".to_string(),
                            canvas: Some("#bevy-canvas".to_string()),
                            fit_canvas_to_parent: true,
                            resolution: WindowResolution::new(960, 540),
                            desired_maximum_frame_latency: frame_latency,
                            ..default()
                        }),
                        ..default()
                    })
                    .add_before::<AssetPlugin>(crate::planet_lod::yield_slice::BuildMark("beforeAssetPlugin"))
                    .disable::<bevy::app::PanicHandlerPlugin>()
                    .disable::<RenderPlugin>()
                    .disable::<bevy::image::ImagePlugin>()
                    .disable::<bevy::mesh::MeshPlugin>()
                    .disable::<bevy::camera::CameraPlugin>()
                    .disable::<bevy::light::LightPlugin>()
                    .disable::<bevy::core_pipeline::CorePipelinePlugin>()
                    .disable::<bevy::sprite::SpritePlugin>()
                    .disable::<bevy::sprite_render::SpriteRenderPlugin>()
                    .disable::<bevy::text::TextPlugin>()
                    .disable::<bevy::ui::UiPlugin>()
                    .disable::<bevy::ui_render::UiRenderPlugin>()
                    .disable::<bevy::gltf::GltfPlugin>()
                    .disable::<bevy::pbr::PbrPlugin>()
                    .disable::<bevy::state::app::StatesPlugin>();
            app.add_plugins(if lean { defaults.disable::<bevy::world_serialization::WorldSerializationPlugin>() } else { defaults });
        }),
        Box::new(|app: &mut App| {
            app.add_plugins((
                crate::planet_lod::yield_slice::BuildMark("beforeRenderPlugin"),
                RenderPlugin {
                    render_creation: device_request(query_value("disable-bc").as_deref() == Some("1"), query_value("disable-astc").as_deref() == Some("1")),
                    ..default()
                },
                crate::planet_lod::yield_slice::BuildMark("afterRenderPlugin"),
            ));
        }),
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::image::ImagePlugin::default());
        }),
        Box::new(|app: &mut App| {
            app.add_plugins((bevy::mesh::MeshPlugin, bevy::camera::CameraPlugin, bevy::light::LightPlugin));
        }),
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::core_pipeline::CorePipelinePlugin);
        }),
    ];
    if !planet {
        steps.extend(overlay_plugin_steps());
    }
    if !lean {
        steps.push(Box::new(|app: &mut App| {
            app.add_plugins(bevy::gltf::GltfPlugin::default());
        }));
    }
    steps.push(Box::new(move |app: &mut App| {
        app.add_plugins(bevy::pbr::PbrPlugin { add_default_deferred_lighting_plugin: false, optional_effects: !planet, ..default() });
    }));
    if !lean {
        steps.push(Box::new(|app: &mut App| {
            app.add_plugins(bevy::state::app::StatesPlugin);
        }));
    }
    steps
}

fn overlay_plugin_steps() -> [BuildStep; 5] {
    [
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::sprite::SpritePlugin);
        }),
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::sprite_render::SpriteRenderPlugin);
        }),
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::text::TextPlugin);
        }),
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::ui::UiPlugin::default());
        }),
        Box::new(|app: &mut App| {
            app.add_plugins(bevy::ui_render::UiRenderPlugin::default());
        }),
    ]
}

fn living_asked(pose: &Option<Pose>) -> Option<crate::planet_living::PlanetLivingPlugin> {
    crate::planet_living::PlanetLivingPlugin::asked(query_value).filter(|_| pose.is_none())
}

fn planet_steps(pose: Option<Pose>) -> Vec<BuildStep> {
    let living = living_asked(&pose);
    let mut steps: Vec<BuildStep> = vec![
        Box::new(|app: &mut App| {
            app.add_plugins(crate::planet_lod::yield_slice::BuildMark("beforePhysics"));
            app.add_plugins(
                crate::planet_lod::physics_gate::planet_physics_plugins()
                    .add_after::<avian3d::prelude::BvhBroadPhasePlugin>(crate::planet_lod::yield_slice::BuildMark("afterBvh"))
                    .add_after::<avian3d::prelude::ColliderBackendPlugin<avian3d::prelude::Collider>>(crate::planet_lod::yield_slice::BuildMark("afterColliderBackend")),
            );
        }),
        Box::new(move |app: &mut App| add_planet(app, pose)),
    ];
    if let Some(living) = living {
        steps.push(Box::new(move |app: &mut App| {
            pipeline_budget::warm_in_play(app, include_str!("../../crates/planet/src/planet_play_shader_keys.txt"));
            let bodies = crate::planet_bodies::PlanetBodiesPlugin::beside(&living);
            app.add_plugins(living);
            app.add_plugins(bodies);
        }));
        steps.push(Box::new(|app: &mut App| {
            let detail = if query_value("sand").as_deref() == Some("low") { crate::planet_sand_view::SandDetail::LOW } else { crate::planet_sand_view::SandDetail::FULL };
            app.add_plugins(crate::planet_sand_view::PlanetSandViewPlugin { detail });
        }));
        steps.push(Box::new(|app: &mut App| {
            app.add_plugins(crate::planet_matter_view::PlanetMatterViewPlugin);
            if let Some(soft) = crate::planet_soft::SoftPlugin::asked(query_value) {
                app.add_plugins(soft);
            }
        }));
    }
    steps
}

fn add_planet(app: &mut App, pose: Option<Pose>) {
    let air = query_value("air");
    if air.as_deref() == Some("1") || (air.as_deref() != Some("0") && living_asked(&pose).is_some()) {
        crate::planet_sky::air::enable();
    }
    app.insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(GlobeWorld::seeded(query_value("seed").and_then(|value| value.parse::<u64>().ok())))
        .init_resource::<FrameUnsettled>()
        .add_systems(Startup, spawn_planet_camera);
    app.add_plugins(crate::planet_lod::yield_slice::BuildMark("afterPhysics"));
    match pose {
        Some(pose) => {
            let hold_body = query_value("holdbody").as_deref() != Some("0");
            let cruise = (query_value("pose").as_deref() == Some("cruise")).then_some(Cruise::default());
            let turn_deg = query_value("turn").and_then(|value| value.parse::<f64>().ok()).unwrap_or(0.0);
            app.insert_resource(PoseDriver { pose, frame: None, streak: 0, flight: (query_value("pose").as_deref() == Some("flight")).then_some(0), shore: None, albedo_white: query_value("albedo").as_deref() == Some("white"), cruise, turn_deg, turns: 0 })
                .add_systems(Update, drive_pose.before(publish_planet_status).before(crate::planet_lod::stream::LeafSelection))
                .add_systems(Update, hold_pose_body.run_if(move || hold_body))
                .add_systems(FixedFirst, one_fixed_step_per_frame);
        }
        None if living_asked(&pose).is_some() => {}
        None => {
            app.add_systems(Update, globe::frame_globe_camera.before(crate::planet_lod::stream::LeafSelection));
        }
    }
    app.add_plugins(RenderMarksPlugin);
    app.add_systems(Update, publish_planet_status).add_systems(PreStartup, mark_startup_begin).add_systems(PostStartup, mark_startup_end);
    app.add_plugins(crate::planet_lod::yield_slice::BuildMark("beforeGlobe"));
    globe::register(app);
    let shore = query_value("shore");
    if shore.as_deref() == Some("1") || (shore.as_deref() != Some("0") && living_asked(&pose).is_some()) {
        let water = app.world().resource::<globe::GlobeWorld>().water_plugin();
        let tier = query_value("shoretier").and_then(|name| planet_shore::ShoreTier::named(&name)).unwrap_or_default();
        app.add_plugins(planet_shore::ShorePlugin { planet: water.planet, centre: water.centre, radius: water.config.radius, tier });
    }
    if query_value("freeze").as_deref() == Some("1") {
        app.insert_resource(crate::planet_veg::gpu::draw::FrozenAnimation);
    }
    if query_value("layerpieces").as_deref() == Some("0") {
        app.world_mut().remove_resource::<crate::planet_material::terrain::PieceUploads>();
    }
    app.add_plugins(crate::planet_lod::physics_gate::PhysicsGatePlugin);
    if query_value("physicsgate").as_deref() == Some("0") {
        app.world_mut().resource_mut::<crate::planet_lod::physics_gate::PhysicsGate>().enabled = false;
    }
    if query_value("physicsdirect").as_deref() == Some("0") {
        app.world_mut().resource_mut::<crate::planet_lod::physics_gate::PhysicsGate>().direct = false;
    }
    if query_value("skyhalo").as_deref() == Some("0") {
        app.world_mut().resource_mut::<crate::planet_sky::sky::SkyConfig>().halo_lead = false;
    }
    if query_value("directout").as_deref() == Some("0") {
        bevy::core_pipeline::fullscreen_material::WRITE_OUTPUT_DIRECTLY.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("passmerge").as_deref() == Some("0") {
        crate::planet_veg::gpu::draw::MERGE_INTO_OPAQUE_PASS.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(tasks) = query_value("patchtasks").and_then(|value| value.parse::<usize>().ok()).filter(|tasks| *tasks > 0) {
        crate::planet_lod::stream::TASKS_IN_FLIGHT.store(tasks, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(finishes) = query_value("patchfinish").and_then(|value| value.parse::<usize>().ok()).filter(|finishes| *finishes > 0) {
        crate::planet_lod::stream::ATLAS_FINISHES_PER_FRAME.store(finishes, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("lodmorph").as_deref() == Some("0") {
        crate::planet_lod::atlas::LOD_MORPH.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("drawcut").as_deref() == Some("0") {
        crate::planet_lod::stream::DRAW_CUT.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("cullmerge").as_deref() == Some("0") {
        crate::planet_veg::gpu::cull::MERGE_CULL_INTO_PREPROCESS.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("farfaces").as_deref() == Some("0") {
        crate::planet_lod::quadtree::FAR_FACE_CACHE.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("texstage").as_deref() == Some("0") {
        wgpu::TEXTURE_STAGING_ON.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if query_value("colliderworkers").as_deref() == Some("0") {
        crate::planet_lod::offload::COLLIDER_OFFLOAD.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    if let Some(mut settings) = app.world_mut().get_resource_mut::<crate::planet_veg::gpu::cull::VegCullSettings>() {
        settings.reach &= query_value("vegreach").as_deref() != Some("0");
        settings.order &= query_value("vegorder").as_deref() != Some("0");
        if query_value("treelod").as_deref() == Some("0") {
            settings.tree_lod_px = 0.0;
        }
        if let Some(pixel_edge) = query_value("treelodpx").and_then(|value| value.parse::<f32>().ok()) {
            settings.tree_lod_px = pixel_edge;
        }
    }
    app.add_plugins(crate::planet_lod::yield_slice::BuildMark("afterGlobe"));
}

#[derive(Component)]
struct HeldByPose;

fn hold_pose_body(mut commands: Commands, bodies: Query<Entity, (With<globe::GlobeBody>, Without<HeldByPose>)>) {
    for entity in &bodies {
        commands.entity(entity).insert((HeldByPose, avian3d::prelude::RigidBody::Kinematic, avian3d::prelude::LinearVelocity::ZERO, avian3d::prelude::AngularVelocity::ZERO));
    }
}

fn pose_request() -> Option<Pose> {
    match query_value("pose")?.as_str() {
        "orbit" => Some(Pose::Orbit),
        "high" => Some(Pose::High),
        "low" => Some(Pose::Low),
        "ground" => Some(Pose::Ground),
        "shoreline" => Some(Pose::Shoreline),
        "shoreline-search" => Some(Pose::ShorelineSearch),
        "forest" => Some(Pose::Forest),
        "high-anchorup" => Some(Pose::HighAnchorUp),
        "flight" | "cruise" => Some(Pose::Ground),
        _ => None,
    }
}

#[derive(Resource)]
struct PoseDriver {
    pose: Pose,
    frame: Option<Frame>,
    streak: usize,
    flight: Option<u32>,
    shore: Option<planet_poses::ShoreSearch>,
    albedo_white: bool,
    cruise: Option<Cruise>,
    turn_deg: f64,
    turns: u32,
}

const CRUISE_METRES_PER_FRAME: f64 = 1.5;
const SEA_SURFACE_M: f64 = 0.0;
const CRUISE_CLEARANCE_M: f64 = 60.0;
const CRUISE_MIN_CLEARANCE_M: f64 = 20.0;
const CRUISE_PITCH_DOWN_DEG: f64 = 15.0;
const CRUISE_ALTITUDE_EASE: f64 = 0.05;

#[derive(Default, Clone)]
struct Cruise {
    dir: Option<DVec3>,
    heading: DVec3,
    altitude_m: f64,
}

impl Cruise {
    fn step(&mut self, start: DVec3, radius: f64, ground: impl Fn(DVec3) -> f64, turn_rad: f64) -> Frame {
        let dir = *self.dir.get_or_insert_with(|| {
            self.heading = DVec3::Y.cross(start).try_normalize().unwrap_or(DVec3::X);
            self.altitude_m = ground(start) + CRUISE_CLEARANCE_M;
            start
        });
        let height = ground(dir);
        let floor = height + CRUISE_MIN_CLEARANCE_M;
        let target = height + CRUISE_CLEARANCE_M;
        self.altitude_m = (self.altitude_m + (target - self.altitude_m) * CRUISE_ALTITUDE_EASE).max(floor);
        self.heading = bevy::math::DQuat::from_axis_angle(dir, turn_rad) * self.heading;
        let pitch = CRUISE_PITCH_DOWN_DEG.to_radians();
        let frame = Frame {
            position: dir * (radius + self.altitude_m),
            forward: self.heading * pitch.cos() - dir * pitch.sin(),
            up: self.heading * pitch.sin() + dir * pitch.cos(),
            sun_to: Frame::above(dir, radius, self.altitude_m, 0.0).sun_to,
        };
        let axis = dir.cross(self.heading).normalize();
        let advance = bevy::math::DQuat::from_axis_angle(axis, CRUISE_METRES_PER_FRAME / (radius + self.altitude_m));
        self.dir = Some((advance * dir).normalize());
        self.heading = (advance * self.heading).reject_from_normalized(advance * dir).normalize();
        frame
    }
}

#[derive(Resource, Default)]
struct FrameUnsettled {
    frame: u64,
    reasons: Vec<&'static str>,
}

const DEFAULT_BUDGET_MS: f64 = 4.0;

fn one_fixed_step_per_frame(mut fixed: ResMut<Time<Fixed>>) {
    let carry = fixed.timestep().saturating_sub(std::time::Duration::from_nanos(1));
    let overstep = fixed.overstep();
    if overstep > carry {
        fixed.discard_overstep(overstep - carry);
    }
}

const FLIGHT_FRAMES: u32 = 1800;
const SHORE_SAMPLES_PER_FRAME: usize = 400;
const FLIGHT_TOP_M: f64 = 100_000.0;

fn flight_frame(radius: f64, landing_m: f64, step: u32) -> Frame {
    let t = f64::from(step) / f64::from(FLIGHT_FRAMES);
    let altitude = FLIGHT_TOP_M * (landing_m / FLIGHT_TOP_M).powf(t);
    Frame::above(CENSUS_ANCHOR.normalize(), radius, altitude, STRAIGHT_DOWN_DEG)
}

fn forest_dir(world: &World) -> DVec3 {
    planet_poses::forest_dir(world.resource::<GlobeWorld>())
}

type PosedCameras = QueryState<(&'static mut Transform, &'static mut Projection), With<Camera3d>>;
type PosedBodies = QueryState<&'static mut Transform, With<NearBody>>;

fn drive_pose(world: &mut World, cameras: &mut PosedCameras, bodies: &mut PosedBodies) {
    crate::frame_clock::update_timed(0, || drive_pose_inner(world, cameras, bodies));
}

fn drive_pose_inner(world: &mut World, cameras: &mut PosedCameras, bodies: &mut PosedBodies) {
    let frame_index = FRAME_INDEX.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let virtual_dt_ms = world.resource::<Time>().delta_secs_f64() * 1000.0;
    let real_dt_ms = f64::from_bits(LAST_REAL_MS.load(std::sync::atomic::Ordering::Relaxed));
    let dt_ms = virtual_dt_ms.max(real_dt_ms);
    let sections_now = crate::frame_clock::totals_ms();
    let sched_now: [f64; 5] = std::array::from_fn(|i| SCHED_MICROS[i].load(std::sync::atomic::Ordering::Relaxed) as f64 / 1000.0);
    let prev_sections = PREV_SECTIONS.replace(sections_now);
    let prev_sched = PREV_SCHED.replace(sched_now);
    if dt_ms > 40.0 && frame_index > 1 {
        let sections_delta: [f64; crate::frame_clock::SECTIONS] = std::array::from_fn(|i| (sections_now[i] - prev_sections[i]).max(0.0));
        let sched_delta: [f64; 5] = std::array::from_fn(|i| if sched_now[i] >= prev_sched[i] { sched_now[i] - prev_sched[i] } else { sched_now[i] });
        record_spike(world, dt_ms, &sections_delta, &sched_delta);
    }
    mark_startup(1);
    if world.resource::<PoseDriver>().albedo_white {
        let white = Vec4::new(1.0, 1.0, 1.0, 1.0);
        let handle = world.resource::<crate::planet_material::terrain::TerrainMaterialHandle>().0.clone();
        let stale = world.resource::<Assets<crate::planet_material::terrain::TerrainMaterial>>().get(&handle).is_some_and(|material| material.extension.params.albedo_override != white);
        if stale {
            if let Some(mut material) = world.resource_mut::<Assets<crate::planet_material::terrain::TerrainMaterial>>().get_mut(&handle) {
                material.extension.params.albedo_override = white;
            }
        }
    }
    let radius = f64::from(world.resource::<GlobeWorld>().radius);
    let flight = world.resource::<PoseDriver>().flight;
    let turn_rad = world.resource::<PoseDriver>().turn_deg.to_radians();
    let cruise_dir = world.resource::<PoseDriver>().cruise.as_ref().map(|cruise| cruise.dir);
    let frame = if let Some(dir) = cruise_dir {
        let start = dir.unwrap_or_else(|| forest_dir(world));
        let planet = world.resource::<GlobeWorld>().planet.clone();
        let mut driver = world.resource_mut::<PoseDriver>();
        let cruise = driver.cruise.as_mut().expect("a cruise driver");
        cruise.step(start, radius, |dir: DVec3| planet.height(dir.to_array(), radius).max(SEA_SURFACE_M), turn_rad)
    } else {
        let still = match flight.filter(|&step| step < FLIGHT_FRAMES) {
            Some(step) => {
                let landing_m = world.resource::<GlobeWorld>().planet.height(CENSUS_ANCHOR.normalize().to_array(), radius) + TELEPORT_CLEARANCE_M;
                flight_frame(radius, landing_m, step)
            }
            None => match world.resource::<PoseDriver>().frame.clone() {
                Some(frame) => frame,
                None => {
                    let pose = world.resource::<PoseDriver>().pose;
                    let planet = world.resource::<GlobeWorld>().planet.clone();
                    let ground = |dir: DVec3| planet.height(dir.to_array(), radius);
                    if pose == Pose::ShorelineSearch {
                        let mut driver = world.resource_mut::<PoseDriver>();
                        let search = driver.shore.get_or_insert_with(|| planet_poses::ShoreSearch::new(radius));
                        let Some(frame) = search.step(&ground, SHORE_SAMPLES_PER_FRAME) else { return };
                        driver.frame = Some(frame.clone());
                        frame
                    } else if pose == Pose::Forest {
                        let dir = forest_dir(world);
                        let frame = planet_poses::forest_frame(dir, radius, &ground);
                        world.resource_mut::<PoseDriver>().frame = Some(frame.clone());
                        frame
                    } else {
                        let frame = pose.frame(radius, ground);
                        world.resource_mut::<PoseDriver>().frame = Some(frame.clone());
                        frame
                    }
                }
            },
        };
        if turn_rad == 0.0 {
            still
        } else {
            let mut driver = world.resource_mut::<PoseDriver>();
            driver.turns += 1;
            let spin = bevy::math::DQuat::from_axis_angle(still.position.normalize(), turn_rad * f64::from(driver.turns));
            Frame { forward: spin * still.forward, up: spin * still.up, ..still }
        }
    };
    if let Some(step) = flight {
        if step == FLIGHT_FRAMES {
            publish_status_attribute("data-flight-done", "true");
        }
        world.resource_mut::<PoseDriver>().flight = Some(step + 1);
    }
    let translation = frame.position.as_vec3();
    let camera_transform = Transform::from_translation(translation).looking_to(frame.forward.as_vec3(), frame.up.as_vec3());
    let fov_deg = world.resource::<PoseDriver>().pose.matched_fov_deg();
    let fov = fov_deg.unwrap_or(45.0).to_radians();
    let near = if fov_deg.is_some() { 0.3 } else { 0.1 };
    for (mut transform, mut projection) in cameras.iter_mut(world) {
        transform.set_if_neq(camera_transform);
        let current = match projection.as_ref() {
            Projection::Perspective(perspective) => perspective.fov == fov && perspective.near == near,
            _ => false,
        };
        if !current {
            *projection = Projection::Perspective(PerspectiveProjection { fov, near, ..default() });
        }
    }
    let body_transform = Transform::from_translation(translation);
    for mut transform in bodies.iter_mut(world) {
        transform.set_if_neq(body_transform);
    }
    let reasons = unsettled(world);
    {
        let mut shared = world.resource_mut::<FrameUnsettled>();
        shared.frame = frame_index;
        shared.reasons.clone_from(&reasons);
    }
    let streak = if reasons.is_empty() { world.resource::<PoseDriver>().streak + 1 } else { 0 };
    world.resource_mut::<PoseDriver>().streak = streak;
    if streak == SETTLED_STREAK {
        mark_startup(2);
        let lod = world.resource::<PlanetLodStats>();
        publish_status_attribute("data-highest-level", &lod.highest_level.to_string());
        publish_status_attribute("data-live-patches", &lod.live_patches.to_string());
        publish_status_attribute("data-veg-chunks", &world.resource::<VegStreamStats>().resident_chunks.iter().sum::<usize>().to_string());
        publish_status_attribute("data-pose-settled", "true");
    }
}

fn planet_state_json(world: &World, reasons: &[&str]) -> String {
    let lod = world.resource::<PlanetLodStats>();
    let veg = world.resource::<VegStreamStats>();
    let stats = world.resource::<SharedFrameStats>().snapshot();
    let budget_scale = world.get_resource::<crate::planet_veg::stream::StreamBudget>().map_or(1, |budget| budget.scale);
    let origin = world.get_resource::<crate::planet_lod::origin::FloatingOrigin>().map_or([0.0; 3], |origin| origin.position.to_array());
    let tick_hz = 1.0 / world.resource::<Time<Fixed>>().timestep().as_secs_f64();
    let physics = world.get_resource::<crate::planet_lod::physics_gate::PhysicsGate>().copied().unwrap_or_default();
    let gpu = bevy::render::renderer::gpu_memory::snapshot();
    format!(
        "{{\"lod\":{{\"livePatches\":{},\"vertices\":{},\"triangles\":{},\"tasksInFlight\":{},\"waitingOnClimate\":{},\"spawnedThisFrame\":{},\"maxSpawnedInFrame\":{},\"highestLevel\":{},\"bookkeepingPasses\":{},\"stage\":{},\"atlasPeak\":{},\"atlasRefused\":{},\"selected\":{},\"unready\":{},\"extras\":{},\"covering\":{},\"retired\":{},\"built\":{},\"retiredUnseen\":{},\"firstViewDone\":{},\"visibleLeaves\":{},\"holes\":{},\"overlaps\":{},\"drawnPatches\":{},\"nearDeficit\":{},\"nearExpected\":{},\"nearDrawn\":{},\"nearStalled\":{},\"nearAhead\":{},\"farFacesReused\":{},\"farFacesRecorded\":{},\"farFacesWalked\":{},\"facesTooFast\":{},\"cameraFaceReused\":{}}},\"veg\":{{\"residentChunks\":{:?},\"queuedChunks\":{:?},\"refusedChunks\":{},\"tasksInFlight\":{},\"ringWork\":{}}},\"render\":{{\"proxyMainDraws\":{},\"proxyMainTriangles\":{},\"proxyShadowDraws\":{},\"shadowPasses\":{}}},\"gpu\":{{\"bufferBytes\":{},\"bufferCount\":{},\"textureBytes\":{},\"textureCount\":{}}},\"origin\":{:?},\"physics\":{{\"stepped\":{},\"solved\":{},\"skipped\":{}}},\"typeRegistry\":{},\"tickHz\":{},\"budgetScale\":{},\"unsettled\":{:?}}}",
        lod.live_patches,
        lod.vertices,
        lod.triangles,
        lod.tasks_in_flight,
        lod.waiting_on_climate,
        lod.spawned_this_frame,
        lod.max_spawned_in_frame,
        lod.highest_level,
        lod.bookkeeping_passes,
        lod.stage,
        lod.atlas_peak,
        lod.atlas_refused,
        lod.selected,
        lod.unready,
        lod.extras,
        lod.covering,
        lod.retired,
        lod.built,
        lod.retired_unseen,
        lod.first_view_done,
        lod.visible_leaves,
        lod.holes,
        lod.overlaps,
        lod.drawn_patches,
        lod.near_deficit,
        lod.near_expected,
        lod.near_drawn,
        lod.near_stalled,
        lod.near_ahead,
        lod.far_faces_reused,
        lod.far_faces_recorded,
        lod.far_faces_walked,
        lod.faces_too_fast,
        lod.camera_face_reused,
        veg.resident_chunks,
        veg.queued_chunks,
        veg.refused_chunks,
        veg.tasks_in_flight,
        veg.ring_work,
        stats.main.draws,
        stats.main.triangles,
        stats.shadow.draws,
        stats.shadow_passes,
        gpu[0],
        gpu[1],
        gpu[2],
        gpu[3],
        origin,
        physics.stepped,
        physics.solved,
        physics.skipped,
        world.resource::<AppTypeRegistry>().read().iter().count(),
        tick_hz,
        budget_scale,
        reasons,
    )
}

fn spawn_planet_camera(mut commands: Commands) {
    commands.spawn((Camera3d::default(), Transform::default(), Name::new("planet-camera")));
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let ground = meshes.add(Plane3d::default().mesh().size(40.0, 40.0));
    let ground_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.11, 0.16, 0.19),
        perceptual_roughness: 0.9,
        ..default()
    });
    commands.spawn((
        Mesh3d(ground),
        MeshMaterial3d(ground_material),
        Transform::from_xyz(0.0, -0.75, 0.0),
        Name::new("wasm-ground"),
    ));

    let cube = meshes.add(Cuboid::new(1.6, 1.6, 1.6));
    let sphere = meshes.add(Sphere::new(0.9));
    let colors = [
        Color::srgb(0.22, 0.65, 0.98),
        Color::srgb(0.98, 0.52, 0.24),
        Color::srgb(0.42, 0.86, 0.50),
        Color::srgb(0.79, 0.42, 0.92),
    ];
    for (index, (mesh, x, z)) in [(cube, -2.4, 0.0), (sphere, 0.0, -1.4)]
        .into_iter()
        .enumerate()
    {
        let material = materials.add(StandardMaterial {
            base_color: colors[index % colors.len()],
            metallic: 0.15,
            perceptual_roughness: 0.35,
            ..default()
        });
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            Transform::from_xyz(x, 0.2, z),
            Spinner,
            Name::new(format!("wasm-mesh-{index}")),
        ));
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 2800.0,
            shadow_maps_enabled: false,
            contact_shadows_enabled: false,
            ..default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.7, 0.5, 0.0)),
        Name::new("wasm-sun"),
    ));
    commands.spawn((
        Camera3d::default(),
        Camera { clear_color: ClearColorConfig::Default, ..default() },
        Transform::from_xyz(0.0, 5.2, 11.0).looking_at(Vec3::NEG_Y * 0.1, Vec3::Y),
        OrbitCamera,
        Name::new("wasm-camera"),
    ));
    commands.spawn((
        Text::new("Bevy 0.20 WebGPU WASM\nreal Bevy render / PBR / UI\nI toggles inspector"),
        TextFont { font_size: FontSize::Px(22.0), ..default() },
        TextColor(Color::srgb(0.93, 0.97, 1.0)),
        Node { position_type: PositionType::Absolute, left: Val::Px(18.0), top: Val::Px(16.0), ..default() },
        Name::new("wasm-overlay"),
    ));
}

fn model_request() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let model = web_sys::UrlSearchParams::new_with_str(&search).ok()?.get("model")?;
    let path = model.trim_start_matches('/').to_string();
    (!path.is_empty() && !path.split('/').any(|part| part == "..")).then_some(path)
}

fn skip_mask(value: Option<&str>) -> u8 {
    value.unwrap_or_default().split(',').fold(0, |mask, term| {
        mask | match term {
            "noise" => crate::planet_material::terrain::SKIP_NOISE,
            "atmo" => crate::planet_material::terrain::SKIP_ATMO,
            "shadow" => crate::planet_material::terrain::SKIP_SHADOW,
            _ => 0,
        }
    })
}

fn query_value(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(name)
}

fn device_request(disable_bc: bool, disable_astc: bool) -> RenderCreation {
    let mut disabled = WgpuFeatures::empty();
    if disable_bc {
        disabled |= WgpuFeatures::TEXTURE_COMPRESSION_BC;
    }
    if disable_astc {
        disabled |= WgpuFeatures::TEXTURE_COMPRESSION_ASTC;
    }
    let timestamps = js_sys::Reflect::get(&web_sys::window().expect("window"), &JsValue::from_str("__timestampQuery")).ok().and_then(|value| value.as_bool()).unwrap_or(false);
    RenderCreation::Automatic(Box::new(WgpuSettings {
        features: if timestamps { WgpuFeatures::TIMESTAMP_QUERY } else { WgpuFeatures::empty() },
        disabled_features: (!disabled.is_empty()).then_some(disabled),
        ..default()
    }))
}

fn texture_target(support: CompressedImageFormats) -> (&'static str, &'static str) {
    if support.contains(CompressedImageFormats::BC) {
        ("bc7", BC7_CACHE)
    } else if support.contains(CompressedImageFormats::ASTC_LDR) {
        ("astc4x4", ASTC_CACHE)
    } else if support.contains(CompressedImageFormats::ETC2) {
        ("etc2", ETC2_CACHE)
    } else {
        ("rgba8", RGBA8_CACHE)
    }
}

fn compressed_names(support: CompressedImageFormats) -> String {
    let names: Vec<&str> = [(CompressedImageFormats::BC, "bc"), (CompressedImageFormats::ASTC_LDR, "astc"), (CompressedImageFormats::ETC2, "etc2")]
        .into_iter()
        .filter(|(flag, _)| support.contains(*flag))
        .map(|(_, name)| name)
        .collect();
    if names.is_empty() { "none".to_string() } else { names.join(" ") }
}

fn texture_choice(path: &str, support: CompressedImageFormats) -> (String, &'static str) {
    match path.strip_prefix(BC7_CACHE) {
        Some(rest) => {
            let (format, cache) = texture_target(support);
            (format!("{cache}{rest}"), format)
        }
        None => (path.to_string(), "source"),
    }
}

fn spawn_model(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    mut request: ResMut<ModelRequest>,
    support: Option<Res<CompressedImageFormatSupport>>,
    adapter: Option<Res<RenderAdapterInfo>>,
    mut spawned: Local<bool>,
) {
    if *spawned {
        return;
    }
    let Some(support) = support else {
        return;
    };
    *spawned = true;
    let Some(requested) = request.0.clone() else {
        return;
    };
    let bc_supported = support.0.contains(CompressedImageFormats::BC);
    let (path, format) = texture_choice(&requested, support.0);
    publish_status_attribute("data-bc-supported", if bc_supported { "true" } else { "false" });
    publish_status_attribute("data-compressed-formats", &compressed_names(support.0));
    if let Some(adapter) = adapter {
        publish_status_attribute("data-adapter", &adapter.name);
    }
    publish_status_attribute("data-texture-format", format);
    publish_status_attribute("data-model-path", &path);
    let handle = asset_server.load::<WorldAsset>(format!("{path}#Scene0"));
    commands.spawn((
        WorldAssetRoot(handle.clone()),
        Transform::from_xyz(0.0, 1.0, 3.0).with_scale(Vec3::splat(3.0)),
        Name::new("wasm-model"),
    ));
    commands.insert_resource(ModelHandle(handle));
    request.0 = Some(path);
}

thread_local! {
    static STATUS_ELEMENT: Option<web_sys::Element> = web_sys::window().and_then(|window| window.document()).and_then(|document| document.get_element_by_id("app-status"));
    static STATUS_WRITTEN: std::cell::RefCell<std::collections::HashMap<String, String>> = std::cell::RefCell::new(std::collections::HashMap::new());
}

fn publish_status_attribute(name: &str, value: &str) {
    let changed = STATUS_WRITTEN.with_borrow_mut(|written| match written.get_mut(name) {
        Some(last) if last == value => false,
        Some(last) => {
            last.clear();
            last.push_str(value);
            true
        }
        None => {
            written.insert(name.to_string(), value.to_string());
            true
        }
    });
    if changed {
        STATUS_ELEMENT.with(|element| {
            if let Some(element) = element {
                let _ = element.set_attribute(name, value);
            }
        });
    }
}

fn report_model(
    asset_server: Res<AssetServer>,
    model: Option<Res<ModelHandle>>,
    request: Res<ModelRequest>,
    time: Res<Time>,
    mut reported: ResMut<ModelReported>,
    mut waiting_since: Local<Option<f32>>,
) {
    let Some(model) = model else {
        return;
    };
    if reported.0 {
        return;
    }
    let id = model.0.id();
    let path = request.0.clone().unwrap_or_default();
    match asset_server.load_state(id) {
        LoadState::Failed(error) => {
            reported.0 = true;
            publish_model_state("failed", &format!("{path}: {error}"));
        }
        _ if asset_server.is_loaded_with_dependencies(id) => {
            reported.0 = true;
            publish_model_state("loaded", &path);
        }
        _ => match asset_server.get_recursive_dependency_load_state(id) {
            Some(RecursiveDependencyLoadState::Failed(error)) => {
                reported.0 = true;
                publish_model_state("failed", &format!("{path}: {error}"));
            }
            _ => {
                let since = *waiting_since.get_or_insert(time.elapsed_secs());
                if time.elapsed_secs() - since > MODEL_DEPENDENCY_TIMEOUT_S {
                    reported.0 = true;
                    publish_model_state("failed", &format!("{path}: dependencies still loading after {MODEL_DEPENDENCY_TIMEOUT_S} s"));
                }
            }
        },
    }
}

const MODEL_DEPENDENCY_TIMEOUT_S: f32 = 90.0;

fn publish_model_state(state: &str, detail: &str) {
    let window = web_sys::window().expect("window");
    if let Some(element) = window.document().expect("document").get_element_by_id("app-status") {
        let _ = element.set_attribute("data-model-state", state);
        let _ = element.set_attribute("data-model-detail", detail);
    }
    let line = JsValue::from_str(&format!("bevy-jayzee model {state}: {detail}"));
    if state == "loaded" {
        web_sys::console::log_1(&line);
    } else {
        web_sys::console::error_1(&line);
    }
}

fn clock(time: &Time, still: &Still) -> f32 {
    if still.0 { 0.0 } else { time.elapsed_secs() }
}

fn orbit(time: Res<Time>, still: Res<Still>, mut cameras: Query<&mut Transform, With<OrbitCamera>>) {
    let angle = clock(&time, &still) * 0.18;
    for mut transform in &mut cameras {
        *transform = Transform::from_xyz(angle.sin() * 11.0, 5.2, angle.cos() * 11.0)
            .looking_at(Vec3::NEG_Y * 0.1, Vec3::Y);
    }
}

fn spin(time: Res<Time>, still: Res<Still>, mut meshes: Query<&mut Transform, With<Spinner>>) {
    for mut transform in &mut meshes {
        transform.rotation = Quat::from_rotation_y(clock(&time, &still) * 0.9);
    }
}

fn mark_ready(
    time: Res<Time>,
    mut sent: ResMut<ReadySent>,
    mut ready: ResMut<pipeline_budget::AppReady>,
    warmth: Res<pipeline_budget::PipelineWarmth>,
    cameras: Query<Entity, With<Camera3d>>,
    windows: Query<Entity, With<PrimaryWindow>>,
) {
    if sent.0 || cameras.is_empty() || windows.is_empty() || time.elapsed_secs() < 0.05 || !warmth.warm(time.elapsed_secs()) {
        return;
    }
    sent.0 = true;
    ready.0 = true;
    let window = web_sys::window().expect("window");
    let document = window.document().expect("document");
    if let Some(element) = document.get_element_by_id("app-status") {
        mark_startup(0);
        let _ = element.set_attribute("data-app-ready", "true");
        element.set_text_content(Some("Bevy WebGPU WASM initialized"));
    }
    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__BEVY_WASM_READY"), &JsValue::TRUE);
    web_sys::console::log_1(&JsValue::from_str("bevy-jayzee WebGPU WASM app-ready"));
}

fn publish_diagnostics(
    time: Res<Time>,
    mut state: ResMut<InspectorState>,
    diagnostics: Res<DiagnosticsStore>,
    frame_stats: Res<SharedFrameStats>,
    mesh_assets: Res<Assets<Mesh>>,
    image_assets: Res<Assets<Image>>,
    material_assets: Res<Assets<StandardMaterial>>,
    cameras: Query<Entity, With<Camera3d>>,
    lights: Query<Entity, With<DirectionalLight>>,
    meshes: Query<Entity, With<Mesh3d>>,
    sprites: Query<Entity, With<Sprite>>,
    ui_nodes: Query<Entity, With<Node>>,
) {
    if time.elapsed_secs_f64() - state.last_update < 0.5 {
        return;
    }
    state.last_update = time.elapsed_secs_f64();
    let enabled = js_sys::Reflect::get(
        &web_sys::window().expect("window"),
        &JsValue::from_str("__BEVY_INSPECTOR_ENABLED"),
    )
    .ok()
    .and_then(|value| value.as_bool())
    .unwrap_or(state.enabled);
    state.enabled = enabled;
    if !enabled {
        return;
    }
    let stats = frame_stats.snapshot();
    let fps_value = diagnostic_value(&diagnostics, &FrameTimeDiagnosticsPlugin::FPS);
    let frame_time_value = diagnostic_value(&diagnostics, &FrameTimeDiagnosticsPlugin::FRAME_TIME);
    let entity_value = diagnostic_value(&diagnostics, &EntityCountDiagnosticsPlugin::ENTITY_COUNT);
    let gpu_passes = diagnostics
        .iter()
        .filter(|diagnostic| is_gpu_pass(diagnostic.path().as_str()))
        .filter_map(|diagnostic| diagnostic.value())
        .collect::<Vec<f64>>();
    let gpu_ms = (!gpu_passes.is_empty()).then(|| gpu_passes.iter().sum::<f64>());
    let gpu_reason = match gpu_ms {
        Some(_) => None,
        None if !state.gpu_pass_timers => Some("GPU pass timers are installed only when the page opens with ?inspector=1 (RenderDiagnosticsPlugin costs every frame)".to_string()),
        None if stats.gpu_timing_missing.is_empty() => Some("RenderDiagnosticsPlugin recorded no elapsed_gpu spans".to_string()),
        None => Some(format!("Bevy pass spans need TIMESTAMP_QUERY_INSIDE_ENCODERS and TIMESTAMP_QUERY_INSIDE_PASSES; the viewer requests only TIMESTAMP_QUERY; device lacks {} (features: {})", stats.gpu_timing_missing, stats.device_features)),
    };
    let fps = diagnostic_json(&diagnostics, &FrameTimeDiagnosticsPlugin::FPS, "fps", "fps");
    let frame_time = diagnostic_json(&diagnostics, &FrameTimeDiagnosticsPlugin::FRAME_TIME, "frame_time", "ms");
    let frame_count = diagnostic_json(&diagnostics, &FrameTimeDiagnosticsPlugin::FRAME_COUNT, "frame_count", "");
    let entities = diagnostic_json(&diagnostics, &EntityCountDiagnosticsPlugin::ENTITY_COUNT, "entity_count", "");
    let mut render = String::from("[");
    let mut first = true;
    for diagnostic in diagnostics.iter() {
        if !diagnostic.path().as_str().starts_with("render/") {
            continue;
        }
        if !first { render.push(','); }
        first = false;
        render.push_str(&format!(
            "{{\"path\":\"{}\",\"value\":{},\"avg\":{},\"history\":{}}}",
            escape(diagnostic.path().as_str()),
            number(diagnostic.value()),
            number(diagnostic.average()),
            history_json(diagnostic)
        ));
    }
    render.push(']');
    let memory_js_bytes = js_heap_bytes();
    let wasm_bytes = wasm_memory_bytes();
    let mesh_count = mesh_assets.len();
    let image_count = image_assets.len();
    let image_bytes = image_assets.iter().map(|(_, image)| image.data.as_ref().map_or(0, |data| data.len())).sum::<usize>();
    let entries = vec![
        entry("FPS", "strip", fps_value, "fps", 144.0, "FrameTimeDiagnosticsPlugin/fps", Some(NO_DIAGNOSTIC.into())),
        entry("MEMQ (wasm memory, high-water)", "strip", Some(mib(wasm_bytes)), "MiB", 0.0, "WebAssembly.Memory buffer byteLength: high-water, never shrinks", None),
        entry("MEMO (JS heap, excludes GPU)", "strip", memory_js_bytes.map(mib), "MiB", 0.0, "performance.memory.usedJSHeapSize: Chromium-only, excludes GPU memory", Some("performance.memory is Chromium-only; this browser exposes no JS heap counter".into())),
        entry("DRAW", "strip", stats.draw_ms, "ms", 16.7, "render schedule timer around RenderSystems::Render (encode, submit, present)", Some(NO_FRAME.into())),
        entry("SHOW", "strip", Some(bevy::render::renderer::last_present_ms()), "ms", 16.7, "Renderer present time (last_present_ms), latest frame", None),
        entry("SIM", "strip", stats.sim_ms, "ms", 16.7, "First to Last schedule timer", Some(NO_FRAME.into())),
        entry("LAUNCH", "strip", stats.launch_ms, "ms", 16.7, "Last end to Render start: ExtractCommands through PrepareBindGroups, including atlas culling and uploads", Some(NO_FRAME.into())),
        entry("DRAWS", "metric", None, "", 0.0, "GPU call hooks (inspector.js), 1 s average", Some("computed by the inspector from the GPU call hooks".into())),
        entry("SHADOW-MAP DRAWS", "metric", None, "", 0.0, "GPU call hooks (inspector.js), 1 s average", Some("computed by the inspector from the GPU call hooks".into())),
        entry("TRIANGLES", "metric", None, "", 0.0, "GPU call hooks plus vegetation readback (inspector.js)", Some("computed by the inspector from the GPU call hooks".into())),
        entry("SHADOW TRIS", "metric", None, "", 0.0, "GPU call hooks (inspector.js), 1 s average", Some("computed by the inspector from the GPU call hooks".into())),
        entry("SHADOW PASSES", "metric", Some(stats.shadow_passes as f64), "", 0.0, "ViewLightEntities shadow views of the camera views", None),
        entry("ENTITIES (ECS; atlas patches are not entities)", "metric", entity_value, "", 0.0, "EntityCountDiagnosticsPlugin/entity_count; atlas patches are drawn from a buffer, not spawned as entities", Some(NO_DIAGNOSTIC.into())),
        entry("MESHES", "metric", Some(mesh_count as f64), "", 0.0, "Assets<Mesh>::len: proxy meshes only; atlas patches are not Mesh assets", None),
        entry("SPRITES", "metric", Some(sprites.iter().count() as f64), "", 0.0, "Query<Sprite>", None),
        entry("TEXTURES", "metric", None, "", 0.0, "device textures unknown: Assets<Image> holds CPU handles only", Some("Bevy exposes no device texture count; the CPU asset count is not a device figure".into())),
        entry("TEXTURE BYTES", "metric", None, "B", 0.0, "device texture bytes unknown; Assets<Image> CPU Image.data is not a device figure", Some("GPU texture bytes are not readable from Bevy; CPU image data is not counted here".into())),
        entry("frame interval", "bar", frame_time_value, "ms", 16.7, "FrameTimeDiagnosticsPlugin/frame_time", Some(NO_DIAGNOSTIC.into())),
        entry("CPU total", "bar", stats.cpu_ms, "ms", 16.7, "First start to Render end", Some(NO_FRAME.into())),
        entry("SIM", "bar", stats.sim_ms, "ms", 16.7, "First to Last schedule timer", Some(NO_FRAME.into())),
        entry("LAUNCH", "bar", stats.launch_ms, "ms", 16.7, "Last end to Render start: ExtractCommands through PrepareBindGroups, including atlas culling and uploads", Some(NO_FRAME.into())),
        entry("DRAW", "bar", stats.draw_ms, "ms", 16.7, "render schedule timer around RenderSystems::Render (encode, submit, present)", Some(NO_FRAME.into())),
        entry("SHOW", "bar", Some(bevy::render::renderer::last_present_ms()), "ms", 16.7, "Renderer present time (last_present_ms), latest frame", None),
        entry("GPU", "bar", gpu_ms, "ms", 16.7, "RenderDiagnosticsPlugin elapsed_gpu spans, summed", gpu_reason.clone()),
    ];
    let entries_json = entries.iter().map(shown_json).collect::<Vec<_>>().join(",");
    let gpu_reason_json = gpu_reason.as_ref().map_or_else(|| "null".to_string(), |reason| format!("\"{}\"", escape(reason)));
    let json = format!(
        "{{\"kind\":\"bevy-diagnostics\",\"source\":\"DiagnosticsStore\",\"time\":{},\"plugins\":[\"FrameTimeDiagnosticsPlugin\",\"EntityCountDiagnosticsPlugin\",\"RenderDiagnosticsPlugin\",\"RenderStatsPlugin\",\"DiagnosticsPlugin/DefaultPlugins\"],\"diagnostics\":[{},{},{},{}],\"renderDiagnostics\":{},\"shown\":[{}],\"gpu\":{{\"timestampQueries\":{},\"deviceFeatures\":\"{}\",\"reason\":{}}},\"memory\":{{\"wasmBytes\":{},\"jsHeapBytes\":{}}},\"ecs\":{{\"cameras\":{},\"lights\":{},\"meshEntities\":{},\"sprites\":{},\"uiNodes\":{}}},\"assets\":{{\"meshes\":{},\"images\":{},\"imageBytes\":{},\"standardMaterials\":{}}},\"unsupported\":[{}]}}",
        js_sys::Date::now(),
        fps,
        frame_time,
        frame_count,
        entities,
        render,
        entries_json,
        stats.timestamp_queries,
        escape(&stats.device_features),
        gpu_reason_json,
        number(Some(wasm_bytes)),
        number(memory_js_bytes),
        cameras.iter().count(),
        lights.iter().count(),
        meshes.iter().count(),
        sprites.iter().count(),
        ui_nodes.iter().count(),
        mesh_count,
        image_count,
        image_bytes,
        material_assets.len(),
        UNSUPPORTED
    );
    let window = web_sys::window().expect("window");
    let _ = js_sys::Reflect::set(&window, &JsValue::from_str("__BEVY_INSPECTOR_SNAPSHOT"), &JsValue::from_str(&json));
}

const NO_FRAME: &str = "no completed frame has been timed yet";
const NO_DIAGNOSTIC: &str = "diagnostic is not registered";

const UNSUPPORTED: &str = r#"{"name":"frameGraph","reason":"Bevy 0.20 exposes no browser-readable frame graph"},{"name":"physics","reason":"Avian PhysicsPlugins run in the wasm viewer; no body, contact or step counters are published"},{"name":"multiplayer","reason":"the wasm viewer excludes Lightyear networking"},{"name":"jobs","reason":"no job diagnostics are registered in the wasm scene"},{"name":"vibes","reason":"native feature state is not linked into the wasm scene"},{"name":"cascadeSkips","reason":"Bevy 0.20 exposes no cascade-skip counter; the metric was removed"}"#;

struct Shown {
    name: &'static str,
    group: &'static str,
    value: Option<f64>,
    unit: &'static str,
    max: f64,
    source: &'static str,
    reason: Option<String>,
}

fn entry(name: &'static str, group: &'static str, value: Option<f64>, unit: &'static str, max: f64, source: &'static str, reason: Option<String>) -> Shown {
    let reason = match value {
        Some(_) => None,
        None => Some(reason.unwrap_or_else(|| "no source value is available".to_string())),
    };
    Shown { name, group, value, unit, max, source, reason }
}

fn shown_json(entry: &Shown) -> String {
    let reason = entry.reason.as_ref().map_or_else(|| "null".to_string(), |reason| format!("\"{}\"", escape(reason)));
    format!(
        "{{\"name\":\"{}\",\"group\":\"{}\",\"value\":{},\"unit\":\"{}\",\"max\":{},\"source\":\"{}\",\"reason\":{}}}",
        entry.name, entry.group, number(entry.value), entry.unit, entry.max, escape(entry.source), reason
    )
}

fn diagnostic_value(store: &DiagnosticsStore, path: &bevy::diagnostic::DiagnosticPath) -> Option<f64> {
    store.get(path).and_then(|diagnostic| diagnostic.value())
}

fn mib(bytes: f64) -> f64 {
    bytes / 1048576.0
}

fn js_heap_bytes() -> Option<f64> {
    let window: JsValue = web_sys::window()?.into();
    let performance = js_sys::Reflect::get(&window, &JsValue::from_str("performance")).ok()?;
    let memory = js_sys::Reflect::get(&performance, &JsValue::from_str("memory")).ok()?;
    js_sys::Reflect::get(&memory, &JsValue::from_str("usedJSHeapSize")).ok()?.as_f64()
}

fn wasm_memory_bytes() -> f64 {
    let buffer = js_sys::WebAssembly::Memory::from(wasm_bindgen::memory()).buffer();
    f64::from(js_sys::ArrayBuffer::from(buffer).byte_length())
}

fn diagnostic_json(store: &DiagnosticsStore, path: &bevy::diagnostic::DiagnosticPath, name: &str, suffix: &str) -> String {
    match store.get(path) {
        Some(diagnostic) => format!(
            "{{\"name\":\"{}\",\"path\":\"{}\",\"suffix\":\"{}\",\"value\":{},\"avg\":{},\"smoothed\":{},\"history\":{}}}",
            name, escape(path.as_str()), suffix,
            number(diagnostic.value()), number(diagnostic.average()), number(diagnostic.smoothed()), history_json(diagnostic)
        ),
        None => format!("{{\"name\":\"{}\",\"value\":null,\"state\":\"unavailable\"}}", name),
    }
}

fn history_json(diagnostic: &bevy::diagnostic::Diagnostic) -> String {
    let values = diagnostic.values().copied().collect::<Vec<_>>();
    let start = values.len().saturating_sub(64);
    let mut out = String::from("[");
    for (index, value) in values[start..].iter().enumerate() {
        if index > 0 { out.push(','); }
        out.push_str(&format!("{:.3}", value));
    }
    out.push(']');
    out
}

fn number(value: Option<f64>) -> String {
    value.map(|v| format!("{:.3}", v)).unwrap_or_else(|| "null".to_string())
}

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

static STARTUP_MS: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];
static STARTUP_FRAMES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static PUBLISH_COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn mark_startup_begin() {
    mark_startup(3);
}

fn mark_startup_end() {
    mark_startup(4);
}
const STARTUP_NAMES: [&str; 5] = ["appReady", "firstPose", "settled", "startupBegin", "startupEnd"];

fn mark_startup(slot: usize) {
    let now = js_sys::Date::now();
    let _ = STARTUP_MS[slot].compare_exchange(0, now.to_bits().max(1), std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed);
}

fn startup_report() -> String {
    let parts: Vec<String> = (0..STARTUP_NAMES.len())
        .map(|i| {
            let bits = STARTUP_MS[i].load(std::sync::atomic::Ordering::Relaxed);
            if bits <= 1 { format!("\"{}\":null", STARTUP_NAMES[i]) } else { format!("\"{}\":{:.0}", STARTUP_NAMES[i], f64::from_bits(bits)) }
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}

#[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
enum SchedMark {
    Begin(usize),
    End(usize),
}

const SCHED_NAMES: [&str; 5] = ["first", "preUpdate", "update", "postUpdate", "last"];
thread_local! {
    static SCHED_BEGIN: std::cell::Cell<[Option<Instant>; 5]> = const { std::cell::Cell::new([None; 5]) };
    static FRAME_START: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
    static PREV_SECTIONS: std::cell::Cell<[f64; crate::frame_clock::SECTIONS]> = const { std::cell::Cell::new([0.0; crate::frame_clock::SECTIONS]) };
    static PREV_SCHED: std::cell::Cell<[f64; 5]> = const { std::cell::Cell::new([0.0; 5]) };
}
static SCHED_MICROS: [std::sync::atomic::AtomicU64; 5] = [const { std::sync::atomic::AtomicU64::new(0) }; 5];
static SPIKES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
static FRAME_INDEX: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static LAST_REAL_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

static SCHED_FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RENDER_FRAME: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static RENDER_TIMELINE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn render_mark(label: &str) {
    let frame = RENDER_FRAME.load(std::sync::atomic::Ordering::Relaxed);
    if frame == 0 || frame > 3 {
        return;
    }
    if let Ok(mut timeline) = RENDER_TIMELINE.lock() {
        if timeline.len() < 64 {
            timeline.push(format!("{{\"f\":{},\"r\":\"{}\",\"t\":{:.0}}}", frame, label, js_sys::Date::now()));
        }
    }
}

fn render_extract_mark() {
    RENDER_FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    render_mark("extract");
}

fn render_before_mark() {
    render_mark("renderBegin");
}

fn render_after_mark() {
    render_mark("renderEnd");
}

fn render_cleanup_mark() {
    render_mark("cleanup");
}

fn render_post_cleanup_mark() {
    render_mark("postCleanup");
}

struct RenderMarksPlugin;

impl Plugin for RenderMarksPlugin {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
        render_app
            .add_systems(ExtractSchedule, render_extract_mark)
            .add_systems(Render, render_before_mark.before(RenderSystems::Render))
            .add_systems(Render, render_after_mark.after(RenderSystems::Render))
            .add_systems(Render, render_cleanup_mark.in_set(RenderSystems::Cleanup))
            .add_systems(Render, render_post_cleanup_mark.in_set(RenderSystems::PostCleanup));
    }
}
static SCHED_TIMELINE: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn timeline_mark(slot: usize, begin: bool) {
    if slot == 0 && begin {
        SCHED_FRAME.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    let frame = SCHED_FRAME.load(std::sync::atomic::Ordering::Relaxed);
    if frame == 0 || frame > 3 {
        return;
    }
    if let Ok(mut timeline) = SCHED_TIMELINE.lock() {
        if timeline.len() < 64 {
            timeline.push(format!("{{\"f\":{},\"ev\":\"{}{}\",\"t\":{:.0}}}", frame, SCHED_NAMES[slot], if begin { "+" } else { "-" }, js_sys::Date::now()));
        }
    }
}

fn sched_begin(slot: usize) {
    timeline_mark(slot, true);
    let now = Instant::now();
    let mut begins = SCHED_BEGIN.get();
    begins[slot] = Some(now);
    SCHED_BEGIN.set(begins);
    if slot == 0 {
        FRAME_START.set(Some(now));
    }
}

fn sched_end(slot: usize) {
    timeline_mark(slot, false);
    if slot == 4 {
        if let Some(start) = FRAME_START.take() {
            LAST_REAL_MS.store((start.elapsed().as_secs_f64() * 1000.0).to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
    }
    let mut begins = SCHED_BEGIN.get();
    if let Some(begin) = begins[slot].take() {
        SCHED_MICROS[slot].fetch_add(begin.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed);
    }
    SCHED_BEGIN.set(begins);
}

#[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
struct PumpFrame;

fn install_pump_frame(app: &mut App) {
    app.world_mut().resource_mut::<MainScheduleOrder>().insert_before(First, PumpFrame);
    app.add_systems(PumpFrame, crate::planet_lod::yield_slice::pump_frame_begin);
}

fn install_schedule_markers(app: &mut App) {
    {
        let mut order = app.world_mut().resource_mut::<MainScheduleOrder>();
        order.insert_before(First, SchedMark::Begin(0));
        order.insert_after(First, SchedMark::End(0));
        order.insert_before(PreUpdate, SchedMark::Begin(1));
        order.insert_after(PreUpdate, SchedMark::End(1));
        order.insert_before(Update, SchedMark::Begin(2));
        order.insert_after(Update, SchedMark::End(2));
        order.insert_before(PostUpdate, SchedMark::Begin(3));
        order.insert_after(PostUpdate, SchedMark::End(3));
        order.insert_before(Last, SchedMark::Begin(4));
        order.insert_after(Last, SchedMark::End(4));
    }
    app.add_systems(PostUpdate, (|_: &mut World| frame_clock::mark(13)).before(bevy::transform::TransformSystems::Propagate));
    app.add_systems(PostUpdate, (|_: &mut World| frame_clock::mark(15)).after(bevy::transform::TransformSystems::Propagate));
    app.add_systems(PostUpdate, (|_: &mut World| frame_clock::mark(16)).after(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
    app.add_systems(Last, |_: &mut World| frame_clock::mark(14));
    app.add_systems(SchedMark::Begin(0), || sched_begin(0));
    app.add_systems(SchedMark::End(0), || sched_end(0));
    app.add_systems(SchedMark::Begin(1), || sched_begin(1));
    app.add_systems(SchedMark::End(1), || sched_end(1));
    app.add_systems(SchedMark::Begin(2), || sched_begin(2));
    app.add_systems(SchedMark::End(2), || sched_end(2));
    app.add_systems(SchedMark::Begin(3), || sched_begin(3));
    app.add_systems(SchedMark::End(3), || sched_end(3));
    app.add_systems(SchedMark::Begin(4), || sched_begin(4));
    app.add_systems(SchedMark::End(4), || sched_end(4));
}

fn sched_report(frames: f64) -> String {
    let parts: Vec<String> = (0..5)
        .map(|i| format!("\"{}\":{:.4}", SCHED_NAMES[i], SCHED_MICROS[i].swap(0, std::sync::atomic::Ordering::Relaxed) as f64 / 1000.0 / frames))
        .collect();
    format!("{{{}}}", parts.join(","))
}

fn record_spike(world: &World, dt_ms: f64, sections: &[f64], sched: &[f64; 5]) {
    let frame = FRAME_INDEX.load(std::sync::atomic::Ordering::Relaxed);
    let lod = world.resource::<PlanetLodStats>();
    let veg = world.resource::<VegStreamStats>();
    let draws = world.resource::<SharedFrameStats>().snapshot().main.draws;
    let named: Vec<String> = (0..sections.len()).filter(|&i| sections[i] > 0.005).map(|i| format!("\"{}\":{:.3}", crate::frame_clock::NAMES[i], sections[i])).collect();
    let sched_named: Vec<String> = (0..5).map(|i| format!("\"{}\":{:.3}", SCHED_NAMES[i], sched[i])).collect();
    let entry = format!(
        "{{\"frame\":{},\"atMs\":{:.0},\"dtMs\":{:.1},\"lodSpawnedThisFrame\":{},\"lodTasksInFlight\":{},\"vegTasksInFlight\":{},\"vegQueued\":{:?},\"proxyMainDraws\":{},\"sectionsMs\":{{{}}},\"schedMs\":{{{}}}}}",
        frame, js_sys::Date::now(), dt_ms, lod.spawned_this_frame, lod.tasks_in_flight, veg.tasks_in_flight, veg.queued_chunks, draws, named.join(","), sched_named.join(",")
    );
    if let Ok(mut spikes) = SPIKES.lock() {
        if spikes.len() >= 32 {
            spikes.remove(16);
        }
        spikes.push(entry);
    }
}


fn veg_entries_report(world: &World) -> String {
    let entries = world.get_resource::<crate::planet_veg::gpu::cull::VegWitness>().map(|witness| {
        let kinds = ["tree", "rock", "grass"];
        kinds.iter().enumerate().map(|(i, name)| format!("\"{}\":{}", name, witness.entries[i].load(std::sync::atomic::Ordering::SeqCst))).collect::<Vec<_>>().join(",")
    }).unwrap_or_default();
    let instances = world.get_resource::<crate::planet_veg::gpu::store::VegFrame>().map(|frame| format!("{:?}", frame.instance_counts)).unwrap_or_else(|| "null".to_string());
    let nonempty = world.get_resource::<crate::planet_veg::gpu::cull::VegWitness>().map(|witness| (0..3).map(|i| witness.nonempty[i].load(std::sync::atomic::Ordering::SeqCst).to_string()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let slot_instances = world.get_resource::<crate::planet_veg::gpu::cull::VegWitness>().map(|witness| (0..3).map(|i| witness.slot_instances[i].load(std::sync::atomic::Ordering::SeqCst).to_string()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let slot_triangles = world.get_resource::<crate::planet_veg::gpu::cull::VegWitness>().map(|witness| (0..3).map(|i| witness.slot_triangles[i].load(std::sync::atomic::Ordering::SeqCst).to_string()).collect::<Vec<_>>().join(",")).unwrap_or_default();
    let issued = world.get_resource::<crate::planet_veg::gpu::cull::VegWitness>().map(|witness| witness.draws.load(std::sync::atomic::Ordering::SeqCst)).unwrap_or(0);
    format!("{{{},\"instances\":{},\"nonEmpty\":[{}],\"slotInstances\":[{}],\"slotTriangles\":[{}],\"issued\":{}}}", entries, instances, nonempty, slot_instances, slot_triangles, issued)
}

fn spikes_report() -> String {
    let mut spikes = SPIKES.lock().map(|spikes| spikes.clone()).unwrap_or_default();
    spikes.insert(0, format!("{{\"count\":{}}}", spikes.len()));
    format!("[{}]", spikes.join(","))
}

#[derive(Resource, Clone, Copy, Default)]
struct VegBatchFlag(bool);

fn atlas_flag_on() -> bool {
    query_value("atlas").as_deref() != Some("0")
}

fn vegbatch_flag_on() -> bool {
    query_value("vegbatch").as_deref() == Some("1")
}

fn publish_flags_at_start() {
    publish_status_attribute("data-flags", &format!("{{\"atlas\":{},\"vegbatch\":{}}}", atlas_flag_on(), vegbatch_flag_on()));
}

fn instanced_report(world: &World) -> String {
    let Some(table) = world.get_resource::<crate::planet_lod::atlas::InstanceTable>() else { return "null".to_string() };
    let per_level: Vec<(u8, usize)> = table.level_counts().collect();
    let draws = per_level.len();
    let instances: usize = per_level.iter().map(|(_, count)| count).sum();
    let levels = per_level.iter().map(|(level, count)| format!("\"{}\":{}", level, count)).collect::<Vec<_>>().join(",");
    format!("{{\"unculledLevels\":{},\"instances\":{},\"perLevel\":{{{}}}}}", draws, instances, levels)
}

fn publish_planet_status(world: &mut World) {
    let frame_index = FRAME_INDEX.load(std::sync::atomic::Ordering::Relaxed);
    let reasons = {
        let shared = world.resource::<FrameUnsettled>();
        if shared.frame == frame_index && frame_index > 0 { shared.reasons.clone() } else { unsettled(world) }
    };
    publish_status_attribute("data-unsettled", &reasons.join(","));
    let render = world.resource::<SharedFrameStats>().snapshot();
    let publish_index = PUBLISH_COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    if publish_index < 24 || render.cpu_ms.unwrap_or(0.0) > 40.0 {
        if let Ok(mut frames) = STARTUP_FRAMES.lock() {
            if frames.len() < 32 {
                frames.push(format!("{{\"n\":{},\"atMs\":{:.0},\"sim\":{:.2},\"launch\":{:.2},\"draw\":{:.2},\"cpu\":{:.2}}}", publish_index, js_sys::Date::now(), render.sim_ms.unwrap_or(-1.0), render.launch_ms.unwrap_or(-1.0), render.draw_ms.unwrap_or(-1.0), render.cpu_ms.unwrap_or(-1.0)));
            }
        }
    }
    crate::frame_clock::record_counts(render.main.draws, render.main.triangles, render.shadow.draws);
    crate::frame_clock::record_render([render.sim_ms, render.launch_ms, render.draw_ms, render.cpu_ms, Some(bevy::render::renderer::last_present_ms())]);
    if let Some(report) = crate::frame_clock::window_report(60) {
        publish_status_attribute("data-frame-sections", &report);
        publish_status_attribute("data-frame-render", &crate::frame_clock::render_report());
        publish_status_attribute("data-planet-state", &planet_state_json(world, &reasons));
        publish_status_attribute("data-frame-update", &crate::frame_clock::update_and_count_report(60.0));
        publish_status_attribute("data-startup", &startup_report());
        let stamp = [STARTUP_FRAMES.lock().map(|frames| frames.len()).unwrap_or(0), SCHED_TIMELINE.lock().map(|timeline| timeline.len()).unwrap_or(0), RENDER_TIMELINE.lock().map(|timeline| timeline.len()).unwrap_or(0), crate::planet_lod::yield_slice::build_timeline_len()];
        if STARTUP_FRAMES_STAMP.replace(stamp) != stamp {
            let startup_frames = STARTUP_FRAMES.lock().map(|frames| frames.join(",")).unwrap_or_default();
            let timeline = [SCHED_TIMELINE.lock().map(|timeline| timeline.join(",")).unwrap_or_default(), RENDER_TIMELINE.lock().map(|timeline| timeline.join(",")).unwrap_or_default()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(",");
            publish_status_attribute("data-startup-frames", &format!("[{}]", [startup_frames, timeline, crate::planet_lod::yield_slice::build_timeline()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(",")));
        }
        if let Some(shore) = world.get_resource::<planet_shore::ShoreState>() {
            publish_status_attribute("data-shore", &format!("{{\"stage\":\"{}\",\"strength\":{:.2},\"drawn\":{},\"watched\":{}}}", shore.stage, shore.strength, shore.drawn, shore.watched));
        }
        publish_status_attribute("data-pump", &crate::planet_lod::yield_slice::pump_report());
        publish_status_attribute("data-sched", &sched_report(60.0));
        publish_status_attribute("data-veg", &veg_entries_report(world));
        publish_status_attribute("data-instanced", &instanced_report(world));
        if let Some(stats) = world.get_resource::<crate::planet_lod::atlas_render::AtlasCullStats>() {
            let range_json = |range: Option<(u32, u32)>| range.map_or("null".to_string(), |(lo, hi)| format!("[{lo},{hi}]"));
            let main_range = range_json(crate::planet_lod::atlas_render::take_range(&stats.main_levels));
            let cascade_range = range_json(crate::planet_lod::atlas_render::take_range(&stats.cascade_levels));
            let main_draws = range_json(crate::planet_lod::atlas_render::take_range(&stats.main_draws));
            let cascade_draws = range_json(crate::planet_lod::atlas_render::take_range(&stats.cascade_draws));
            let cascade_visible = range_json(crate::planet_lod::atlas_render::take_range(&stats.cascade_visible));
            publish_status_attribute("data-atlas-cull", &format!("{{\"hasView\":{},\"total\":{},\"visible\":{},\"mainLevels\":{},\"cascadeLevels\":{},\"mainDraws\":{},\"cascadeDraws\":{},\"cascadeVisible\":{},\"gridIndices\":{}}}", stats.has_view.load(std::sync::atomic::Ordering::SeqCst), stats.total.load(std::sync::atomic::Ordering::SeqCst), stats.visible.load(std::sync::atomic::Ordering::SeqCst), main_range, cascade_range, main_draws, cascade_draws, cascade_visible, stats.grid_indices.load(std::sync::atomic::Ordering::SeqCst)));
        }
        publish_status_attribute("data-spikes", &spikes_report());
    }
    publish_status_attribute("data-tree-bake", &world.resource::<TreesWitness>().bake_state.lock().unwrap());
    if let Some(refusal) = world.resource::<TreesWitness>().refusal.lock().unwrap().as_ref() {
        publish_status_attribute("data-tree-refusal", &format!("{}: {}", refusal.name, refusal.message));
    }
}

thread_local! {
    static STARTUP_FRAMES_STAMP: std::cell::Cell<[usize; 4]> = const { std::cell::Cell::new([usize::MAX; 4]) };
}

fn spawn_clear_only(mut commands: Commands) {
    let camera = commands.spawn((Camera3d::default(), Transform::from_xyz(0.0, 0.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y))).id();
    if query_value("clusters").as_deref() == Some("cpu") {
        commands.entity(camera).insert(crate::planet_sky::light::DIRECTIONAL_ONLY_CLUSTERS);
    }
}

fn clear_only_cpu_clusters(settings: Option<ResMut<bevy::light::cluster::GlobalClusterSettings>>) {
    if let Some(mut settings) = settings {
        settings.gpu_clustering = None;
    }
}
