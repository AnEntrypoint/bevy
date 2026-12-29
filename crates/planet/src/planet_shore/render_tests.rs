use super::bed::{BedFill, BedJob, BedOutcome, SandChunks, build_bed};
use super::chart::{Anchor, CellRect, HALF_M, Seat};
use super::gpu::{DRIVE_SHADER, FIELDS, SIM_SHADER, ShoreAssets, ShoreFrame, ShoreParams, ShoreReport, ShoreTier, ShoreUploads};
use super::material::{CUT_SHADER, CutSea, SHEET_SHADER, SPRAY_SHADER, SheetLook, ShoreDrawn, ShoreSheetMaterial, fit, sheet_material};
use super::window::{bed_writes, nowhere};
use super::{ShorePipelinePlugin, ShorePlugin, ShoreState, material};
use crate::height::{HashVersion, Planet, PlanetConfig};
use crate::offscreen::{FOV_Y, Frame, HEIGHT, SKY_COLOUR, SKY_TEXEL, WIDTH, add_target, capture, headless_app, image_stats, mean_change, pump, render_lock, spawn_view, texel, write_png};
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_lod::quadtree::{QuadtreeConfig, select_leaves};
use crate::planet_lod::stream::SelectedLeaves;
use crate::planet_veg::gpu::draw::FrozenAnimation;
use crate::planet_water::leaves::LandCache;
use crate::planet_water::surface::{WaterFrame, WaterMaterial, WaterMaterialHandle, WaterParams, WaterParamsBuffer, WaterPipelinePlugin, WaterPlugin, build_water, framed, water_mesh_asset};
use crate::planet_water::waves::shipped_sea_height_mean;
use crate::planet_water::world_clock::WorldClockNow;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::math::{DVec2, DVec3};
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{BindGroupLayoutDescriptor, BindingType, BufferBindingType, PipelineCache, PipelineDescriptor, ShaderStages, TextureFormat};
use bevy::tasks::block_on;
use bevy::time::TimeUpdateStrategy;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const RADIUS: f64 = 63_600.0;
const TIER: ShoreTier = ShoreTier::Low;
const EYE_M: f64 = 6.0;
const PITCH_DEG: f64 = 16.0;
const SEEN_LEVELS: u8 = 6;
const SIM_FRAMES: u64 = 180;
const SEA_IN_VIEW: f64 = 0.3;
const OPENED_MOST: f64 = 0.02;
const PAGE_PATIENCE: Duration = Duration::from_secs(420);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sea {
    Far,
    CutOnly,
    Sheet { strength: f32, frames: u64 },
}

fn planet() -> Arc<Planet> {
    static PLANET: OnceLock<Arc<Planet>> = OnceLock::new();
    PLANET
        .get_or_init(|| {
            let config = PlanetConfig { seed: 1337, hpf_res: 128, hash: HashVersion::Integer, relief_scale: None, anchor_dir: [0.0, 1.0, 0.0], radius: RADIUS, carves: Vec::new() };
            Arc::new(Planet::new(&config))
        })
        .clone()
}

fn waterline() -> DVec3 {
    let planet = planet();
    let height = |dir: DVec3| planet.height(dir.to_array(), RADIUS);
    let around = |n: i32| DVec3::new((f64::from(n) * 0.7).sin(), (f64::from(n) * 0.31).cos(), (f64::from(n) * 1.3).cos()).normalize();
    let mut wet = (0..2000).map(around).find(|dir| height(*dir) < -5.0).expect("the planet has a sea");
    let mut dry = (0..2000).map(around).find(|dir| height(*dir) > 5.0 && dir.dot(wet) > -0.9).expect("the planet has land");
    while (wet - dry).length() * RADIUS > 0.01 {
        let middle = (wet + dry).normalize();
        if height(middle) < 0.0 { wet = middle } else { dry = middle }
    }
    wet
}

fn seaward(dir: DVec3) -> DVec3 {
    let (planet, around) = (planet(), Anchor::at(dir));
    let downhill = (0..32).fold(DVec3::ZERO, |sum, n| {
        let angle = f64::from(n) * std::f64::consts::TAU / 32.0;
        let heading = DVec2::new(angle.cos(), angle.sin());
        [5.0, 10.0, 20.0, 40.0].iter().fold(sum, |sum, reach| {
            let height = planet.height(around.dir(heading * *reach, RADIUS).to_array(), RADIUS).clamp(-6.0, 6.0);
            sum - (around.east * heading.x + around.north * heading.y) * height
        })
    });
    downhill.normalize()
}

fn lookout() -> (DVec3, Frame) {
    let dir = waterline();
    let (heading, pitch) = (seaward(dir), PITCH_DEG.to_radians());
    let frame = Frame { forward: heading * pitch.cos() - dir * pitch.sin(), up: heading * pitch.sin() + dir * pitch.cos(), ..Frame::above(dir, RADIUS, EYE_M, PITCH_DEG) };
    (dir, frame)
}

fn quadtree() -> QuadtreeConfig {
    QuadtreeConfig { max_level: 13, ..QuadtreeConfig::reference(RADIUS, f64::from(HEIGHT), FOV_Y) }
}

fn far_sea() -> Image {
    let far = picture(Sea::Far);
    let covered = image_stats(&far).covered;
    assert!(covered > SEA_IN_VIEW, "the camera looks at land: the far sea fills only {covered} of the picture");
    far
}

fn opened_share(far: &Image, shore: &Image) -> f64 {
    let opened = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| texel(far, x, y) != SKY_TEXEL && texel(shore, x, y) == SKY_TEXEL);
    opened.count() as f64 / f64::from(WIDTH * HEIGHT)
}

fn shallow_fill(seat: Seat) -> (BedFill, DVec2) {
    let job = BedJob { seat, rects: vec![CellRect::window(seat.origin, seat.size)], radius: RADIUS, tide_m: 0.0, sand: SandChunks::default(), obstacles: Arc::default(), coast: None };
    let BedOutcome::Filled { mut fills, inward, .. } = block_on(build_bed(planet(), job, LandCache::default())).0 else { panic!("the seat is on the waterline") };
    let mut fill = fills.remove(0);
    for texel in &mut fill.texels {
        texel[0] = texel[0].min(0.5);
        texel[2] = texel[2].min(0.5);
    }
    (fill, inward)
}

fn fit_all(app: &mut App) {
    app.world_mut().resource_scope(|world, mut assets: Mut<ShoreAssets>| {
        let mut images = world.resource_mut::<Assets<Image>>();
        for grown in 1..=FIELDS {
            assert_eq!(fit(true, &mut assets, &mut images), grown == FIELDS, "one texture is made per call");
            assert_eq!(assets.held(), grown);
        }
    });
    show_fields(app);
    wait_fitted(app, TIER.cells());
}

fn show_fields(app: &mut App) {
    let world = app.world_mut();
    let look = sheet_material(world.resource::<WaterParamsBuffer>().handle.clone(), world.resource::<ShoreAssets>());
    let sheet = world.resource::<SheetLook>().0.id();
    let _ = world.resource_mut::<Assets<ShoreSheetMaterial>>().insert(sheet, look);
}

fn wait_fitted(app: &mut App, cells: u32) {
    let report = app.world().resource::<ShoreReport>().clone();
    for _ in 0..200 {
        if report.0.fitted.load(Ordering::Relaxed) == cells {
            return;
        }
        pump(app);
    }
    panic!("the renderer never bound textures of {cells} cells");
}

fn picture(sea: Sea) -> Image {
    let _serial = render_lock();
    let (mut app, target) = staged(sea);
    let image = capture(&mut app, target, &format!("{sea:?}"));
    write_png(&image, &format!("shore-{}", match sea { Sea::Far => "far", Sea::CutOnly => "cut", Sea::Sheet { frames: 0, .. } => "seam", Sea::Sheet { .. } => "swash" }));
    image
}

fn staged(sea: Sea) -> (App, Handle<Image>) {
    let (dir, frame) = lookout();
    staged_from(sea, dir, frame)
}

fn staged_from(sea: Sea, dir: DVec3, frame: Frame) -> (App, Handle<Image>) {
    let mut app = headless_app();
    app.add_plugins(WaterPipelinePlugin);
    if sea != Sea::Far {
        app.add_plugins(ShorePipelinePlugin { tier: TIER });
    }
    let origin = FloatingOrigin { position: frame.position };
    app.insert_resource(origin);
    app.finish();
    app.cleanup();
    app.update();
    let leaves = select_leaves(&quadtree(), frame.position, EYE_M);
    let mesh = build_water(&planet(), RADIUS, &leaves, frame.position);
    let mut params = framed(
        WaterParams::default(),
        &WaterFrame { centre: DVec3::ZERO, radius: RADIUS },
        &origin,
        Vec3::ZERO,
        (-frame.sun_to).as_vec3(),
        frame.position,
        Vec2::new(WIDTH as f32, HEIGHT as f32),
        &WorldClockNow::default(),
    );
    params.sea_mean = shipped_sea_height_mean(f64::from(params.choppy), f64::from(params.amp)).expect("the default sea ships its mean") as f32;
    app.world_mut().resource_mut::<WaterParamsBuffer>().write(params);
    let mesh = app.world_mut().resource_mut::<Assets<Mesh>>().add(water_mesh_asset(mesh));
    let drawn = (Mesh3d(mesh), Transform::IDENTITY, NoFrustumCulling);
    match sea {
        Sea::Far => {
            let far = app.world().resource::<WaterMaterialHandle>().0.clone();
            app.world_mut().spawn((drawn, MeshMaterial3d(far)));
        }
        _ => {
            let cut: Handle<material::CutSeaMaterial> = app.world().resource::<CutSea>().0.clone();
            app.world_mut().spawn((drawn, MeshMaterial3d(cut)));
        }
    }
    let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
    spawn_view(&mut app, &target, SKY_COLOUR, &frame, 1.0);
    if sea == Sea::CutOnly {
        let sheets: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<ShoreDrawn>>().iter(app.world()).collect();
        for sheet in sheets {
            app.world_mut().despawn(sheet);
        }
    }
    if sea != Sea::Far {
        fit_all(&mut app);
        let seat = Seat::at(dir, TIER.cells() as i32);
        let (fill, inward) = shallow_fill(seat);
        app.world_mut().resource_mut::<ShoreUploads>().0 = bed_writes(&fill, seat.size);
        let (strength, frames) = if let Sea::Sheet { strength, frames } = sea { (strength, frames) } else { (0.0, 0) };
        let steps = TIER.most_steps();
        let mut shown = ShoreParams {
            centre_in_render: origin.to_local(dir * RADIUS),
            half_m: HALF_M as f32,
            east: seat.anchor.east.as_vec3(),
            cell_m: TIER.cell_m() as f32,
            north: seat.anchor.north.as_vec3(),
            strength,
            up: seat.anchor.up.as_vec3(),
            radius: RADIUS as f32,
            origin: seat.origin,
            previous_origin: nowhere(seat.origin, seat.size),
            inward: inward.as_vec2(),
            size: seat.size,
            covers: 1.0,
            step_s: TIER.step_s() as f32,
            frame_s: (f64::from(steps) * TIER.step_s()) as f32,
            spray_gain: TIER.spray_gain(),
            ..default()
        };
        for _ in 0..8 {
            pump(&mut app);
        }
        for serial in 1..=frames {
            app.insert_resource(ShoreFrame { params: shown, steps, serial, ..default() });
            pump(&mut app);
            shown.previous_origin = seat.origin;
            shown.time += shown.frame_s;
            shown.seed += 1;
        }
        app.insert_resource(ShoreFrame { params: shown, steps: 0, serial: frames, ..default() });
    }
    (app, target)
}

fn row_red(image: &Image, row: u32) -> f64 {
    (0..WIDTH).map(|x| f64::from(texel(image, x, row)[0])).sum::<f64>() / f64::from(WIDTH)
}

#[test]
fn from_below_the_sheet_opens_a_window_to_the_sky_and_is_water_around_it() {
    const UNDER_M: f64 = 1.0;
    const OUT_M: f64 = 25.0;
    let _serial = render_lock();
    let (dir, ahead) = lookout();
    let heading = seaward(dir);
    let under = (dir * RADIUS + heading * OUT_M).normalize();
    let level = (heading - under * heading.dot(under)).normalize();
    let pitch = 42f64.to_radians();
    let frame = Frame { position: under * (RADIUS - UNDER_M), forward: level * pitch.cos() + under * pitch.sin(), up: under * pitch.cos() - level * pitch.sin(), ..ahead };
    let (mut app, target) = staged_from(Sea::Sheet { strength: 1.0, frames: 60 }, dir, frame);
    let image = capture(&mut app, target, "below the sheet");
    write_png(&image, "shore-below");
    let (overhead, aside) = (row_red(&image, HEIGHT / 16), row_red(&image, HEIGHT * 15 / 16));
    assert!(overhead > aside * 2.0, "from below the sheet is a slab: the sky shows {overhead} overhead and {aside} aside");
}

fn changed_share(a: &Image, b: &Image) -> f64 {
    let changed = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| {
        let (a, b) = (texel(a, x, y), texel(b, x, y));
        (0..3).any(|channel| a[channel].abs_diff(b[channel]) > SEEN_LEVELS)
    });
    changed.count() as f64 / f64::from(WIDTH * HEIGHT)
}

#[test]
fn a_sheet_without_strength_draws_the_far_sea_it_replaced() {
    let far = far_sea();
    let hole = changed_share(&far, &picture(Sea::CutOnly));
    assert!(hole > 0.05, "the window is out of view: only {hole} of the picture was cut");
    let sheet = picture(Sea::Sheet { strength: 0.0, frames: 0 });
    let seam = changed_share(&far, &sheet);
    assert!(seam < 0.01, "{seam} of the picture shows where the sheet begins");
    assert!(mean_change(&far, &sheet) < 0.004);
}

#[test]
fn the_running_shore_is_drawn_and_leaves_no_hole() {
    let far = far_sea();
    let shore = picture(Sea::Sheet { strength: 1.0, frames: SIM_FRAMES });
    assert!(changed_share(&far, &shore) > 0.02, "the kernels changed nothing in the picture");
    let opened = opened_share(&far, &shore);
    assert!(opened < OPENED_MOST, "{opened} of the picture is a hole in the sea");
    let holes = (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))).filter(|&(x, y)| {
        let [r, g, b, _] = texel(&shore, x, y);
        [r, g, b] == [0, 0, 0]
    });
    assert!(holes.count() < 20, "black pixels in the shore");
}

#[derive(Clone, Copy, Debug, Default)]
struct Bound {
    sampled: u32,
    stored: u32,
    samplers: u32,
    storage: u32,
    uniform: u32,
}

const WEB_LIMITS: Bound = Bound { sampled: 16, stored: 4, samplers: 16, storage: 8, uniform: 12 };

fn bound(layout: &[BindGroupLayoutDescriptor], stage: ShaderStages) -> Bound {
    let mut sum = Bound::default();
    for entry in layout.iter().flat_map(|group| &group.entries).filter(|entry| entry.visibility.contains(stage)) {
        match entry.ty {
            BindingType::Texture { .. } => sum.sampled += 1,
            BindingType::StorageTexture { .. } => sum.stored += 1,
            BindingType::Sampler(_) => sum.samplers += 1,
            BindingType::Buffer { ty: BufferBindingType::Uniform, .. } => sum.uniform += 1,
            BindingType::Buffer { ty: BufferBindingType::Storage { .. }, .. } => sum.storage += 1,
            _ => {}
        }
    }
    sum
}

#[test]
fn every_shore_pipeline_stays_inside_the_default_limits_of_webgpu() {
    let _serial = render_lock();
    let (mut app, target) = staged(Sea::Sheet { strength: 1.0, frames: 2 });
    capture(&mut app, target, "limits");
    let cache = app.sub_app(RenderApp).world().resource::<PipelineCache>();
    let mut seen = Vec::new();
    for pipeline in cache.pipelines() {
        let (shader, layout, stages) = match &pipeline.descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(descriptor) => (&descriptor.vertex.shader, &descriptor.layout, vec![ShaderStages::VERTEX, ShaderStages::FRAGMENT]),
            PipelineDescriptor::ComputePipelineDescriptor(descriptor) => (&descriptor.shader, &descriptor.layout, vec![ShaderStages::COMPUTE]),
            PipelineDescriptor::MeshPipelineDescriptor(_) => continue,
        };
        let Some(name) = [(CUT_SHADER, "cut"), (SHEET_SHADER, "sheet"), (SPRAY_SHADER, "spray"), (SIM_SHADER, "sim"), (DRIVE_SHADER, "drive")].into_iter().find(|(held, _)| held == shader).map(|(_, name)| name) else {
            continue;
        };
        assert!(layout.len() <= 4, "{name} has {} bind groups", layout.len());
        for stage in stages {
            let used = bound(layout, stage);
            println!("{name} {stage:?} {used:?}");
            let fits = used.sampled <= WEB_LIMITS.sampled && used.stored <= WEB_LIMITS.stored && used.samplers <= WEB_LIMITS.samplers && used.storage <= WEB_LIMITS.storage && used.uniform <= WEB_LIMITS.uniform;
            assert!(fits, "{name} {stage:?} binds {used:?}, WebGPU promises {WEB_LIMITS:?}");
        }
        seen.push(name);
    }
    for name in ["cut", "sheet", "spray", "sim", "drive"] {
        assert!(seen.contains(&name), "no {name} pipeline was queued");
    }
}

#[test]
fn the_textures_are_freed_away_from_a_coast_and_come_back() {
    let _serial = render_lock();
    let (mut app, target) = staged(Sea::Sheet { strength: 1.0, frames: 2 });
    let hide = |app: &mut App, shown: Visibility| {
        let mut drawn = app.world_mut().query_filtered::<&mut Visibility, With<ShoreDrawn>>();
        for mut visibility in drawn.iter_mut(app.world_mut()) {
            *visibility = shown;
        }
    };
    hide(&mut app, Visibility::Hidden);
    app.world_mut().resource_scope(|world, mut assets: Mut<ShoreAssets>| {
        assert!(fit(false, &mut assets, &mut world.resource_mut::<Assets<Image>>()));
        assert_eq!(assets.held(), 0);
    });
    show_fields(&mut app);
    wait_fitted(&mut app, 0);
    for _ in 0..8 {
        pump(&mut app);
    }
    fit_all(&mut app);
    hide(&mut app, Visibility::Inherited);
    capture(&mut app, target, "after the textures came back");
}

fn page(with_shore: bool) -> (App, Handle<Image>) {
    let (_, frame) = lookout();
    let config = quadtree();
    let keys = select_leaves(&config, frame.position, EYE_M).into_iter().collect();
    let mut app = headless_app();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)));
    app.add_plugins(WaterPlugin { planet: planet(), config, centre: DVec3::ZERO });
    app.insert_resource(FloatingOrigin { position: frame.position });
    app.insert_resource(SelectedLeaves { keys, camera: frame.position, generation: 1, staged: false });
    if with_shore {
        app.add_plugins(ShorePlugin { planet: planet(), centre: DVec3::ZERO, radius: RADIUS, tier: TIER });
    }
    app.finish();
    app.cleanup();
    let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
    spawn_view(&mut app, &target, SKY_COLOUR, &frame, 1.0);
    (app, target)
}

fn far_seas(app: &mut App) -> usize {
    app.world_mut().query::<&MeshMaterial3d<WaterMaterial>>().iter(app.world()).count()
}

fn cut_seas(app: &mut App) -> usize {
    app.world_mut().query_filtered::<&MeshMaterial3d<material::CutSeaMaterial>, Without<material::CutSeaProbe>>().iter(app.world()).count()
}

fn pump_until(app: &mut App, waiting_for: &str, done: impl Fn(&mut App) -> bool) {
    let began = Instant::now();
    while !done(app) {
        let state = app.world().get_resource::<ShoreState>().copied();
        assert!(began.elapsed() < PAGE_PATIENCE, "{waiting_for} never came: {state:?}");
        pump(app);
        if state.is_none_or(|state| state.strength == 0.0) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn the_plugins_of_the_page_bring_the_shore_up_by_themselves() {
    let _serial = render_lock();
    let far = {
        let (mut app, target) = page(false);
        app.insert_resource(FrozenAnimation);
        pump_until(&mut app, "the far sea", |app| far_seas(app) == 1);
        capture(&mut app, target, "page far")
    };
    let covered = image_stats(&far).covered;
    assert!(covered > SEA_IN_VIEW, "the far sea fills only {covered} of the picture");
    let (mut app, target) = page(true);
    pump_until(&mut app, "the shore", |app| app.world().resource::<ShoreState>().strength >= 1.0 && cut_seas(app) == 1);
    let state = *app.world().resource::<ShoreState>();
    assert!(state.drawn && state.watched, "{state:?}");
    assert_eq!(far_seas(&mut app), 0, "the far sea still draws over the shore");
    let mut drawn = app.world_mut().query_filtered::<&Visibility, With<ShoreDrawn>>();
    assert!(drawn.iter(app.world()).all(|visibility| *visibility == Visibility::Inherited));
    assert!(app.world().resource::<ShoreReport>().0.frames.load(Ordering::Relaxed) > 30, "the kernels hardly ran");
    app.insert_resource(FrozenAnimation);
    let shore = capture(&mut app, target, "page shore");
    write_png(&far, "shore-page-far");
    write_png(&shore, "shore-page");
    let changed = changed_share(&far, &shore);
    assert!(changed > 0.02, "the shore says it is shown but changed only {changed} of the picture");
    let opened = opened_share(&far, &shore);
    assert!(opened < OPENED_MOST, "{opened} of the picture is a hole in the sea");
}
