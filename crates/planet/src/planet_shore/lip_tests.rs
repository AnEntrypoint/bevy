use super::chart::HALF_M;
use super::coast::tests::{RADIUS, Spot, beach, read};
use super::gpu::{ShoreParams, ShoreTier, shore_params_bytes};
use super::material::sheet_mesh;
use super::source::{DRIVE_WGSL, FRAME_WGSL, LOOK_WGSL, SHEET_WGSL, SIM_WGSL};
use super::tests::constant;
use crate::offscreen::{headless_app, render_lock};
use crate::planet_water::world_clock::WorldClockNow;
use bevy::math::{DVec2, DVec3};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{
    BindGroupDescriptor, BindGroupEntry, BufferDescriptor, BufferInitDescriptor, BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor, MapMode, PipelineCompilationOptions, PollType, RawComputePipelineDescriptor,
    ShaderModuleDescriptor, ShaderSource,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use jayzee_world::clock::WorldClock;
use jayzee_world::surf::{self, Form};

const SLOPE: f64 = 0.1;
const PLACES: [(DVec3, DVec2); 3] = [(DVec3::new(0.2, 0.9, 0.3), DVec2::new(0.8, 0.6)), (DVec3::new(-0.7, 0.2, 0.55), DVec2::new(-0.28, 0.96)), (DVec3::new(0.1, -0.3, 0.9), DVec2::new(0.9393727, -0.3428978))];

struct Beach {
    params: ShoreParams,
    heading: DVec2,
}

#[derive(Clone, Copy)]
struct Found {
    spot: Spot,
    form: Form,
    behind: f64,
}

impl Beach {
    fn new((centre, heading): (DVec3, DVec2), breaker: f64, thrown_for: f64) -> Beach {
        let (coast, frame) = beach(centre, SLOPE, heading, 0.0);
        let (coast_at, coast_turn) = coast.placed(&frame, RADIUS);
        let slope = read(&coast.nodes, coast_at, coast_turn, 0.0, DVec2::ZERO).slope;
        let due = surf::arrival(breaker / surf::BREAK_SHARE, slope) - thrown_for * surf::hang(breaker);
        let mut waves = [Vec2::ZERO; surf::HELD];
        waves[0] = Vec2::new(due as f32, breaker as f32);
        Beach { params: ShoreParams { half_m: HALF_M as f32, coast_at, coast_turn, coast_low: coast.low, coast: coast.nodes, waves, ..default() }, heading }
    }

    fn found(&self, across: DVec2) -> Found {
        let spot = read(&self.params.coast, self.params.coast_at, self.params.coast_turn, 0.0, across);
        let [due, breaker] = self.params.waves[0].to_array().map(f64::from);
        let behind = (spot.arrival - due) / spot.pace;
        Found { spot, behind, form: surf::form(behind, spot.depth, spot.slope, due, breaker) }
    }

    fn uneven(&self, across: DVec2) -> f64 {
        let (at, turn) = (self.params.coast_at.as_dvec2(), self.params.coast_turn.as_dvec4());
        let node = at + DVec2::new(turn.x * across.x + turn.y * across.y, turn.z * across.x + turn.w * across.y);
        surf::uneven(self.params.coast_low.to_array(), node.to_array(), f64::from(self.params.waves[0].y))
    }

    fn drawn(&self, rest: DVec2, gathers: bool) -> Vec3 {
        self.placed(rest, gathers, false)
    }

    fn placed(&self, rest: DVec2, gathers: bool, runs: bool) -> Vec3 {
        let loose = self.found(rest);
        let shift = if gathers { surf::gathering(loose.behind, f64::from(self.params.waves[0].y) * (1.0 - loose.form.thrown), loose.form.gathered) } else { 0.0 };
        let across = rest + loose.spot.toward * shift;
        let held = self.found(across);
        let [due, breaker] = self.params.waves[0].to_array().map(f64::from);
        let run = if runs { self.uneven(across + held.spot.toward * (held.behind - surf::ride(held.spot.slope, due, breaker))) } else { 0.0 };
        let out = across + held.spot.toward * (held.form.forward + held.form.tossed * run);
        Vec3::new(out.dot(self.heading) as f32, out.dot(DVec2::new(-self.heading.y, self.heading.x)) as f32, (held.form.rise - held.form.drop) as f32)
    }
}

fn tips(beach: &Beach, tier: ShoreTier, breaker: f32, gathers: bool, runs: bool) -> Vec<Vec2> {
    let mesh = sheet_mesh(tier.sheet_quads());
    let Some(VertexAttributeValues::Float32x3(rests)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
    let drawn: Vec<Vec3> = rests.iter().map(|[x, y, _]| beach.placed(DVec2::new(f64::from(*x), f64::from(*y)) * HALF_M, gathers, runs)).collect();
    let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
    let mut found = vec![Vec2::new(f32::MIN, 0.0); 201];
    for triangle in indices.chunks_exact(3) {
        let points = [drawn[triangle[0]], drawn[triangle[1]], drawn[triangle[2]]];
        if points.iter().any(|point| point.z < 0.12 * breaker) {
            continue;
        }
        for (a, b) in [(points[0], points[1]), (points[1], points[2]), (points[2], points[0])] {
            let (low, high) = if a.y < b.y { (a, b) } else { (b, a) };
            for n in ((low.y + 10.0) * 10.0).ceil().max(0.0) as usize..=((high.y + 10.0) * 10.0).floor().clamp(-1.0, 200.0).max(0.0) as usize {
                let at = n as f32 / 10.0 - 10.0;
                if low.y > at || high.y < at || high.y - low.y < 1e-6 {
                    continue;
                }
                let on = low.lerp(high, (at - low.y) / (high.y - low.y));
                if on.x > found[n].x {
                    found[n] = Vec2::new(on.x, on.z);
                }
            }
        }
    }
    found
}

fn waviness(tips: &[Vec2]) -> Vec2 {
    tips.windows(21).map(|run| (run[0] - 2.0 * run[10] + run[20]).abs()).fold(Vec2::ZERO, Vec2::max)
}

#[test]
fn the_edge_of_the_lip_is_drawn_even_along_a_straight_crest_whatever_way_the_grid_lies() {
    for place in PLACES {
        for thrown_for in [0.4, 0.7, 1.0] {
            let beach = Beach::new(place, 1.0, thrown_for);
            for (tier, most) in [(ShoreTier::High, 0.05), (ShoreTier::Medium, 0.08)] {
                let even = waviness(&tips(&beach, tier, 1.0, true, false));
                assert!(even.x < most && even.y < 0.03, "{tier:?} {thrown_for}: the tip wanders {even} m");
            }
        }
        let beach = Beach::new(place, 1.0, 1.0);
        let loose = waviness(&tips(&beach, ShoreTier::Medium, 1.0, false, false));
        assert!(loose.x > 0.16, "a sheet that does not gather at the crest wanders only {loose} m, so this test shows nothing");
    }
}

#[test]
fn the_edge_of_the_lip_runs_ahead_and_behind_but_never_up_and_down() {
    let mut widest = 0.0f32;
    for place in PLACES {
        let beach = Beach::new(place, 1.0, 1.0);
        let (level, run) = (tips(&beach, ShoreTier::High, 1.0, true, false), tips(&beach, ShoreTier::High, 1.0, true, true));
        assert!(waviness(&run).y < 0.04, "the tip rises and falls by {} m", waviness(&run).y);
        let ahead: Vec<f32> = level.iter().zip(&run).map(|(level, run)| run.x - level.x).collect();
        assert!(ahead.iter().all(|by| by.abs() < 0.7), "{ahead:?}");
        assert!(ahead.windows(2).all(|pair| (pair[1] - pair[0]).abs() < 0.12));
        widest = widest.max(ahead.iter().copied().fold(f32::MIN, f32::max) - ahead.iter().copied().fold(f32::MAX, f32::min));
    }
    assert!(widest > 0.25, "the edge stays a straight line within {widest} m");
}

#[test]
fn two_peers_standing_apart_see_the_same_edge() {
    let (coast, here) = beach(PLACES[0].0, SLOPE, PLACES[0].1, 0.0);
    let there = here.moved(DVec2::new(7.0, -4.0), RADIUS);
    let [host, guest] = [here, there].map(|frame| {
        let (coast_at, coast_turn) = coast.placed(&frame, RADIUS);
        Beach { params: ShoreParams { coast_at, coast_turn, coast_low: coast.low, waves: [Vec2::new(0.0, 1.1); surf::HELD], ..default() }, heading: PLACES[0].1 }
    });
    for n in 0..100 {
        let across = DVec2::new(f64::from(n % 10) * 3.1 - 14.0, f64::from(n / 10) * 2.7 - 12.0);
        let same = there.metres(here.dir(across, RADIUS), RADIUS).unwrap();
        assert!((host.uneven(across) - guest.uneven(same)).abs() < 0.01);
    }
}

#[test]
fn the_side_of_the_water_is_told_by_the_winding_and_every_triangle_winds_the_same_way() {
    assert!(SHEET_WGSL.contains("@builtin(front_facing) from_air") && !SHEET_WGSL.contains("dpdx(in.rel)"));
    let mesh = sheet_mesh(ShoreTier::High.sheet_quads());
    let Some(VertexAttributeValues::Float32x3(rests)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!("positions") };
    let indices: Vec<usize> = mesh.indices().unwrap().iter().collect();
    assert!(indices.chunks_exact(3).all(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(|n| Vec2::new(rests[n][0], rests[n][1]));
        (b - a).perp_dot(c - a) > 0.0
    }));
    for (centre, _) in PLACES {
        let frame = super::chart::Anchor::at(centre);
        assert!(frame.east.cross(frame.north).dot(frame.up) > 0.999);
    }
}

#[test]
fn a_thrown_lip_never_shows_the_bare_sand_behind_it() {
    let body = &SHEET_WGSL[SHEET_WGSL.find("fn shore_fragment").unwrap()..];
    assert!(body.contains("shored.through = smoothstep(CLOSE_BY_FROM_M, CLOSE_BY_FULL_M, length(in.rel)) * hold * max(SWELL_THROUGH * entering * (1.0 - smoothstep(BODY_FALL_FROM, BODY_FALL_TO, fall)), shored.tossed);"));
    assert!(LOOK_WGSL.contains("shift * (1.0 - shored.tossed)"));
    assert!(body.contains("mix(max(3.0 * wide * sqrt(1.0 - shored.high), BODY_LEAST_M), RIM_THICK_M, thin)"));
    assert!(body.contains("if (across_lip.y < LIP_SMOOTH_UP) {"));
    assert!(SHEET_WGSL.contains("sampled(shore_bed, corners(across + surf.coast.toward * surf_footing(surf.behind, surf.form.front)))"));
    assert_eq!([constant(FRAME_WGSL, "SURF_CALM_FROM_M"), constant(FRAME_WGSL, "SURF_CALM_FULL_M")], [0.2, 1.2]);
}

#[test]
fn no_part_of_a_wave_is_ever_cut_out_of_the_sheet() {
    let body = &SHEET_WGSL[SHEET_WGSL.find("fn shore_fragment").unwrap()..];
    let cuts = ["if (reach > SHORE_EDGE_SHARE) {\n    discard;", "if (max(damp, cover) < 0.004) {\n      discard;"];
    assert!(cuts.iter().all(|cut| body.contains(cut)));
    assert_eq!(body.matches("discard;").count(), cuts.len(), "a cut in the lip shows the bare ground through it");
}

#[test]
fn foam_is_one_pattern_that_moves_with_the_water_and_is_never_blended_with_another() {
    let body = &SHEET_WGSL[SHEET_WGSL.find("fn shore_fragment").unwrap()..];
    assert_eq!(body.matches("foam_on(").count(), 1);
    let on = &SHEET_WGSL[SHEET_WGSL.find("fn foam_on(").unwrap()..];
    let on = &on[..on.find("\n}\n").unwrap()];
    assert_eq!(on.matches("froth(").count(), 1, "two patterns are drawn over each other");
    for source in [SHEET_WGSL, SIM_WGSL] {
        assert!(!source.contains("CYCLE_S") && !source.contains("fract(shore.time"), "the foam starts anew by the clock");
    }
}

fn eased(low: f64, high: f64, value: f64) -> f64 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[test]
fn no_part_of_a_breaking_wave_turns_dark_or_bright_within_a_few_frames() {
    assert!(SHEET_WGSL.contains("let covered = smoothstep(0.0, LIP_SHADE_FULL, under.x);"));
    assert!(SHEET_WGSL.contains("return covered * lower * front;"));
    assert!(SHEET_WGSL.contains("vec3<f32>((tip - ahead) / max(tall, 0.3), surf.form.rise / tall, -surf.behind / max(surf.form.wide, 0.1))"));
    assert!(SHEET_WGSL.contains("shored.tossed = smoothstep(0.0, 1.0, tossed / (LIP_WHOLE_SHARE * max(tall, 0.3)));"));
    let [full, whole] = ["LIP_SHADE_FULL", "LIP_WHOLE_SHARE"].map(|name| constant(SHEET_WGSL, name));
    for slope in [0.1, 0.285] {
        for breaker in [0.9, 1.2, 1.7] {
            let breaks = surf::arrival(breaker / surf::BREAK_SHARE, slope);
            let looks = |frame: i32| -> Vec<[f64; 2]> {
                let due = breaks - f64::from(frame) / 60.0;
                let crest = (surf::GRAVITY * slope * due * 0.5).powi(2) / surf::GRAVITY - surf::SWASH_M;
                (-400..200)
                    .map(|n| {
                        let behind = f64::from(n) * 0.01;
                        let form = surf::form(behind, crest + behind * slope, slope, due, breaker);
                        let tall = form.height.max(0.05);
                        let tip = form.height * (surf::REACH * form.thrown + surf::LEAN * form.leaned);
                        let covered = eased(0.0, full, (tip - form.forward + behind) / tall.max(0.3));
                        let lower = 1.0 - eased(0.7, 0.97, form.rise / tall);
                        let front = eased(0.0, 0.3 * form.wide.max(0.1), -behind);
                        [covered * lower * front * form.near, eased(0.0, 1.0, form.tossed / (whole * form.height.max(0.3))) * form.near]
                    })
                    .collect()
            };
            let mut last = looks(-90);
            let mut most = [0.0f64; 2];
            for frame in -89..120 {
                let next = looks(frame);
                for (now, before) in next.iter().zip(&last) {
                    for index in 0..2 {
                        most[index] = most[index].max((now[index] - before[index]).abs());
                    }
                }
                last = next;
            }
            assert!(most[0] < 0.25 && most[1] < 0.2, "the shade of a {breaker} m wave on {slope} jumps by {} and its body by {} in one frame", most[0], most[1]);
        }
    }
}

fn pattern_scale(slope: f64, breaker: f64, cell: f64, fps: f64, evens: bool) -> [f64; 2] {
    let [even_m, even, stretched, squeezed, evened_most, pace_rate, shared, ask_s, rides_on_s] =
        ["DRIFT_EVEN_M", "DRIFT_EVEN_RATE", "DRIFT_STRETCHED_RATE", "DRIFT_SQUEEZED_RATE", "DRIFT_EVEN_MOST", "PACE_RATE", "PACE_SHARED", "PACE_ASK_S", "LIP_RIDES_ON_S"].map(|name| constant(&[SIM_WGSL, DRIVE_WGSL].concat(), name));
    let (count, dt, aside) = ((40.0 / cell) as i32, 1.0 / fps, (even_m / cell).ceil() as i32);
    let breaks = surf::arrival(breaker / surf::BREAK_SHARE, slope);
    let hang = surf::hang(breaker);
    let at = |held: &[f64], index: i32| held[index.clamp(0, count - 1) as usize];
    let read = |held: &[f64], back: f64| {
        let low = back.floor();
        at(held, low as i32) * (1.0 - (back - low)) + at(held, low as i32 + 1) * (back - low)
    };
    let (mut moved, mut paces) = (vec![0.0f64; count as usize], vec![0.0f64; count as usize]);
    let mut scale = [f64::MAX, f64::MIN];
    for frame in (-6.0 * fps) as i32..(6.0 * fps) as i32 {
        let since = f64::from(frame) * dt;
        let due = breaks - since;
        let lip = (surf::ride(slope, due, breaker) - surf::ride(slope, due + ask_s, breaker)) / ask_s;
        let thrown = eased(-surf::RISE_S, 0.2 * hang, since) * (1.0 - eased(hang, hang + rides_on_s, since));
        let (old_moved, old_paces) = (moved.clone(), paces.clone());
        let mut wet = vec![false; count as usize];
        for index in 0..count {
            let depth = breaker / surf::BREAK_SHARE - (f64::from(index - count / 2) * cell) * slope;
            let behind = (surf::arrival(depth, slope) - due) * surf::pace(depth);
            let form = surf::form(behind, depth, slope, due, breaker);
            let flow = if depth > 0.02 { surf::pace(depth) * form.rise / (depth + form.rise).max(0.05) } else { 0.0 };
            let slot = index as usize;
            if flow.abs() <= 0.001 {
                paces[slot] = 0.0;
                continue;
            }
            wet[slot] = true;
            let hold = thrown * eased(0.1, 0.7, 1.0 / (behind / (1.2 * form.wide.max(0.1))).clamp(-12.0, 12.0).cosh().powi(2)) * eased(0.2, 0.55, form.height);
            let pace = old_paces[slot] + (flow + (lip - flow) * hold - old_paces[slot]) * (1.0 - (-dt * pace_rate).exp());
            let back = f64::from(index) - pace * dt / cell;
            let from = (back + 0.5).floor() as i32;
            let around = |held: &[f64]| 0.25 * (at(held, from + aside) + at(held, from - aside) + 2.0 * at(held, from));
            let pulled = (1.0 - (at(&old_moved, from + aside) - at(&old_moved, from - aside)) / (2.0 * f64::from(aside) * cell)).abs();
            let rate = even + stretched * (1.0 - eased(0.4, 0.8, pulled.min(1.0))) + squeezed * eased(1.6, 3.0, pulled.max(1.0));
            let evened = if evens { (around(&old_moved) - at(&old_moved, from)) * (1.0 - (-dt * rate).exp()).min(evened_most) } else { 0.0 };
            moved[slot] = read(&old_moved, back) + evened + pace * dt;
            paces[slot] = pace + (around(&old_paces) - pace) * shared;
        }
        for index in aside..count - aside {
            if since > -5.0 && wet[index as usize] {
                let pulled = 1.0 - (at(&moved, index + aside) - at(&moved, index - aside)) / (2.0 * f64::from(aside) * cell);
                scale = [scale[0].min(pulled), scale[1].max(pulled)];
            }
        }
    }
    scale
}

#[test]
fn foam_that_rides_a_lip_is_neither_smeared_nor_crushed() {
    assert!(SIM_WGSL.contains("let evened = (around.xy - old_drift(from_cell).xy) * min(1.0 - exp(-shore.frame_s * rate), DRIFT_EVEN_MOST);"));
    assert!(SIM_WGSL.contains("drift = vec4<f32>(drift_from(back).xy + evened + pace * shore.frame_s, mix(pace, around.zw, PACE_SHARED));"));
    let cell = ShoreTier::High.cell_m();
    for slope in [0.1, 0.285] {
        for breaker in [0.9, 1.5] {
            for fps in [30.0, 60.0] {
                let [least, most] = pattern_scale(slope, breaker, cell, fps, true);
                assert!(least > 0.2 && most < 6.0, "the foam of a {breaker} m wave on {slope} at {fps} frames is drawn at {least} to {most} of its scale");
            }
        }
    }
    let [least, most] = pattern_scale(0.285, 1.5, cell, 30.0, false);
    assert!(most > 7.0, "foam that is never evened stays between {least} and {most}, so this test shows nothing");
}

#[test]
fn the_sheet_never_folds_where_it_gathers() {
    for (gathered, steep) in [(0.3, 0.0), (1.0, 0.0), (0.3, 1.8), (1.0, 0.5), (1.0, 1.8)] {
        let at = |n: i32| {
            let behind = f64::from(n) * 0.01;
            behind - surf::gathering(behind, steep, gathered)
        };
        assert!((-500..500).all(|n| at(n + 1) > at(n) + 0.001));
    }
}

#[test]
fn two_peers_with_one_clock_and_seed_draw_the_same_breakers() {
    let now = WorldClockNow { clock: WorldClock { seed: 77, tick: 123_457 }, fraction: 0.25, ..default() };
    let waves = |now: &WorldClockNow| surf::breakers(now.clock.seed, now.seconds(), now.front.climate(now.clock, now.fraction).sea);
    assert_eq!(waves(&now), waves(&now.clone()));
    let [host, guest] = [Beach::new(PLACES[0], 1.0, 0.5), Beach::new(PLACES[0], 1.0, 0.5)];
    assert_eq!(shore_params_bytes(&host.params), shore_params_bytes(&guest.params));
    for n in 0..200 {
        let rest = DVec2::new(f64::from(n % 20) - 10.0, f64::from(n / 20) - 5.0);
        assert_eq!(host.drawn(rest, true), guest.drawn(rest, true));
    }
}

const PROBE: &str = "
@group(0) @binding(0) var<storage, read> shore: Shore;
@group(0) @binding(1) var<storage, read> asked: array<vec2<f32>>;
@group(0) @binding(2) var<storage, read_write> told: array<array<f32, 17>>;

@compute @workgroup_size(1)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
  let surf = shore_surf(asked[id.x], 0.0);
  let form = surf.form;
  let rim = surf_rim(form, surf.behind, 0.2);
  told[id.x] = array<f32, 17>(form.rise, form.forward, form.drop, form.thrown, form.foam, form.near, form.gathered, form.height, surf.behind, surf.coast.toward.x, surf.coast.toward.y, surf_ride(surf.coast.slope, surf.due, max(surf.breaker, 0.01)), form.tossed, surf_uneven(shore.coast_low, shore.coast_at + vec2<f32>(dot(shore.coast_turn.xy, asked[id.x]), dot(shore.coast_turn.zw, asked[id.x])), 1.1), rim.x, rim.y * rim.z, rim.z);
}
";

#[test]
fn the_shader_and_the_cpu_draw_the_same_breaker() {
    let _serial = render_lock();
    let mut app = headless_app();
    app.finish();
    app.cleanup();
    app.update();
    let world = app.sub_app(RenderApp).world();
    let (device, queue) = (world.resource::<RenderDevice>(), world.resource::<RenderQueue>());
    let module = device.wgpu_device().create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl([FRAME_WGSL, PROBE].concat().into()) });
    let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor { label: None, layout: None, module: &module, entry_point: Some("probe"), compilation_options: PipelineCompilationOptions::default(), cache: None });
    for place in PLACES {
        let beach = Beach::new(place, 1.1, 0.6);
        let asked: Vec<Vec2> = (0..900).map(|n| Vec2::new((n % 30) as f32 * 1.3 - 19.0, (n / 30) as f32 * 1.1 - 16.0)).collect();
        let held = [shore_params_bytes(&beach.params), bytemuck::cast_slice(&asked).to_vec()].map(|bytes| device.create_buffer_with_data(&BufferInitDescriptor { label: None, contents: &bytes, usage: BufferUsages::STORAGE }));
        let size = asked.len() as u64 * 68;
        let told = device.create_buffer(&BufferDescriptor { label: None, size, usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC, mapped_at_creation: false });
        let staging = device.create_buffer(&BufferDescriptor { label: None, size, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        let entries = [&held[0], &held[1], &told].into_iter().enumerate().map(|(binding, buffer)| BindGroupEntry { binding: binding as u32, resource: buffer.as_entire_binding() }).collect::<Vec<_>>();
        let group = device.wgpu_device().create_bind_group(&BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(asked.len() as u32, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&told, 0, &staging, 0, size);
        queue.submit(std::iter::once(encoder.finish()));
        staging.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        device.wgpu_device().poll(PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let bytes = staging.slice(..).get_mapped_range().unwrap().to_vec();
        staging.unmap();
        let rows: Vec<f32> = bytes.chunks_exact(4).map(|word| f32::from_le_bytes(word.try_into().unwrap())).collect();
        let [due, breaker] = beach.params.waves[0].to_array().map(f64::from);
        let mut compared = 0;
        for (across, got) in asked.iter().zip(rows.chunks_exact(17)) {
            let found = beach.found(across.as_dvec2());
            if found.behind.abs() > 23.9 || found.spot.depth < 0.05 || across.length() > 0.69 * HALF_M as f32 {
                continue;
            }
            let Form { rise, forward, tossed, drop, thrown, foam, near, gathered, height, .. } = found.form;
            let rim = surf::rim(&found.form, found.behind, 0.2);
            let want = [rise, forward, drop, thrown, foam, near, gathered, height, found.behind, found.spot.toward.x, found.spot.toward.y, surf::ride(found.spot.slope, due, breaker), tossed, beach.uneven(across.as_dvec2()), rim.tip, rim.within * rim.share, rim.share];
            for (index, (want, got)) in want.iter().zip(got).enumerate() {
                assert!((want - f64::from(*got)).abs() < 5e-3, "value {index} at {across}: the cpu says {want}, the shader {got}");
            }
            compared += 1;
        }
        assert!(compared > 300, "only {compared} places were compared");
    }
}