use super::*;
use crate::offscreen::{headless_app, render_lock};
use bevy::math::DVec3;
use bevy::render::render_resource::{
    BindGroupDescriptor, BindGroupEntry, BufferInitDescriptor, CommandEncoderDescriptor, ComputePassDescriptor, MapMode, PipelineCompilationOptions, PollType, RawComputePipelineDescriptor,
    ShaderModuleDescriptor, ShaderSource,
};
use jayzee_world::clock::WorldClock;
use jayzee_world::place::Place;
use jayzee_world::sea::{FACES, RADIUS_M};
use jayzee_world::weather::Front;

const SWAY_BOUND: f64 = 2e-3;
const CASES: usize = 96;

pub(crate) fn validate(name: &str, source: &str) -> naga::Module {
    crate::wgsl_check::assert_browser_accepts(name, source);
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|error| panic!("{name}: {error:?}"));
    module
}

fn moment(kind: u8, tick: u64, fraction: f64) -> WorldClockNow {
    WorldClockNow { clock: WorldClock { seed: 1337, tick }, fraction, front: Front::steady(kind) }
}

fn place_at(direction: DVec3, day_fraction: f64) -> AirPlace {
    AirPlace { anchor: Vec3::ZERO, centre: (direction * -RADIUS_M).as_vec3(), radius_m: RADIUS_M as f32, sun: direction.as_vec3(), day_fraction, under_m: 0.0 }
}

fn word(air: &PlanetAir, at: usize) -> f32 {
    f32::from_bits(air.words[at])
}

#[test]
fn the_shared_air_validates_and_its_uniform_has_the_shaders_size() {
    let module = validate("air", &source(0, 0));
    let (_, uniform) = module.global_variables.iter().find(|(_, variable)| variable.name.as_deref() == Some("air")).unwrap();
    let mut layouter = naga::proc::Layouter::default();
    layouter.update(module.to_ctx()).unwrap();
    assert_eq!(layouter[uniform.ty].size as usize, AIR_WORDS * 4);
}

#[test]
fn both_skies_validate_and_the_plain_one_knows_nothing_of_the_air() {
    let (plain, living) = (super::super::sky::sky_source(false), super::super::sky::sky_source(true));
    validate("plain sky", &plain);
    validate("living sky", &living);
    assert!(!plain.contains("air.") && !plain.contains("air_") && !plain.contains("#ifdef") && living.contains("fn air_clouds"));
}

fn cloud_text() -> String {
    let living = variant(include_str!("../../../../../assets/shaders/planet/atmosphere_sky.wgsl"), true);
    let clouds = living.split("const AIR_MARCH_STEPS").nth(1).unwrap().split("fn air_stars").next().unwrap();
    format!(
        "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\nconst AIR_MARCH_STEPS{clouds}\n@compute @workgroup_size(1) fn look(@builtin(global_invocation_id) id: vec3<u32>) {{ let seen = air_clouds(normalize(cases[id.x].xyz), vec3<f32>(1.0), vec3<f32>(0.5)); cases[id.x] = vec4<f32>(seen.light, seen.through); }}\n",
        source(0, 0)
    )
}

const CLOUD_VIEW: (usize, usize) = (256, 24);

fn cloud_rays() -> Vec<[f32; 4]> {
    let pixel = 2.0 * (22.5f32).to_radians().tan() / 430.0;
    let (across, down) = CLOUD_VIEW;
    (0..across * down).map(|at| [(at % across) as f32 * pixel - 0.25, 0.3 + (at / across) as f32 * 12.0 * pixel, -1.0, 0.0]).collect()
}

fn cloud_through(text: &str, kind: u8, tick: u64) -> Vec<f32> {
    let air = planet_air(&moment(kind, tick, 0.0), &place_at(DVec3::Y, 0.4), false, AirLook::default());
    on_the_gpu(text, "look", &air, &cloud_rays()).iter().map(|shown| shown[3]).collect()
}

#[test]
fn a_fair_sky_has_clouds_with_edges_not_smears() {
    let _guard = render_lock();
    let text = cloud_text();
    let steepest = [9_000, 60_000, 150_000]
        .iter()
        .flat_map(|tick| cloud_through(&text, 0, *tick).chunks(CLOUD_VIEW.0).flat_map(|row| row.windows(2).map(|two| (two[1] - two[0]).abs()).collect::<Vec<_>>()).collect::<Vec<_>>())
        .fold(0.0f32, f32::max);
    assert!(steepest > 0.07, "the steepest cloud edge changes by {steepest} over a pixel");
}

#[test]
fn a_yellow_horizon_turns_pale_by_day_and_keeps_its_colour_at_sunset() {
    let _guard = render_lock();
    let sky = include_str!("../../../../../assets/shaders/planet/atmosphere_sky.wgsl");
    assert!(!variant(sky, false).contains("air_paled"));
    let living = variant(sky, true);
    let paled = living.split("const AIR_PALE:").nth(1).unwrap().split("fn air_sky(").next().unwrap();
    let text = format!(
        "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\nconst AIR_PALE:{paled}\n@compute @workgroup_size(1) fn look(@builtin(global_invocation_id) id: vec3<u32>) {{ let one = cases[id.x]; cases[id.x] = vec4<f32>(air_paled(one.xyz, one.w), air.amount); }}\n",
        source(0, 0)
    );
    let (yellow, blue) = ([1.1, 0.9, 0.02], [0.2, 0.4, 0.8]);
    let cases = [[yellow[0], yellow[1], yellow[2], 0.7], [blue[0], blue[1], blue[2], 0.7], [yellow[0], yellow[1], yellow[2], 0.08]];
    let air = planet_air(&moment(0, 9_000, 0.0), &place_at(DVec3::Y, 0.4), false, AirLook::default());
    let shown = on_the_gpu(&text, "look", &air, &cases);
    let noon = shown[0];
    assert!(noon[2] > noon[0] * 0.7 && noon[0] > noon[2], "the midday horizon is {noon:?}");
    for at in [1, 2] {
        assert!((0..3).all(|channel| (shown[at][channel] - cases[at][channel]).abs() < 1e-5), "case {at}: {:?} from {:?}", shown[at], cases[at]);
    }
}

#[test]
fn neighbouring_pixels_see_the_same_cloud() {
    let _guard = render_lock();
    let text = cloud_text();
    let across = CLOUD_VIEW.0;
    let mut widest = 0.0f32;
    for (kind, tick) in [(1, 9_000), (1, 60_000), (2, 9_000), (2, 60_000), (2, 150_000)] {
        let through = cloud_through(&text, kind, tick);
        let (low, high) = through.iter().fold((1.0f32, 0.0f32), |(low, high), value| (low.min(*value), high.max(*value)));
        widest = widest.max(high - low);
        let ripple = through.chunks(across).flat_map(|row| row.windows(3)).map(|three| (three[0] - 2.0 * three[1] + three[2]).abs()).fold(0.0, f32::max);
        assert!(ripple < 0.06, "weather {kind} at {tick}: one pixel stands out from both its neighbours by {ripple}");
    }
    assert!(widest > 0.3, "no cloud edge in any view: {widest}");
}

#[test]
fn a_variant_keeps_foreign_conditions_and_picks_its_own_side() {
    let text = "a\n#ifdef VEG_LIVING\nb\n#ifdef OTHER\nc\n#endif\n#else\nd\n#endif\n#ifdef OTHER\ne\n#endif\n";
    assert_eq!(variant(text, true), "a\nb\n#ifdef OTHER\nc\n#endif\n#ifdef OTHER\ne\n#endif\n");
    assert_eq!(variant(text, false), "a\nd\n#ifdef OTHER\ne\n#endif\n");
}

#[test]
fn the_shaders_faces_are_the_worlds() {
    let table = AIR_SOURCE.split("array<vec3<f32>, 18>(").nth(1).unwrap().split(");").next().unwrap();
    let numbers: Vec<f64> = table.replace("vec3<f32>(", "").split([',', ')', '\n', ' ']).filter_map(|part| part.parse().ok()).collect();
    assert_eq!(numbers, FACES.iter().flatten().flatten().copied().collect::<Vec<f64>>());
}

#[test]
fn players_at_the_same_tick_get_the_same_clouds_and_a_later_tick_moves_them() {
    let place = place_at(DVec3::new(0.3, 0.8, -0.5).normalize(), 0.4);
    let one = planet_air(&moment(2, 9000, 0.5), &place, false, AirLook::default());
    assert_eq!(one, planet_air(&moment(2, 9000, 0.5), &place, false, AirLook::default()));
    assert_ne!(one, planet_air(&moment(2, 9016, 0.5), &place, false, AirLook::default()));
}

#[test]
fn a_frozen_page_has_no_clouds_rain_haze_or_wetness() {
    let place = place_at(DVec3::Y, 0.4);
    let storm = moment(3, 4000, 0.0);
    let (moving, frozen) = (planet_air(&storm, &place, false, AirLook::default()), planet_air(&storm, &place, true, AirLook::default()));
    assert_eq!(word(&moving, 123), 1.0);
    assert!(word(&moving, 124) > 0.9);
    for at in [103, 123, 124, 126, 127] {
        assert_eq!(word(&frozen, at), 0.0, "word {at}");
    }
    assert_eq!(frozen.rain, 0.0);
}

#[test]
fn the_moon_stands_opposite_the_sun_at_night() {
    let up = DVec3::new(0.2, -0.7, 0.4).normalize();
    let upright = Quat::from_rotation_arc(Vec3::Y, up.as_vec3());
    let sun = upright * evaluate(0.0).direction.as_vec3();
    let air = planet_air(&moment(0, 100, 0.0), &AirPlace { sun, ..place_at(up, 0.0) }, false, AirLook::default());
    let moon = Vec3::new(word(&air, 104), word(&air, 105), word(&air, 106));
    assert!(moon.dot(up.as_vec3()) > 0.5 && moon.dot(sun) < -0.8);
    assert_eq!(word(&air, 107), 1.0);
}

pub(crate) fn on_the_gpu(text: &str, entry: &str, air: &PlanetAir, cases: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let mut app = headless_app();
    app.finish();
    app.cleanup();
    app.update();
    let world = app.sub_app(RenderApp).world();
    let (device, queue) = (world.resource::<RenderDevice>(), world.resource::<RenderQueue>());
    let module = device.wgpu_device().create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(text.into()) });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: PipelineCompilationOptions::default(),
        cache: None,
    });
    let bytes: Vec<u8> = air.words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let uniform = device.create_buffer_with_data(&BufferInitDescriptor { label: None, contents: &bytes, usage: BufferUsages::UNIFORM });
    let data: Vec<u8> = cases.iter().flatten().flat_map(|value| value.to_le_bytes()).collect();
    let storage = device.create_buffer_with_data(&BufferInitDescriptor { label: None, contents: &data, usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC });
    let staging = device.create_buffer(&BufferDescriptor { label: None, size: data.len() as u64, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
    let group = device.wgpu_device().create_bind_group(&BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() }, BindGroupEntry { binding: 1, resource: storage.as_entire_binding() }],
    });
    let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
    {
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: None, timestamp_writes: None });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(cases.len() as u32, 1, 1);
    }
    encoder.copy_buffer_to_buffer(&storage, 0, &staging, 0, data.len() as u64);
    queue.submit(std::iter::once(encoder.finish()));
    staging.slice(..).map_async(MapMode::Read, |result| result.unwrap());
    device.wgpu_device().poll(PollType::Wait { submission_index: None, timeout: None }).unwrap();
    let read = staging.slice(..).get_mapped_range().unwrap().to_vec();
    read.chunks_exact(16).map(|row| std::array::from_fn(|at| f32::from_le_bytes(row[at * 4..at * 4 + 4].try_into().unwrap()))).collect()
}

fn kernel(stiffness: f32) -> String {
    let [along, across] = sway::cycles(stiffness);
    format!(
        "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n@compute @workgroup_size(1) fn lean(@builtin(global_invocation_id) id: vec3<u32>) {{ let one = cases[id.x]; let lean = air_sway(one.xyz, vec2<u32>({along}u, {across}u), one.w, {stiffness:?}); cases[id.x] = vec4<f32>(lean, air_shade(one.xyz)); }}\n",
        source(0, 0)
    )
}

#[test]
fn a_plant_leans_on_the_gpu_as_the_world_says_it_does() {
    let _guard = render_lock();
    for (face, stiffness, kind) in [(0u8, 0.9f32, 3u8), (2, 2.2, 0), (3, 1.0, 2), (5, 2.6, 3)] {
        let now = moment(kind, 230_400 * 3 + 77_123, 0.375);
        let middle = Place { face, u: 31_000_000, v: 62_000_000 };
        let places: Vec<(Place, f32)> =
            (0..CASES as i32).map(|k| (middle.moved((k * 7_919) % 600_000 - 300_000, (k * 104_729) % 600_000 - 300_000), k as f32 * 0.37)).collect();
        let here = DVec3::from_array(wind::direction(middle));
        let air = planet_air(&now, &place_at(here, 0.4), false, AirLook::default());
        let cases: Vec<[f32; 4]> = places
            .iter()
            .map(|(place, phase)| {
                let at = (DVec3::from_array(wind::direction(*place)) - here) * RADIUS_M;
                [at.x as f32, at.y as f32, at.z as f32, *phase]
            })
            .collect();
        let drawn = on_the_gpu(&kernel(stiffness), "lean", &air, &cases);
        let mut largest = 0.0f64;
        for ((place, phase), got) in places.iter().zip(&drawn) {
            let want = DVec3::from_array(wind::in_world(*place, sway::bend(now.clock, now.fraction, now.front, *place, *phase, stiffness)));
            let off = (DVec3::new(f64::from(got[0]), f64::from(got[1]), f64::from(got[2])) - want).length();
            assert!(off < SWAY_BOUND, "face {face} at {place:?}: drawn {got:?}, the world bends it {want:?}");
            assert!((0.3..=1.0).contains(&got[3]), "cloud shade {}", got[3]);
            largest = largest.max(want.length());
        }
        assert!(largest > SWAY_BOUND * 5.0, "the wind hardly blew: {largest}");
    }
}

fn offset_of_air(module: &naga::Module) -> Option<u64> {
    module.types.iter().find_map(|(_, held)| match &held.inner {
        naga::TypeInner::Struct { members, .. } => members.iter().find(|member| member.name.as_deref() == Some("air")).map(|member| u64::from(member.offset)),
        _ => None,
    })
}

#[test]
fn the_water_the_shore_and_the_ground_validate_with_the_air_and_without_it_know_nothing_of_it() {
    use crate::planet_lod::atlas_render::{AIR_BINDING, atlas_text};
    use crate::planet_shore::source::sources;
    use crate::planet_water::surface::{WaterParams, water_text};
    use bevy::render::render_resource::ShaderType;
    for living in [false, true] {
        let water = water_text(living);
        let shore = sources(&water).expect("every shore hook lands once in either water");
        for (name, text) in [("water", &water), ("shore cut", &shore.cut), ("shore sheet", &shore.sheet), ("shore spray", &shore.spray), ("shore drive", &shore.drive)] {
            let module = checked(name, text);
            assert_eq!(offset_of_air(&module), living.then(|| WaterParams::min_size().get()), "{name}: the air is written right after the water");
            assert_eq!(text.contains("air_shade("), living, "{name}");
            assert!(!text.contains("VEG_LIVING"), "{name}");
        }
        for (name, text, wanted) in [("water", &water, usize::from(living)), ("shore cut", &shore.cut, 1), ("shore sheet", &shore.sheet, 1)] {
            assert_eq!(text.matches("fn water_underside(").count(), wanted, "{name}");
            assert_eq!(text.matches("color = water_underside(").count(), wanted, "{name}");
        }
        let atlas = atlas_text(living);
        let module = checked("atlas", &atlas);
        let binds_air = module.global_variables.iter().any(|(_, held)| held.binding.as_ref().is_some_and(|at| (at.group, at.binding) == (2, AIR_BINDING)));
        assert_eq!((binds_air, atlas.contains("PlanetAir")), (living, living));
    }
}

fn checked(name: &str, source: &str) -> naga::Module {
    crate::wgsl_check::assert_browser_accepts(name, source);
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|error| panic!("{name}: {}", error.emit_to_string(source)));
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&module).unwrap_or_else(|error| panic!("{name}: {error:?}"));
    module
}

#[test]
fn the_carried_air_reads_only_its_holder() {
    let held = carried("water");
    assert!(held.contains("water.air.anchor") && !held.contains("var<uniform>"));
    assert_eq!(held.matches("air.").count(), held.matches("water.air.").count());
    assert_eq!(held_by("air.x + pair.x + air_y(air.z)", "sand"), "sand.air.x + pair.x + air_y(sand.air.z)");
}

#[test]
fn the_ground_dims_like_the_light_on_the_plants() {
    use super::super::light::{HAZE_CALM, HAZE_SUN_SHARE, OVERCAST_AMBIENT_SHARE, OVERCAST_SUN_SHARE};
    for (name, value) in [("AIR_OVERCAST_SUN", OVERCAST_SUN_SHARE), ("AIR_OVERCAST_AMBIENT", OVERCAST_AMBIENT_SHARE), ("AIR_HAZE_SUN", HAZE_SUN_SHARE), ("AIR_HAZE_CALM", HAZE_CALM)] {
        assert!(AIR_SOURCE.contains(&format!("const {name}: f32 = {value:?};")), "{name} is not {value:?}");
    }
}

#[test]
fn the_ripples_stay_in_place_when_the_camera_moves() {
    let up = DVec3::Y;
    let here = planet_air(&moment(3, 4000, 0.0), &place_at(up, 0.4), false, AirLook::default());
    let step = Vec3::new(1.5, 0.0, -2.0);
    let moved = planet_air(&moment(3, 4000, 0.0), &AirPlace { anchor: step, ..place_at(up, 0.4) }, false, AirLook::default());
    let seat = |air: &PlanetAir| Vec3::new(word(air, 128), word(air, 129), word(air, 130));
    let change = seat(&moved) - seat(&here);
    let wrapped = change - (change / SEAT_WRAP_M as f32).round() * SEAT_WRAP_M as f32;
    assert!((wrapped - step).length() < 1e-3, "{wrapped}");
}

#[test]
fn the_sea_overhead_takes_the_red_first_then_the_shape_and_a_frozen_page_stays_clear() {
    let _guard = render_lock();
    let text = format!(
        "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n@compute @workgroup_size(1) fn seen(@builtin(global_invocation_id) id: vec3<u32>) {{ let one = cases[id.x]; cases[id.x] = vec4<f32>(air_veiled(vec3<f32>(one.w), vec3<f32>(1.0, 0.0, 0.0), one.x), 1.0); }}\n",
        source(0, 0)
    );
    let place = AirPlace { sun: Vec3::new(0.0, 0.8, 0.6), under_m: 1.5, ..place_at(DVec3::Y, 0.4) };
    let cases = [[3.0, 0.0, 0.0, 0.6], [15.0, 0.0, 0.0, 0.6], [15.0, 0.0, 0.0, 0.0], [120.0, 0.0, 0.0, 0.6], [120.0, 0.0, 0.0, 0.0]];
    let seen = on_the_gpu(&text, "seen", &planet_air(&moment(0, 230_400, 0.0), &place, false, AirLook::default()), &cases);
    assert!(seen[0][0] < 0.45 && seen[1][0] < seen[0][0] * 0.5 && seen[1][2] > seen[1][0] * 2.0, "{seen:?}");
    let contrast = |lit: [f32; 4], dark: [f32; 4]| (0..3).map(|colour| (lit[colour] - dark[colour]).abs()).fold(0.0, f32::max);
    assert!(contrast(seen[1], seen[2]) > 0.1 && contrast(seen[3], seen[4]) < 0.01, "{seen:?}");
    let frozen = on_the_gpu(&text, "seen", &planet_air(&moment(0, 230_400, 0.0), &place, true, AirLook::default()), &cases);
    assert!(frozen.iter().zip(&cases).all(|(shown, case)| shown[..3] == [case[3]; 3]), "{frozen:?}");
}

#[test]
fn a_camera_is_under_the_sea_only_where_the_sea_stands_over_the_ground() {
    assert_eq!(under_sea_m(-1.0, 0.5, || -4.0), 1.5);
    assert_eq!(under_sea_m(0.7, 0.5, || panic!("the ground matters only below the tide")), 0.0);
    assert_eq!(under_sea_m(-1.0, 0.5, || 2.0), 0.0, "a hole dug in the beach is dry");
}

#[test]
fn the_air_and_the_water_agree_on_the_colour_of_the_sea() {
    let water = include_str!("../../../../../assets/shaders/planet/water.wgsl");
    for (of_water, of_air) in [("DEEP_COLOR", "AIR_WATER_DEEP"), ("ABSORPTION", "AIR_WATER_ABSORPTION")] {
        let value = |text: &str, name: &str| text.split(&format!("const {name}: vec3<f32> = ")).nth(1).unwrap().split(';').next().unwrap().to_owned();
        assert_eq!(value(water, of_water), value(AIR_SOURCE, of_air));
    }
}

#[test]
fn the_ground_relief_is_gone_where_a_pixel_covers_a_ripple() {
    let _guard = render_lock();
    let text = format!(
        "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n@compute @workgroup_size(1) fn relief(@builtin(global_invocation_id) id: vec3<u32>) {{ cases[id.x] = vec4<f32>(air_relief_share(cases[id.x].x)); }}\n",
        source(0, 0)
    );
    let cases = [[0.01, 0.0, 0.0, 0.0], [0.4, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
    let share = |frozen: bool| on_the_gpu(&text, "relief", &planet_air(&moment(0, 100, 0.0), &place_at(DVec3::Y, 0.4), frozen, AirLook::default()), &cases).iter().map(|row| row[0]).collect::<Vec<_>>();
    let moving = share(false);
    assert!(moving[0] == 1.0 && (0.2..0.95).contains(&moving[1]) && moving[2] == 0.0, "{moving:?}");
    assert_eq!(share(true), [1.0; 3]);
    let ground = variant(include_str!("../../../../../assets/shaders/planet/terrain_material.wesl"), true);
    assert!(ground.contains("air_relief_share(s.px_world)"));
}

#[test]
fn from_high_above_the_ground_wears_no_veil() {
    let _guard = render_lock();
    let text = format!(
        "{}@group(0) @binding(1) var<storage, read_write> cases: array<vec4<f32>>;\n@compute @workgroup_size(1) fn far(@builtin(global_invocation_id) id: vec3<u32>) {{ let one = cases[id.x]; cases[id.x] = vec4<f32>(air_veil_share(one.w), air_shade(one.xyz), air_sun_share(), air_height()); }}\n",
        source(0, 0)
    );
    let up = DVec3::Y;
    let seen_from = |height: f64| {
        let place = AirPlace { centre: (up * -(RADIUS_M + height)).as_vec3(), ..place_at(up, 0.4) };
        let air = planet_air(&moment(3, 230_400, 0.0), &place, false, AirLook::default());
        on_the_gpu(&text, "far", &air, &[[0.0, -height as f32, 0.0, 6000.0]])[0]
    };
    let (low, high) = (seen_from(2.0), seen_from(20_000.0));
    assert!(low[0] > 0.2 && low[2] < 0.9, "a storm seen from the ground is veiled and dim: {low:?}");
    assert_eq!((high[0], high[1]), (0.0, 1.0), "{high:?}");
}
