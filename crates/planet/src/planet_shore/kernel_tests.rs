use super::gpu::{DRIVE_SIDE, GRID_WORKGROUP, ShoreParams, ShoreTier, TOUCH_BYTES, shore_params_bytes};
use super::source::{far_text, sources};
use super::touch::{TOUCHES_PER_FRAME, Touch};
use super::twin::{Pool, Water, between};
use crate::offscreen::{headless_app, render_lock};
use bevy::math::IVec2;
use bevy::prelude::*;
use bevy::render::RenderApp;
use bevy::render::render_resource::{
    BindGroupDescriptor, BindGroupEntry, BindingResource, BufferDescriptor, BufferInitDescriptor, BufferUsages, CommandEncoderDescriptor, ComputePassDescriptor, Extent3d, MapMode, Origin3d,
    PipelineCompilationOptions, PollType, RawComputePipelineDescriptor, ShaderModule, ShaderModuleDescriptor, ShaderSource, TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo,
    Texture, TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
};
use bevy::render::renderer::{RenderDevice, RenderQueue};

const SIZE: i32 = 64;
const CELLS: usize = (SIZE * SIZE) as usize;
const CELL_M: f32 = 0.3125;
const STEP_S: f32 = 1.0 / 60.0;
const TIDE_M: f32 = 0.13;
const NEAR: f32 = 5e-4;
const GARBAGE: [f32; 4] = [99.0, 77.0, -77.0, 9.0];

type Texels = Vec<[f32; 4]>;

struct Bench {
    app: App,
    module: ShaderModule,
}

impl Bench {
    fn new() -> Bench {
        let mut app = headless_app();
        app.finish();
        app.cleanup();
        app.update();
        let text = sources(&far_text()).unwrap().sim;
        let module = app.sub_app(RenderApp).world().resource::<RenderDevice>().wgpu_device().create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(text.into()) });
        Bench { app, module }
    }

    fn device(&self) -> &RenderDevice {
        self.app.sub_app(RenderApp).world().resource::<RenderDevice>()
    }

    fn queue(&self) -> &RenderQueue {
        self.app.sub_app(RenderApp).world().resource::<RenderQueue>()
    }

    fn extent() -> Extent3d {
        Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 }
    }

    fn layout() -> TexelCopyBufferLayout {
        TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE as u32 * 16), rows_per_image: None }
    }

    fn whole(texture: &Texture) -> TexelCopyTextureInfo<'_> {
        TexelCopyTextureInfo { texture, mip_level: 0, origin: Origin3d::ZERO, aspect: TextureAspect::All }
    }

    fn texture(&self, texels: Option<&Texels>) -> Texture {
        let texture = self.device().create_texture(&TextureDescriptor {
            label: None,
            size: Self::extent(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba32Float,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::STORAGE_BINDING | TextureUsages::COPY_DST | TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        if let Some(texels) = texels {
            self.queue().write_texture(Self::whole(&texture), bytemuck::cast_slice(texels), Self::layout(), Self::extent());
        }
        texture
    }

    fn read(&self, texture: &Texture) -> Texels {
        let staging = self.device().create_buffer(&BufferDescriptor { label: None, size: CELLS as u64 * 16, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut encoder = self.device().create_command_encoder(&CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(Self::whole(texture), TexelCopyBufferInfo { buffer: &staging, layout: Self::layout() }, Self::extent());
        self.queue().submit(std::iter::once(encoder.finish()));
        staging.slice(..).map_async(MapMode::Read, |result| result.unwrap());
        self.device().wgpu_device().poll(PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let bytes = staging.slice(..).get_mapped_range().unwrap().to_vec();
        staging.unmap();
        bytes.chunks_exact(16).map(|texel| std::array::from_fn(|c| f32::from_le_bytes(texel[c * 4..c * 4 + 4].try_into().unwrap()))).collect()
    }

    fn run(&self, entry: &str, read: &[(u32, &Texels)], written: &[u32], held: &[(u32, Vec<u8>)]) -> Vec<Texels> {
        let device = self.device();
        let inputs: Vec<(u32, Texture)> = read.iter().map(|(binding, texels)| (*binding, self.texture(Some(texels)))).collect();
        let outputs: Vec<(u32, Texture)> = written.iter().map(|binding| (*binding, self.texture(None))).collect();
        let views: Vec<_> = inputs.iter().chain(&outputs).map(|(binding, texture)| (*binding, texture.create_view(&TextureViewDescriptor::default()))).collect();
        let buffers: Vec<_> =
            held.iter().map(|(binding, bytes)| (*binding, device.create_buffer_with_data(&BufferInitDescriptor { label: None, contents: bytes, usage: BufferUsages::STORAGE }))).collect();
        let pipeline = device.create_compute_pipeline(&RawComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &self.module,
            entry_point: Some(entry),
            compilation_options: PipelineCompilationOptions::default(),
            cache: None,
        });
        let mut entries: Vec<BindGroupEntry> = views.iter().map(|(binding, view)| BindGroupEntry { binding: *binding, resource: BindingResource::TextureView(view) }).collect();
        entries.extend(buffers.iter().map(|(binding, buffer)| BindGroupEntry { binding: *binding, resource: buffer.as_entire_binding() }));
        let group = device.wgpu_device().create_bind_group(&BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &entries });
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            let across = (SIZE as u32).div_ceil(GRID_WORKGROUP);
            pass.dispatch_workgroups(across, across, 1);
        }
        self.queue().submit(std::iter::once(encoder.finish()));
        outputs.iter().map(|(_, texture)| self.read(texture)).collect()
    }
}

struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / 16_777_216.0
    }

    fn within(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.roll()
    }
}

struct Case {
    origin: IVec2,
    came_from: IVec2,
    pool: Pool,
    params: ShoreParams,
    edges: Vec<f32>,
}

fn slot(origin: IVec2, x: i32, y: i32) -> usize {
    ((origin.y + y).rem_euclid(SIZE) * SIZE + (origin.x + x).rem_euclid(SIZE)) as usize
}

impl Case {
    fn new(seed: u64, came_from: IVec2, touches: Vec<Touch>, [cell_m, step_s]: [f32; 2]) -> Case {
        let mut dice = Dice(seed);
        let beds: Vec<f32> = (0..CELLS).map(|_| dice.within(-3.0, 1.0)).collect();
        let mut pool = Pool::new([SIZE, SIZE], cell_m, step_s, TIDE_M, |at| beds[((at[1] / cell_m) as i32 * SIZE + (at[0] / cell_m) as i32) as usize]);
        for water in &mut pool.water {
            let kind = dice.roll();
            let depth = if kind < 0.25 { 0.0 } else if kind < 0.45 { dice.within(0.001, 0.02) } else { dice.within(0.02, 2.5) };
            *water = Water { depth, u: dice.within(-2.0, 2.0), v: dice.within(-2.0, 2.0), breaking: dice.roll() };
        }
        let side = DRIVE_SIDE as usize;
        let edges: Vec<f32> = (0..2 * side * side).map(|_| TIDE_M + dice.within(-0.3, 0.3)).collect();
        let span = SIZE as f32 * cell_m;
        let sea = edges.clone();
        pool.sea = Box::new(move |time, at| between(if time < 0.0 { &sea[side * side..] } else { &sea }, side, at.map(|c| c / span)));
        pool.inward = [0.6, 0.8];
        pool.frame_s = step_s * 4.0;
        pool.touches = touches;
        let origin = IVec2::new(-13, 21);
        let params = ShoreParams {
            half_m: span * 0.5,
            cell_m,
            origin,
            previous_origin: origin + came_from,
            inward: Vec2::new(0.6, 0.8),
            size: SIZE,
            step_s,
            frame_s: pool.frame_s,
            tide: TIDE_M,
            touches: pool.touches.len() as u32,
            ..default()
        };
        Case { origin, came_from, pool, params, edges }
    }

    fn is_new(&self, x: i32, y: i32) -> bool {
        let (px, py) = (x - self.came_from.x, y - self.came_from.y);
        !((0..SIZE).contains(&px) && (0..SIZE).contains(&py))
    }

    fn laid(&self, texel: impl Fn(usize, i32, i32) -> [f32; 4]) -> Texels {
        let mut texels = vec![[0.0; 4]; CELLS];
        for y in 0..SIZE {
            for x in 0..SIZE {
                texels[slot(self.origin, x, y)] = texel((y * SIZE + x) as usize, x, y);
            }
        }
        texels
    }

    fn touches(&self) -> Vec<u8> {
        let mut touches = [Touch::default(); TOUCHES_PER_FRAME];
        touches[..self.pool.touches.len()].copy_from_slice(&self.pool.touches);
        let bytes = bytemuck::cast_slice(&touches).to_vec();
        assert_eq!(bytes.len() as u64, TOUCH_BYTES);
        bytes
    }

    fn compare(mut self, bench: &Bench, entry: &str, twin: fn(&mut Pool)) {
        let bed = self.laid(|at, _, _| [self.pool.bed[at], 0.0, 0.0, 0.0]);
        let water = self.laid(|at, x, y| {
            let Water { depth, u, v, breaking } = self.pool.water[at];
            if self.is_new(x, y) { GARBAGE } else { [depth, u, v, breaking] }
        });
        let mut held = vec![(0, shore_params_bytes(&self.params)), (8, [bytemuck::cast_slice(&self.edges), &vec![0; self.edges.len() * 8]].concat())];
        if entry == "momentum" {
            held.push((10, self.touches()));
        }
        let shown = bench.run(entry, &[(1, &bed), (2, &water)], &[3], &held).remove(0);
        self.pool.forget(self.came_from.to_array());
        let before = self.pool.water.clone();
        twin(&mut self.pool);
        let mut moved = 0;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let at = (y * SIZE + x) as usize;
                let Water { depth, u, v, breaking } = self.pool.water[at];
                let got = shown[slot(self.origin, x, y)];
                for (name, want, got) in [("depth", depth, got[0]), ("u", u, got[1]), ("v", v, got[2]), ("breaking", breaking, got[3])] {
                    assert!((want - got).abs() < NEAR, "{entry} {name} at {x} {y}: the twin says {want}, the shader {got}");
                }
                moved += usize::from(self.pool.water[at] != before[at]);
            }
        }
        assert!(moved > CELLS / 2, "{entry} changed only {moved} cells, so the comparison shows nothing");
    }
}

fn bodies() -> Vec<Touch> {
    vec![
        Touch { at: [-4.0, 1.5], radius: 1.4, push: 2.0, along: [0.5, -0.7], wet: 1.0, foam: 0.4 },
        Touch { at: [3.0, 3.0], radius: 0.6, push: -1.0, along: [0.0, 0.0], wet: 0.5, foam: 0.0 },
        Touch { at: [2.0, -5.0], radius: 3.0, push: 0.3, along: [-1.5, 0.2], wet: 0.0, foam: 1.0 },
    ]
}

#[test]
fn the_shader_moves_water_exactly_as_the_twin_does() {
    let _serial = render_lock();
    let bench = Bench::new();
    for (seed, came_from) in [(0x9e37_79b9, IVec2::ZERO), (0x1234_5678_9abc, IVec2::new(-8, 16)), (77, IVec2::new(SIZE * 4, 0))] {
        for tier in ShoreTier::ALL {
            let grid = [tier.cell_m() as f32, tier.step_s() as f32];
            Case::new(seed, came_from, Vec::new(), grid).compare(&bench, "continuity", Pool::continuity);
            Case::new(seed, came_from, Vec::new(), grid).compare(&bench, "momentum", Pool::momentum);
            Case::new(seed, came_from, bodies(), grid).compare(&bench, "momentum", Pool::momentum);
        }
    }
}

#[test]
fn a_wet_body_marks_dry_sand_only_where_it_touched_and_the_mark_dries() {
    let _serial = render_lock();
    let bench = Bench::new();
    let origin = IVec2::new(-13, 21);
    let dry_sand: Texels = vec![[TIDE_M + 2.0, 0.0, TIDE_M + 2.0, 0.0]; CELLS];
    let nothing: Texels = vec![[0.0; 4]; CELLS];
    let react = |air: &Texels, touches: &[Touch], frame_s: f32| {
        let mut bodies = [Touch::default(); TOUCHES_PER_FRAME];
        bodies[..touches.len()].copy_from_slice(touches);
        let params = ShoreParams {
            half_m: SIZE as f32 * CELL_M * 0.5,
            cell_m: CELL_M,
            origin,
            previous_origin: origin,
            size: SIZE,
            step_s: STEP_S,
            frame_s,
            tide: TIDE_M,
            touches: touches.len() as u32,
            ..default()
        };
        let held = [(0, shore_params_bytes(&params)), (10, bytemuck::cast_slice(&bodies).to_vec())];
        bench.run("react", &[(1, &dry_sand), (2, &nothing), (4, air), (6, &nothing)], &[5, 7], &held).remove(0)
    };
    let foot = Touch { at: [0.0, 0.0], radius: 0.9, push: 0.0, along: [0.0, 0.0], wet: 0.9, foam: 1.0 };
    let marked = react(&nothing, &[foot], STEP_S);
    let (under, aside) = (slot(origin, SIZE / 2, SIZE / 2), slot(origin, SIZE / 2 + 8, SIZE / 2));
    assert!((marked[under][2] - 0.9).abs() < 0.02 && marked[under][3] > 0.5, "{:?}", marked[under]);
    assert_eq!(marked[aside], [0.0; 4]);
    assert_eq!(marked[under][0], 0.0, "foam needs water");
    let later = react(&marked, &[], 34.0);
    assert!((0.2..0.5).contains(&later[under][2]), "after one drying time the mark is {}", later[under][2]);
}

#[test]
fn a_footfall_in_water_lays_lace_that_is_still_there_seconds_later() {
    let _serial = render_lock();
    let bench = Bench::new();
    let origin = IVec2::new(-13, 21);
    let bed: Texels = vec![[TIDE_M - 0.5, 0.0, TIDE_M - 0.5, 0.0]; CELLS];
    let water: Texels = vec![[0.5, 0.0, 0.0, 0.0]; CELLS];
    let still: Texels = vec![[0.0; 4]; CELLS];
    let react = |air: &Texels, touches: &[Touch], frame_s: f32| {
        let mut bodies = [Touch::default(); TOUCHES_PER_FRAME];
        bodies[..touches.len()].copy_from_slice(touches);
        let params = ShoreParams { half_m: SIZE as f32 * CELL_M * 0.5, cell_m: CELL_M, origin, previous_origin: origin, size: SIZE, step_s: STEP_S, frame_s, surf_passed: frame_s, tide: TIDE_M, strength: 1.0, touches: touches.len() as u32, ..default() };
        let held = [(0, shore_params_bytes(&params)), (10, bytemuck::cast_slice(&bodies).to_vec())];
        bench.run("react", &[(1, &bed), (2, &water), (4, air), (6, &still)], &[5, 7], &held).remove(0)
    };
    let foot = Touch { at: [0.0, 0.0], radius: 0.9, push: 0.0, along: [0.0, 0.0], wet: 1.0, foam: 0.9 };
    let under = slot(origin, SIZE / 2, SIZE / 2);
    let mut air = react(&still, &[foot], STEP_S);
    assert!(air[under][1] > 0.8, "the footfall laid {} of lace", air[under][1]);
    for _ in 0..12 {
        air = react(&air, &[], 0.25);
    }
    assert!(air[under][1] > 0.4, "three seconds after a footfall the lace is {}", air[under][1]);
}

#[test]
fn water_that_is_not_shown_yet_gathers_no_foam() {
    let _serial = render_lock();
    let bench = Bench::new();
    let origin = IVec2::new(-13, 21);
    let bed: Texels = vec![[TIDE_M - 0.5, 0.0, TIDE_M - 0.5, 0.0]; CELLS];
    let breaker: Texels = vec![[0.5, 0.0, 0.0, 1.0]; CELLS];
    let still: Texels = vec![[0.0; 4]; CELLS];
    let foamy: Texels = vec![[1.0, 1.0, 1.0, 1.0]; CELLS];
    let foam = |strength: f32| {
        let params = ShoreParams { half_m: SIZE as f32 * CELL_M * 0.5, cell_m: CELL_M, origin, previous_origin: origin, size: SIZE, step_s: STEP_S, frame_s: STEP_S, tide: TIDE_M, strength, ..default() };
        let held = [(0, shore_params_bytes(&params)), (10, bytemuck::cast_slice(&[Touch::default(); TOUCHES_PER_FRAME]).to_vec())];
        let air = bench.run("react", &[(1, &bed), (2, &breaker), (4, &foamy), (6, &still)], &[5, 7], &held).remove(0);
        let middle = air[slot(origin, SIZE / 2, SIZE / 2)];
        (middle[0], middle[1])
    };
    assert_eq!(foam(0.0), (0.0, 0.0));
    let (fresh, lace) = foam(0.02);
    assert!(fresh > 0.5 && lace > 0.5, "shown water lost its foam: {fresh} {lace}");
}

#[test]
fn foam_ages_by_the_sea_time_that_passed_when_the_water_falls_behind() {
    let _serial = render_lock();
    let bench = Bench::new();
    let origin = IVec2::new(-13, 21);
    let bed: Texels = vec![[TIDE_M - 0.5, 0.0, TIDE_M - 0.5, 0.0]; CELLS];
    let water: Texels = vec![[0.5, 0.0, 0.0, 0.0]; CELLS];
    let still: Texels = vec![[0.0; 4]; CELLS];
    let foamy: Texels = vec![[1.0, 1.0, 1.0, 1.0]; CELLS];
    let lace = |surf_passed: f32| {
        let params = ShoreParams { half_m: SIZE as f32 * CELL_M * 0.5, cell_m: CELL_M, origin, previous_origin: origin, size: SIZE, step_s: STEP_S, frame_s: STEP_S, surf_passed, tide: TIDE_M, strength: 1.0, ..default() };
        let held = [(0, shore_params_bytes(&params)), (10, bytemuck::cast_slice(&[Touch::default(); TOUCHES_PER_FRAME]).to_vec())];
        let air = bench.run("react", &[(1, &bed), (2, &water), (4, &foamy), (6, &still)], &[5, 7], &held).remove(0);
        air[slot(origin, SIZE / 2, SIZE / 2)][1]
    };
    assert_eq!(lace(0.0), lace(STEP_S), "water that keeps time ages its foam by its own steps");
    assert!(lace(0.2) < lace(STEP_S) - 0.005, "late water kept its foam: {} against {}", lace(0.2), lace(STEP_S));
    assert_eq!(lace(60.0), lace(0.25), "one frame aged the foam without limit");
}

fn laid_from(origin: IVec2, texel: impl Fn(i32, i32) -> [f32; 4]) -> Texels {
    let mut texels = vec![[0.0; 4]; CELLS];
    for y in 0..SIZE {
        for x in 0..SIZE {
            texels[slot(origin, x, y)] = texel(x, y);
        }
    }
    texels
}

#[test]
fn water_is_drawn_at_its_own_level_and_never_on_a_trunk_or_on_dry_sand() {
    const RISE_PER_CELL_M: f32 = 0.02;
    const FILM_M: f32 = 0.02;
    let _serial = render_lock();
    let bench = Bench::new();
    let origin = IVec2::new(-13, 21);
    let trunk = |x: i32, y: i32| -> f32 {
        match (x, y) {
            (50..=51, 20..=21) => 4.0,
            (10..=11, 40..=41) => 3.0,
            (33, 10) => 4.0,
            _ => 0.0,
        }
    };
    let sand = |x: i32| TIDE_M + (x - 32) as f32 * RISE_PER_CELL_M;
    let is_film = |x: i32, y: i32| (44..=46).contains(&x) && (30..=33).contains(&y);
    let depth = |x: i32, y: i32| {
        if is_film(x, y) { FILM_M } else { (TIDE_M - sand(x) - trunk(x, y)).max(0.0) }
    };
    let bed = laid_from(origin, |x, y| [sand(x) + trunk(x, y), 0.0, sand(x), trunk(x, y)]);
    let water = laid_from(origin, |x, y| [depth(x, y), 0.0, 0.0, 0.0]);
    let params = ShoreParams { half_m: SIZE as f32 * CELL_M * 0.5, cell_m: CELL_M, origin, previous_origin: origin, size: SIZE, step_s: STEP_S, frame_s: STEP_S, tide: TIDE_M, ..default() };
    let surface = bench.run("compose_surface", &[(1, &bed), (2, &water)], &[9], &[(0, shore_params_bytes(&params))]).remove(0);
    let around = |x: i32, y: i32| (-1..=1).flat_map(move |dy| (-1..=1).map(move |dx| ((x + dx).clamp(0, SIZE - 1), (y + dy).clamp(0, SIZE - 1))));
    for y in 0..SIZE {
        for x in 0..SIZE {
            let level = surface[slot(origin, x, y)][0];
            let highest = around(x, y).filter(|&(x, y)| depth(x, y) > 0.0).map(|(x, y)| sand(x) + trunk(x, y) + depth(x, y)).fold(f32::NEG_INFINITY, f32::max);
            if depth(x, y) == 0.0 && trunk(x, y) == 0.0 {
                assert!(level < sand(x) - 0.003, "dry sand at {x} {y} shows {} m of water", level - sand(x));
            } else if highest.is_finite() {
                assert!(level <= highest + 1e-4, "the water at {x} {y} is drawn {} m above the highest beside it", level - highest);
            } else {
                assert!(level < sand(x), "a trunk on dry sand at {x} {y} carries water {} m up", level - sand(x));
            }
        }
    }
    let beside = surface[slot(origin, 10, 40)][0];
    assert!((beside - TIDE_M).abs() < 1e-3, "the sheet has a hole at the trunk in the water: {beside}");
}
