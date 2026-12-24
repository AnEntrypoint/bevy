use super::gpu::{NODE_FLOATS, ROWS, Rows, SOLVE_ENTRY, SoftOut, TEXELS, Texel, holds_nodes, node_buffer_bytes, solve_text};
use super::grid::{self, SLOTS, SoftTier, cast, normals_of};
use super::place::{SoftKind, SoftThing, jelly, soft_key};
use super::scene::{PATCH_SIDE, at, fill_of};
use super::tests::net_between;
use super::twin::{CHART, HERE, Twin, sheet_of, still_row};
use super::{SoftPlugin, SoftScene};
use crate::globe::GlobeWorld;
use crate::offscreen::{Frame, SKY_COLOUR, add_target, capture, headless_app, image_stats, mean_change, pump, render_lock, spawn_view, write_png};
use crate::planet_living::chart::Fine;
use crate::planet_living::ground::PlanetGround;
use crate::planet_living::session::Role;
use crate::planet_living::{Living, PlanetLivingPlugin, landing};
use crate::planet_lod::origin::FloatingOrigin;
use crate::planet_poses::COAST;
use crate::planet_water::world_clock::WorldClockNow;
use bevy::pbr::ScreenSpaceTransmission;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{
    BindGroupDescriptor, BindGroupEntry, BindingResource, Buffer, BufferDescriptor, BufferInitDescriptor, BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor, Extent3d, MapMode, Origin3d,
    PipelineCompilationOptions, PollType, RawComputePipelineDescriptor, ShaderModuleDescriptor, ShaderSource, TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect,
    TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};
use bevy::time::TimeUpdateStrategy;
use jayzee_world::place::{Ground, Spot};
use std::time::Duration;

fn living() -> Living {
    let mut app = App::new();
    app.insert_resource(GlobeWorld::default());
    app.add_plugins(PlanetLivingPlugin { role: Role::Alone, name: "walker".into(), seed: 1337, lists_surroundings: false, lifted_mm: 0 });
    app.world_mut().remove_resource::<Living>().expect("the plugin makes the room")
}

fn staged() -> (App, Spot) {
    let living = living();
    let spot = landing(living.chart(), living.ground(), COAST.position);
    let mut app = headless_app();
    app.insert_resource(GlobeWorld::default());
    app.insert_resource(living);
    app.init_resource::<FloatingOrigin>();
    app.init_resource::<WorldClockNow>();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(50)));
    app.add_plugins(SoftPlugin { tier: SoftTier::Low });
    app.finish();
    app.cleanup();
    (app, spot)
}

fn thing_of(app: &App, kind: SoftKind, near: Spot) -> SoftThing {
    let ground = app.world().resource::<Living>().ground();
    let at = near.place.moved(5_000, 0);
    if kind.is_jelly() { jelly(kind, soft_key(at.chunk(), 2), Spot { place: at, height_mm: ground.height_mm(at) }, 77) } else { sheet_of(kind, ground, at) }
}

fn drawn_entities(app: &mut App) -> usize {
    app.world_mut().query::<&Name>().iter(app.world()).filter(|name| name.as_str().starts_with("planet-soft")).count()
}

#[test]
fn nothing_is_held_while_no_soft_thing_is_near_and_it_is_given_back_after_the_last_one() {
    let _serial = render_lock();
    let (mut app, spot) = staged();
    for _ in 0..5 {
        pump(&mut app);
    }
    let is_empty = |app: &mut App| {
        let holds = app.world().resource::<SoftScene>().holds_gpu_memory() || app.world().resource::<SoftOut>().images.is_some() || holds_nodes(app);
        !holds && drawn_entities(app) == 0
    };
    app.world_mut().resource_mut::<SoftScene>().hold(Vec::new());
    pump(&mut app);
    assert!(is_empty(&mut app), "memory is held with nothing to show");

    let thing = thing_of(&app, SoftKind::Flag, spot);
    app.world_mut().resource_mut::<SoftScene>().hold(vec![thing]);
    for _ in 0..30 {
        pump(&mut app);
    }
    assert!(app.world().resource::<SoftScene>().holds_gpu_memory() && holds_nodes(&app));
    assert_eq!(drawn_entities(&mut app), 2, "a flag and its post");

    app.world_mut().resource_mut::<SoftScene>().hold(Vec::new());
    for _ in 0..260 {
        pump(&mut app);
    }
    assert!(is_empty(&mut app), "the last thing left and its memory stayed");
}

const SOLVER_WAIT_FRAMES: usize = 20_000;

fn pictures(kind: SoftKind) -> [Image; 2] {
    let _serial = render_lock();
    let (mut app, spot) = staged();
    let thing = thing_of(&app, kind, spot);
    let living = app.world().resource::<Living>();
    let root = living.chart().world(Fine::of(thing.root));
    let up = (root - living.chart().centre).normalize();
    let view = Frame::above(up, (root - living.chart().centre).length(), if kind.is_jelly() { 0.7 } else { 2.0 }, if kind.is_jelly() { 35.0 } else { 5.0 });
    let away = if kind.is_jelly() { 1.0 } else { 4.5 };
    let level = (view.forward - up * view.forward.dot(up)).normalize();
    let frame = Frame { position: living.chart().centre + view.position - level * away, ..view };
    app.insert_resource(FloatingOrigin { position: frame.position });
    let target = add_target(&mut app, TextureFormat::Rgba8UnormSrgb);
    spawn_view(&mut app, &target, SKY_COLOUR, &frame, 1.0);
    let cameras: Vec<Entity> = app.world_mut().query_filtered::<Entity, With<Camera3d>>().iter(app.world()).collect();
    for camera in cameras {
        app.world_mut().entity_mut(camera).insert(ScreenSpaceTransmission::default());
    }
    let solver_ready = (0..SOLVER_WAIT_FRAMES).any(|_| {
        pump(&mut app);
        app.world().resource::<SoftOut>().solver_ready
    });
    assert!(solver_ready, "the solver was not compiled within {SOLVER_WAIT_FRAMES} frames");
    app.world_mut().resource_mut::<SoftScene>().hold(vec![thing]);
    for _ in 0..60 {
        pump(&mut app);
    }
    let first = capture(&mut app, target.clone(), &format!("{kind:?}"));
    app.world_mut().resource_mut::<WorldClockNow>().clock.tick += 40;
    for _ in 0..20 {
        pump(&mut app);
    }
    let second = capture(&mut app, target, &format!("{kind:?} later"));
    write_png(&first, &format!("soft-{kind:?}").to_lowercase());
    [first, second]
}

#[test]
fn an_awning_is_drawn_and_moves_in_the_wind() {
    let [first, second] = pictures(SoftKind::Awning);
    let stats = image_stats(&first);
    assert!(stats.covered > 0.03 && stats.distinct_colours > 24, "{} covered, {} colours", stats.covered, stats.distinct_colours);
    assert!(mean_change(&first, &second) > 0.0005, "the cloth hangs still");
}

#[test]
fn a_stranded_jelly_is_drawn() {
    let [first, _] = pictures(SoftKind::Stranded);
    let stats = image_stats(&first);
    assert!(stats.covered > 0.01 && stats.distinct_colours > 24, "{} covered, {} colours", stats.covered, stats.distinct_colours);
}

const NEAR_M: f32 = 1e-3;
const FRAMES: usize = 4;
const STEPS: usize = 3;
const SHARE: f32 = 0.5;
const POSE_ROW_BYTES: u32 = 768;

fn floats(bytes: &[u8]) -> Vec<f32> {
    bytes.chunks_exact(4).map(|float| f32::from_le_bytes(float.try_into().unwrap())).collect()
}

struct Bench {
    app: App,
    params: Texture,
    pose: Texture,
    nodes: Buffer,
}

impl Bench {
    fn new(nodes: &[u8], side: usize) -> Bench {
        let mut app = headless_app();
        app.finish();
        app.cleanup();
        app.update();
        let device = app.sub_app(RenderApp).world().resource::<RenderDevice>();
        let texture = |width: usize, height: usize, usage: TextureUsages| {
            device.create_texture(&TextureDescriptor {
                label: None,
                size: Bench::extent(width, height),
                mip_level_count: 1,
                sample_count: 1,
                dimension: TextureDimension::D2,
                format: TextureFormat::Rgba32Float,
                usage,
                view_formats: &[],
            })
        };
        let params = texture(TEXELS, ROWS, TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST);
        let pose = texture(side * 2, side * SLOTS, TextureUsages::STORAGE_BINDING | TextureUsages::COPY_SRC);
        let nodes = device.create_buffer_with_data(&BufferInitDescriptor { label: None, contents: nodes, usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC });
        Bench { params, pose, nodes, app }
    }

    fn device(&self) -> &RenderDevice {
        self.app.sub_app(RenderApp).world().resource::<RenderDevice>()
    }

    fn queue(&self) -> &RenderQueue {
        self.app.sub_app(RenderApp).world().resource::<RenderQueue>()
    }

    fn extent(width: usize, height: usize) -> Extent3d {
        Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 }
    }

    fn whole(texture: &Texture) -> TexelCopyTextureInfo<'_> {
        TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All }
    }

    fn solve(&self, frames: &[Box<Rows>], awake: u32) {
        let device = self.device();
        let module = device.wgpu_device().create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(solve_text(SoftTier::Low).into()) });
        let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some(SOLVE_ENTRY),
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        });
        let [params, pose] = [&self.params, &self.pose].map(|texture| texture.create_view(&TextureViewDescriptor::default()));
        let entries = [
            BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&params) },
            BindGroupEntry { binding: 1, resource: self.nodes.as_entire_binding() },
            BindGroupEntry { binding: 2, resource: BindingResource::TextureView(&pose) },
        ];
        let group = device.wgpu_device().create_bind_group(&BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        for rows in frames {
            let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(TEXELS as u32 * 16), rows_per_image: None };
            self.queue().write_texture(Bench::whole(&self.params), bytemuck::cast_slice(rows.as_flattened()), layout, Bench::extent(TEXELS, ROWS));
            let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
            {
                let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: None, timestamp_writes: None });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups(awake, 1, 1);
            }
            self.queue().submit(std::iter::once(encoder.finish()));
        }
    }

    fn read(&self, side: usize) -> (Vec<f32>, Vec<f32>) {
        let sizes = [node_buffer_bytes(side), u64::from(POSE_ROW_BYTES) * (side * SLOTS) as u64];
        let [nodes, pose] = sizes.map(|size| self.device().create_buffer(&BufferDescriptor { label: None, size, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false }));
        let mut encoder = self.device().create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_buffer_to_buffer(&self.nodes, 0, &nodes, 0, sizes[0]);
        let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(POSE_ROW_BYTES), rows_per_image: None };
        encoder.copy_texture_to_buffer(Bench::whole(&self.pose), TexelCopyBufferInfo { buffer: &pose, layout }, Bench::extent(side * 2, side * SLOTS));
        self.queue().submit(std::iter::once(encoder.finish()));
        for staging in [&nodes, &pose] {
            staging.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        }
        self.device().wgpu_device().poll(PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let [nodes, pose] = [&nodes, &pose].map(|staging| {
            let bytes = staging.slice(..).get_mapped_range().unwrap().to_vec();
            staging.unmap();
            floats(&bytes)
        });
        (nodes, pose)
    }
}

fn put(row: &mut [Texel; TEXELS], column: usize, xyz: Vec3, w: f32) {
    row[column] = xyz.extend(w).to_array();
}

fn tried(thing: &SoftThing, cast: &grid::Cast) -> [Texel; TEXELS] {
    let (kind, side) = (thing.kind, cast.side);
    let is_jelly = kind.is_jelly();
    let half_m = if is_jelly { cast.spacing.x + cast.spacing.y + 0.3 } else { 3.0 };
    let mut row = still_row(kind, cast, half_m);
    row[at::WIND][..3].copy_from_slice(&[9.0, 0.4, -5.0]);
    row[at::GUST] = [-1.3, -4.1, -2.7, 0.0];
    let lift = match kind {
        SoftKind::Stranded => 0.0,
        SoftKind::Drifting => -2.0,
        _ => 0.36,
    };
    for index in 0..PATCH_SIDE * PATCH_SIDE {
        row[at::PATCH + index / 4][index % 4] = lift + 0.0125 * ((index * 7) % 5) as f32;
    }
    row[at::SLOPE][3] = 0.8;
    match kind {
        SoftKind::Net => {
            row[at::SEA] = [1.0, 0.4, 0.1, -0.2];
            row[at::SLOPE][..2].copy_from_slice(&[0.05, -0.03]);
        }
        SoftKind::Drifting => {
            row[at::SEA] = [0.3, 0.6, 0.1, -0.3];
            row[at::MOTION] = [0.1, 0.05, 0.0, 0.0];
            row[at::STUFF][3] = 0.7;
        }
        SoftKind::Sail => row[at::PINS + thing.ties[0].corner][2] = 0.0,
        _ => {}
    }
    let node = |column: usize, row: usize| cast.home[row * side + column].truncate();
    let (radius, tall) = if is_jelly { (0.08, 0.3) } else { (0.2, 1.0) };
    put(&mut row, at::PUSHERS, node(side / 4, side / 2) + Vec3::new(radius * 0.8, -tall * 0.5, 0.03), radius);
    row[at::PUSHERS + 1][0] = tall;
    put(&mut row, at::KNOCK, node(side * 3 / 4, side / 2), if is_jelly { 0.1 } else { 0.5 });
    put(&mut row, at::KICK, Vec3::new(1.5, 1.0, -1.0), 0.0);
    row
}

#[test]
fn the_shader_moves_every_kind_the_way_the_twin_does() {
    let _serial = render_lock();
    let side = SoftTier::Low.side();
    let ground = PlanetGround::sampled(|_, _, _| 2.0);
    let root = Spot { place: HERE, height_mm: ground.height_mm(HERE) };
    let of = |kind: SoftKind| jelly(kind, soft_key(HERE.chunk(), 2), root, 77);
    let things = [sheet_of(SoftKind::Sail, &ground, HERE), sheet_of(SoftKind::Flag, &ground, HERE), net_between(&ground, HERE), of(SoftKind::Stranded), of(SoftKind::Drifting)];
    let slots = [2, 0, 11, 5, 7];

    let mut nodes = vec![0.0f32; node_buffer_bytes(side) as usize / 4];
    let mut rows: Box<Rows> = Box::new([[[0.0; 4]; TEXELS]; ROWS]);
    let mut twins = Vec::new();
    for (thing, slot) in things.iter().zip(slots) {
        let hung = cast(&CHART, &grid::Frame::at(&CHART, Fine::of(thing.root)), thing, side);
        let start = slot * side * side * NODE_FLOATS;
        nodes[start..start + side * side * NODE_FLOATS].copy_from_slice(fill_of(slot, &hung).nodes.as_flattened());
        rows[slot] = tried(thing, &hung);
        twins.push(Twin::new(rows[slot], hung));
    }
    for row in rows.iter_mut() {
        row[at::STEP] = [STEPS as f32, SHARE, 0.0, 0.0];
    }
    for (group, slot) in slots.into_iter().enumerate() {
        rows[group][at::MAP][0] = slot as f32;
    }
    let mut unknocked = rows.clone();
    for row in unknocked.iter_mut() {
        row[at::KNOCK] = [0.0; 4];
    }
    let frames: Vec<Box<Rows>> = (0..FRAMES).map(|frame| if frame == 0 { rows.clone() } else { unknocked.clone() }).collect();

    let bench = Bench::new(bytemuck::cast_slice(&nodes), side);
    bench.solve(&frames, slots.len() as u32);
    let (solved, pose) = bench.read(side);

    for ((thing, slot), twin) in things.iter().zip(slots).zip(&mut twins) {
        let kind = thing.kind;
        for _ in 0..FRAMES {
            twin.run(STEPS);
            twin.row[at::KNOCK] = [0.0; 4];
        }
        let shown: Vec<Vec4> = twin.last.iter().zip(&twin.at).map(|(last, at)| last.lerp(*at, SHARE)).collect();
        let normals = normals_of(&shown, side, kind.is_jelly());
        let mut moved = 0.0f32;
        for index in 0..side * side {
            let start = (slot * side * side + index) * NODE_FLOATS;
            let node = Vec4::from_slice(&solved[start..start + 4]);
            let wanted = twin.at[index];
            let off = (node - wanted).truncate().length();
            assert!(off < NEAR_M, "{kind:?} node {index}: the shader has {node}, the twin {wanted}, {off} m apart");
            if twin.water_depth(wanted.truncate()).abs() > 0.02 {
                assert!((node.w - wanted.w).abs() < 1e-3, "{kind:?} node {index} is {} wet, the twin {}", node.w, wanted.w);
            }
            moved = moved.max((wanted - twin.home[index]).truncate().length());

            let line = (slot * side + index / side) * POSE_ROW_BYTES as usize / 4;
            let texel = |column: usize| Vec3::from_slice(&pose[line + column * 4..line + column * 4 + 3]);
            assert!((texel(index % side) - shown[index].truncate()).length() < NEAR_M, "{kind:?} node {index} is drawn away from where it is");
            let turned = texel(index % side + side);
            assert!((turned.length() - 1.0).abs() < 1e-3, "{kind:?} node {index} has a normal {turned}");
            if (2..side - 2).contains(&(index / side)) {
                assert!(turned.dot(normals[index]) > 0.99, "{kind:?} node {index} faces {turned}, the twin {}", normals[index]);
            }
        }
        assert!(moved > NEAR_M * 10.0, "{kind:?} moved only {moved} m, too little to compare");
    }
    let empty = side * side * NODE_FLOATS;
    assert!(solved[empty..2 * empty].iter().all(|float| *float == 0.0), "a slot nobody sits in was written");
}
