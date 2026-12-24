use std::cell::{Cell, RefCell};
use std::num::NonZeroU64;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use jayzee_spawn::draw::lists::{Bounds, Draw, Form, Level, Lists, Part, Placed, View};
use jayzee_spawn::draw::state::{State, texture_format, view_dimension};
use jayzee_spawn::memory;
use js_sys::{Array, Function, Uint8Array};
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast, JsValue};
use wgpu::{
    Adapter, BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor, BindingResource, Buffer, BufferBinding, BufferDescriptor, BufferUsages, Color, CommandEncoder, CommandEncoderDescriptor, ComputePassDescriptor,
    ComputePipeline, ComputePipelineDescriptor, CopyExternalImageDestInfo, CopyExternalImageSourceInfo, CurrentSurfaceTexture, Device, Extent3d, ExternalImageSource, FragmentState, IndexFormat, LoadOp, MapMode, MultisampleState, Operations, Origin2d, Origin3d,
    PipelineCompilationOptions, PipelineLayoutDescriptor, PredefinedColorSpace, Queue, RenderPass, RenderPassColorAttachment, RenderPassDepthStencilAttachment, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, Sampler,
    ShaderModuleDescriptor, ShaderSource, StoreOp, Surface, SurfaceConfiguration, SurfaceTexture, TexelCopyBufferInfo, TexelCopyBufferLayout, TexelCopyTextureInfo, Texture, TextureAspect, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages, TextureView, TextureViewDescriptor,
    TextureViewDimension, VertexBufferLayout, VertexState,
};

const CAMERAS: u32 = 1;
const FIELDS: u32 = 2;
const PASSES: u32 = 3;
const FOURS: u32 = 4;
const ROWS: u32 = 5;
const ZEROS: u32 = 6;
const LONE: u32 = 7;
const CAMERA_STRIDE: u32 = 512;
const PASS_STRIDE: u32 = 256;
const CAMERA_WORDS_BYTES: u64 = 464;
const PASS_BYTES: u64 = 48;
const PENDING: u8 = 0;
const READY: u8 = 1;
const FAILED: u8 = 2;
const EACH_FIXED: u32 = 1;
const EACH_FIELD: u32 = 2;
const EACH_COUNTED: u32 = 3;
const EACH_PACKED: u32 = 4;
const PACK_SPARE: u64 = 512;
const METERED: u32 = 256;
const METER_BYTES: u64 = 16 * METERED as u64;
const METER_TURNS: u32 = 8;

const COMMON: &str = "bind 0 0 7 dynamic\nbind 0 1 7 uniform\nbind 0 2 7 read\nbind 0 3 7 dynamic\nbind 0 4 7 sampler filtering\nbind 0 5 7 sampler nearest\nbind 0 6 7 sampler filtering\nbind 0 7 7 sampler comparison\nbind 0 8 7 uniform";

const SHOWN: &str = "@group(0) @binding(0) var from_: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;
struct Spot { @builtin(position) at: vec4f, @location(0) uv: vec2f }
@vertex fn corner(@builtin(vertex_index) i: u32) -> Spot { let p = vec2f(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0); return Spot(vec4f(p, 0.0, 1.0), vec2f(0.5, -0.5) * p + 0.5); }
@fragment fn plain(s: Spot) -> @location(0) vec4f { return vec4f(textureSampleLevel(from_, smooth_, s.uv, 0.0).rgb, 1.0); }";

enum Pipe {
    Draws(RenderPipeline),
    Counts(ComputePipeline),
}

struct Program {
    state: Rc<Cell<u8>>,
    fault: Rc<RefCell<String>>,
    pipe: Rc<RefCell<Option<Pipe>>>,
    layout: BindGroupLayout,
}

struct Picture {
    texture: Texture,
    dimension: TextureDimension,
}

struct Meter {
    set: wgpu::QuerySet,
    stamps: Buffer,
    read: Buffer,
    used: u32,
    turn: u32,
    on: bool,
}

struct Span {
    set: wgpu::QuerySet,
    first: u32,
}

#[derive(Clone, Copy, Default)]
struct Entry {
    program: u32,
    alone: u32,
    group: u32,
    vertices: u32,
    each: u32,
    a: u32,
    b: u32,
    index: u32,
    index_first: u32,
    copied: bool,
}

struct Glass {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    asked: Option<u32>,
    picture: Option<SurfaceTexture>,
}

struct Round {
    camera: u32,
    own: u32,
    stencil: u32,
    blend: Color,
    viewport: [f32; 4],
    scissor: [u32; 4],
    depth: Option<u32>,
    depth_layer: u32,
    depth_load: bool,
    depth_clear: f32,
    colours: Vec<Coloured>,
    items: Vec<[u32; 5]>,
}

struct Coloured {
    id: u32,
    layer: u32,
    mip: u32,
    load: bool,
    clear: Color,
}

struct Count {
    camera: u32,
    own: u32,
    program: u32,
    group: u32,
    groups: [u32; 3],
    counts: u32,
    offset: u32,
}

enum Order {
    Round(Round),
    Count(Count),
    Copy { is_buffer: bool, from: u32, to: u32 },
    CopyLayer { from: u32, to: u32, layer: u32 },
    CopyWords { from: u32, from_offset: u64, to: u32, to_offset: u64, size: u64 },
    ReadBuffer { from: Buffer, offset: u64, to: Buffer, size: u64 },
    ReadTexture { from: Texture, mip: u32, at: [u32; 3], size: Extent3d, bytes_per_row: u32, to: Buffer },
}

struct Asked {
    from: Buffer,
    bytes: u64,
    answer: Function,
}

pub struct Drawer {
    device: Device,
    queue: Queue,
    encoder: Option<CommandEncoder>,
    orders: Vec<Order>,
    buffers: Vec<Option<Buffer>>,
    pictures: Vec<Option<Picture>>,
    programs: Vec<Option<Program>>,
    groups: Vec<Option<BindGroup>>,
    tables: Vec<Vec<Option<Entry>>>,
    batches: Vec<Vec<[u32; 10]>>,
    lists: Lists,
    common_layout: BindGroupLayout,
    common: Option<BindGroup>,
    samplers: [Sampler; 4],
    asked: Vec<Asked>,
    counts: Vec<u32>,
    left_pictures: Vec<Texture>,
    left_buffers: Vec<Buffer>,
    meter: Option<Meter>,
    lags: Arc<AtomicBool>,
    lag: Arc<AtomicU32>,
    open: Arc<AtomicU32>,
    is_fenced: bool,
    dirty: Vec<Range<u32>>,
    glass: Glass,
    show_layout: BindGroupLayout,
    show_pipe: Option<RenderPipeline>,
    show_group: Option<(u32, BindGroup)>,
    draws: u32,
}

thread_local! {
    static DRAWER: RefCell<Option<Drawer>> = const { RefCell::new(None) };
}

fn with<T: Default>(run: impl FnOnce(&mut Drawer) -> T) -> T {
    DRAWER.with_borrow_mut(|drawer| drawer.as_mut().map(run).unwrap_or_default())
}

fn change<T: Default>(run: impl FnOnce(&mut Drawer) -> T) -> T {
    with(|drawer| {
        drawer.encode();
        run(drawer)
    })
}

pub fn acquire() {
    with(Drawer::acquire);
}

pub fn encode() {
    with(Drawer::encode);
}

pub fn show() {
    with(Drawer::show);
}

pub fn submit() {
    with(Drawer::send);
}

pub fn present() {
    with(|drawer| {
        if let Some(picture) = drawer.glass.picture.take() {
            drawer.queue.present(picture);
        }
    });
}

fn bytes_of<T: Copy>(values: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), std::mem::size_of_val(values)) }
}

fn place<T>(slots: &mut Vec<Option<T>>, id: u32, value: Option<T>) {
    let id = id as usize;
    if id >= slots.len() {
        slots.resize_with(id + 1, || None);
    }
    slots[id] = value;
}

fn at<T>(slots: &[Option<T>], id: u32) -> Option<&T> {
    slots.get(id as usize)?.as_ref()
}

pub fn begin(device: Device, queue: Queue, surface: Surface<'static>, adapter: &Adapter) {
    let mut config = surface.get_default_config(adapter, 0, 0).expect("the canvas takes a picture");
    config.usage = TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_DST;
    let sampler = |smooth: bool, repeat: bool, compare: bool| {
        let filter = if smooth { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest };
        let address = if repeat { wgpu::AddressMode::Repeat } else { wgpu::AddressMode::ClampToEdge };
        device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: address,
            address_mode_v: address,
            address_mode_w: address,
            mag_filter: filter,
            min_filter: filter,
            mipmap_filter: if smooth && !compare { wgpu::MipmapFilterMode::Linear } else { wgpu::MipmapFilterMode::Nearest },
            anisotropy_clamp: if repeat { 8 } else { 1 },
            compare: compare.then_some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        })
    };
    let samplers = [sampler(true, false, false), sampler(false, false, false), sampler(true, true, false), sampler(true, false, true)];
    let state = State::read(COMMON).expect("the common bindings are known");
    let common_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &state.groups[0] });
    let show_state = State::read("bind 0 0 2 texture f32 2d\nbind 0 1 2 sampler filtering").expect("the bindings of the glass are known");
    let show_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &show_state.groups[0] });
    let meter = device.features().contains(wgpu::Features::TIMESTAMP_QUERY).then(|| Meter {
        set: device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 2 * METERED }),
        stamps: device.create_buffer(&BufferDescriptor { label: None, size: METER_BYTES, usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC, mapped_at_creation: false }),
        read: device.create_buffer(&BufferDescriptor { label: None, size: METER_BYTES, usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ, mapped_at_creation: false }),
        used: 0,
        turn: 0,
        on: false,
    });
    let mut drawer = Drawer {
        device,
        queue,
        encoder: None,
        orders: Vec::new(),
        buffers: Vec::new(),
        pictures: Vec::new(),
        programs: Vec::new(),
        groups: Vec::new(),
        tables: Vec::new(),
        batches: Vec::new(),
        lists: Lists::default(),
        common_layout,
        common: None,
        samplers,
        asked: Vec::new(),
        counts: Vec::new(),
        left_pictures: Vec::new(),
        left_buffers: Vec::new(),
        meter,
        lags: Arc::default(),
        lag: Arc::default(),
        open: Arc::default(),
        is_fenced: true,
        dirty: Vec::new(),
        glass: Glass { surface, config, asked: None, picture: None },
        show_layout,
        show_pipe: None,
        show_group: None,
        draws: 0,
    };
    let (uniform, vertex) = (BufferUsages::UNIFORM | BufferUsages::COPY_DST, BufferUsages::VERTEX | BufferUsages::COPY_DST);
    for (id, size, usage) in [(CAMERAS, 512 * CAMERA_STRIDE as u64, uniform), (FIELDS, 1024, BufferUsages::STORAGE | BufferUsages::COPY_DST), (PASSES, 512 * 256, uniform), (FOURS, 4096, uniform), (ROWS, 8 << 12, vertex), (ZEROS, 256, vertex), (LONE, 256, vertex)] {
        drawer.make_buffer(id, size, usage);
    }
    let mut lone = [0f32; 64];
    lone[6..10].fill(1.0);
    if let Some(buffer) = at(&drawer.buffers, LONE) {
        drawer.queue.write_buffer(buffer, 0, bytes_of(&lone));
    }
    DRAWER.set(Some(drawer));
}

impl Drawer {
    fn span(&mut self) -> Option<Span> {
        let meter = self.meter.as_mut().filter(|meter| meter.on && meter.used < METERED)?;
        meter.used += 1;
        Some(Span { set: meter.set.clone(), first: 2 * (meter.used - 1) })
    }

    fn submit(&mut self, mut encoder: CommandEncoder) {
        let metered = self.meter.as_mut().filter(|meter| meter.on && meter.used > 0).map(|meter| {
            let bytes = 16 * u64::from(meter.used);
            encoder.resolve_query_set(&meter.set, 0..2 * meter.used, &meter.stamps, 0);
            encoder.copy_buffer_to_buffer(&meter.stamps, 0, &meter.read, 0, bytes);
            meter.on = false;
            (meter.read.clone(), bytes as usize)
        });
        self.queue.submit([encoder.finish()]);
        self.is_fenced = false;
        let (lags, lag) = (self.lags.clone(), self.lag.clone());
        if let Some((read, bytes)) = metered {
            self.lags.store(true, Relaxed);
            let from = read.clone();
            read.map_async(MapMode::Read, .., move |mapped| {
                if mapped.is_ok() {
                    if let Ok(view) = from.get_mapped_range(..) {
                        lag.store(spent(&view[..bytes]).to_bits(), Relaxed);
                    }
                    from.unmap();
                }
                lags.store(false, Relaxed);
            });
        } else if self.meter.is_none() && !self.lags.swap(true, Relaxed) {
            let from = now();
            self.queue.on_submitted_work_done(move || {
                lag.store(((now() - from) as f32).to_bits(), Relaxed);
                lags.store(false, Relaxed);
            });
        }
    }

    fn leave_picture(&mut self, id: u32) {
        if let Some(Some(was)) = self.pictures.get(id as usize) {
            self.left_pictures.push(was.texture.clone());
        }
        if self.show_group.as_ref().is_some_and(|(shown, _)| *shown == id) {
            self.show_group = None;
        }
    }

    fn leave_buffer(&mut self, id: u32) {
        if let Some(Some(was)) = self.buffers.get(id as usize) {
            self.left_buffers.push(was.clone());
        }
    }

    fn make_buffer(&mut self, id: u32, size: u64, usage: BufferUsages) {
        self.leave_buffer(id);
        let buffer = self.device.create_buffer(&BufferDescriptor { label: None, size: size.max(16).next_multiple_of(4), usage, mapped_at_creation: false });
        place(&mut self.buffers, id, Some(buffer));
        if id <= FOURS {
            self.common = None;
        }
    }

    fn take_encoder(&mut self) -> CommandEncoder {
        self.encoder.take().unwrap_or_else(|| self.device.create_command_encoder(&CommandEncoderDescriptor { label: None }))
    }

    fn encode(&mut self) {
        if self.orders.is_empty() {
            return;
        }
        let mut orders = std::mem::take(&mut self.orders);
        let mut encoder = self.take_encoder();
        for order in orders.drain(..) {
            self.encode_one(&mut encoder, order);
        }
        self.encoder = Some(encoder);
        self.orders = orders;
    }

    fn encode_one(&mut self, encoder: &mut CommandEncoder, order: Order) {
        match order {
            Order::Round(round) => {
                self.encode_round(encoder, &round);
            }
            Order::Count(count) => {
                self.encode_count(encoder, &count);
            }
            Order::Copy { is_buffer: true, from, to } => {
                if let (Some(from), Some(to)) = (at(&self.buffers, from), at(&self.buffers, to)) {
                    encoder.copy_buffer_to_buffer(from, 0, to, 0, from.size().min(to.size()));
                }
            }
            Order::Copy { is_buffer: false, from, to } => {
                if let (Some(from), Some(to)) = (at(&self.pictures, from), at(&self.pictures, to)) {
                    let (a, b) = (from.texture.size(), to.texture.size());
                    let shared = Extent3d { width: a.width.min(b.width), height: a.height.min(b.height), depth_or_array_layers: a.depth_or_array_layers.min(b.depth_or_array_layers) };
                    encoder.copy_texture_to_texture(spot(&from.texture, 0, 0, 0, 0), spot(&to.texture, 0, 0, 0, 0), shared);
                }
            }
            Order::CopyLayer { from, to, layer } => {
                if let (Some(from), Some(to)) = (at(&self.pictures, from), at(&self.pictures, to)) {
                    let (a, b) = (from.texture.size(), to.texture.size());
                    let shared = Extent3d { width: a.width.min(b.width), height: a.height.min(b.height), depth_or_array_layers: 1 };
                    encoder.copy_texture_to_texture(spot(&from.texture, 0, 0, 0, layer), spot(&to.texture, 0, 0, 0, layer), shared);
                }
            }
            Order::CopyWords { from, from_offset, to, to_offset, size } => {
                if let (Some(from), Some(to)) = (at(&self.buffers, from), at(&self.buffers, to)) {
                    encoder.copy_buffer_to_buffer(from, from_offset, to, to_offset, size);
                }
            }
            Order::ReadBuffer { from, offset, to, size } => encoder.copy_buffer_to_buffer(&from, offset, &to, 0, size),
            Order::ReadTexture { from, mip, at: [x, y, z], size, bytes_per_row, to } => encoder.copy_texture_to_buffer(
                spot(&from, mip, x, y, z),
                TexelCopyBufferInfo { buffer: &to, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(size.height) } },
                size,
            ),
        }
    }

    fn encode_round(&mut self, encoder: &mut CommandEncoder, round: &Round) -> Option<()> {
        let common = self.common()?;
        let views = round.colours.iter().map(|colour| self.target(colour.id, colour.layer, colour.mip)).collect::<Option<Vec<_>>>()?;
        let deep = match round.depth {
            Some(depth) => Some(self.target(depth, round.depth_layer, 0)?),
            None => None,
        };
        let stencilled = round.depth.and_then(|depth| at(&self.pictures, depth)).is_some_and(|picture| picture.texture.format().has_stencil_aspect());
        let attachments: Vec<_> = round
            .colours
            .iter()
            .zip(&views)
            .map(|(colour, view)| {
                let solid = at(&self.pictures, colour.id).is_some_and(|picture| picture.dimension == TextureDimension::D3);
                Some(RenderPassColorAttachment { view, depth_slice: solid.then_some(colour.layer), resolve_target: None, ops: Operations { load: if colour.load { LoadOp::Load } else { LoadOp::Clear(colour.clear) }, store: StoreOp::Store } })
            })
            .collect();
        let span = self.span();
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &attachments,
            depth_stencil_attachment: deep.as_ref().map(|view| RenderPassDepthStencilAttachment {
                view,
                depth_ops: Some(Operations { load: if round.depth_load { LoadOp::Load } else { LoadOp::Clear(round.depth_clear) }, store: StoreOp::Store }),
                stencil_ops: stencilled.then_some(Operations { load: if round.depth_load { LoadOp::Load } else { LoadOp::Clear(0) }, store: StoreOp::Store }),
            }),
            timestamp_writes: span.as_ref().map(|span| wgpu::RenderPassTimestampWrites { query_set: &span.set, beginning_of_pass_write_index: Some(span.first), end_of_pass_write_index: Some(span.first + 1) }),
            ..Default::default()
        });
        let ([x, y, width, height], [left, top, across, down]) = (round.viewport, round.scissor);
        if width > 0.0 && height > 0.0 {
            pass.set_viewport(x, y, width, height, 0.0, 1.0);
        }
        if across > 0 && down > 0 {
            pass.set_scissor_rect(left, top, across, down);
        }
        pass.set_stencil_reference(round.stencil);
        pass.set_blend_constant(round.blend);
        pass.set_bind_group(0, &common, &[round.camera * CAMERA_STRIDE, round.own * PASS_STRIDE]);
        for &[kind, a, b, c, d] in &round.items {
            match kind {
                1 => self.draw_list(&mut pass, a, b, c),
                4 => self.draw_batch(&mut pass, a, b, c),
                2 | 3 => {
                    let Some(group) = at(&self.groups, b) else { continue };
                    let set = self.pipe(a, |pipe| match pipe {
                        Pipe::Draws(pipe) => pass.set_pipeline(pipe),
                        Pipe::Counts(_) => {}
                    });
                    if set.is_none() {
                        continue;
                    }
                    pass.set_bind_group(1, group, &[]);
                    if kind == 2 {
                        pass.draw(0..c, 0..d);
                    } else if let Some(counts) = at(&self.buffers, c) {
                        pass.draw_indirect(counts, u64::from(d));
                    }
                    self.draws += 1;
                }
                _ => {}
            }
        }
        Some(())
    }

    fn encode_count(&mut self, encoder: &mut CommandEncoder, count: &Count) -> Option<()> {
        let common = self.common()?;
        let span = self.span();
        let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor {
            label: None,
            timestamp_writes: span.as_ref().map(|span| wgpu::ComputePassTimestampWrites { query_set: &span.set, beginning_of_pass_write_index: Some(span.first), end_of_pass_write_index: Some(span.first + 1) }),
        });
        let group = at(&self.groups, count.group)?;
        self.pipe(count.program, |pipe| match pipe {
            Pipe::Counts(pipe) => pass.set_pipeline(pipe),
            Pipe::Draws(_) => {}
        })?;
        pass.set_bind_group(0, &common, &[count.camera * CAMERA_STRIDE, count.own * PASS_STRIDE]);
        pass.set_bind_group(1, group, &[]);
        let [x, y, z] = count.groups;
        match at(&self.buffers, count.counts) {
            Some(counts) => pass.dispatch_workgroups_indirect(counts, u64::from(count.offset)),
            None => pass.dispatch_workgroups(x, y, z),
        }
        Some(())
    }

    fn send(&mut self) {
        if let Some(encoder) = self.encoder.take() {
            self.submit(encoder);
        }
        for asked in self.asked.drain(..) {
            let from = asked.from.clone();
            asked.from.map_async(MapMode::Read, .., move |mapped| {
                let bytes = if mapped.is_ok() { from.get_mapped_range(..).ok().map(|view| Uint8Array::from(&view[..asked.bytes as usize])) } else { None };
                let _ = asked.answer.call1(&JsValue::NULL, &bytes.map_or(JsValue::NULL, JsValue::from));
                from.destroy();
            });
        }
    }

    fn common(&mut self) -> Option<BindGroup> {
        if self.common.is_none() {
            let part = |id: u32, size: Option<u64>| Some(BindingResource::Buffer(BufferBinding { buffer: at(&self.buffers, id)?, offset: 0, size: size.and_then(NonZeroU64::new) }));
            let entries = [
                BindGroupEntry { binding: 0, resource: part(CAMERAS, Some(CAMERA_WORDS_BYTES))? },
                BindGroupEntry { binding: 1, resource: part(CAMERAS, Some(120 * CAMERA_STRIDE as u64))? },
                BindGroupEntry { binding: 2, resource: part(FIELDS, None)? },
                BindGroupEntry { binding: 3, resource: part(PASSES, Some(PASS_BYTES))? },
                BindGroupEntry { binding: 4, resource: BindingResource::Sampler(&self.samplers[0]) },
                BindGroupEntry { binding: 5, resource: BindingResource::Sampler(&self.samplers[1]) },
                BindGroupEntry { binding: 6, resource: BindingResource::Sampler(&self.samplers[2]) },
                BindGroupEntry { binding: 7, resource: BindingResource::Sampler(&self.samplers[3]) },
                BindGroupEntry { binding: 8, resource: part(FOURS, None)? },
            ];
            self.common = Some(self.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.common_layout, entries: &entries }));
        }
        self.common.clone()
    }

    fn view(&self, id: u32, dimension: TextureViewDimension, mip: u32, mips: u32, layer: u32, layers: u32) -> Option<TextureView> {
        let picture = at(&self.pictures, id)?;
        let depth = picture.texture.format().has_depth_aspect();
        Some(picture.texture.create_view(&TextureViewDescriptor {
            dimension: Some(dimension),
            aspect: if depth { TextureAspect::DepthOnly } else { TextureAspect::All },
            base_mip_level: mip,
            mip_level_count: (mips != 0).then_some(mips),
            base_array_layer: layer,
            array_layer_count: (layers != 0).then_some(layers),
            ..Default::default()
        }))
    }

    fn target(&self, id: u32, layer: u32, mip: u32) -> Option<TextureView> {
        let picture = at(&self.pictures, id)?;
        let solid = picture.dimension == TextureDimension::D3;
        Some(picture.texture.create_view(&TextureViewDescriptor {
            dimension: Some(if solid { TextureViewDimension::D3 } else { TextureViewDimension::D2 }),
            base_mip_level: mip,
            mip_level_count: Some(1),
            base_array_layer: if solid { 0 } else { layer },
            array_layer_count: Some(1),
            ..Default::default()
        }))
    }

    fn pipe<T>(&self, id: u32, run: impl FnOnce(&Pipe) -> T) -> Option<T> {
        at(&self.programs, id)?.pipe.borrow().as_ref().map(run)
    }

    fn acquire(&mut self) {
        let Glass { surface, config, asked, picture } = &mut self.glass;
        let Some(size) = asked.and_then(|id| at(&self.pictures, id)).map(|picture| picture.texture.size()) else { return };
        if (config.width, config.height) != (size.width, size.height) {
            (config.width, config.height) = (size.width, size.height);
            surface.configure(&self.device, config);
        }
        if let CurrentSurfaceTexture::Success(glass) | CurrentSurfaceTexture::Suboptimal(glass) = surface.get_current_texture() {
            *picture = Some(glass);
        }
    }

    fn show(&mut self) {
        let Some(id) = self.glass.asked.take() else { return };
        let Some(texture) = at(&self.pictures, id).map(|picture| picture.texture.clone()) else { return };
        let Some(glass) = self.glass.picture.as_ref().map(|glass| glass.texture.clone()) else { return };
        let mut encoder = self.take_encoder();
        if texture.format() == glass.format() && texture.size() == glass.size() && texture.usage().contains(TextureUsages::COPY_SRC) {
            encoder.copy_texture_to_texture(spot(&texture, 0, 0, 0, 0), spot(&glass, 0, 0, 0, 0), glass.size());
        } else {
            self.paint(&mut encoder, id, &glass);
        }
        self.encoder = Some(encoder);
    }

    fn paint(&mut self, encoder: &mut CommandEncoder, id: u32, glass: &Texture) {
        if self.show_pipe.is_none() {
            let module = self.device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(SHOWN.into()) });
            let layout = self.device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&self.show_layout)], immediate_size: 0 });
            self.show_pipe = Some(self.device.create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: VertexState { module: &module, entry_point: Some("corner"), compilation_options: PipelineCompilationOptions::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: MultisampleState::default(),
                fragment: Some(FragmentState { module: &module, entry_point: Some("plain"), compilation_options: PipelineCompilationOptions::default(), targets: &[Some(glass.format().into())] }),
                multiview_mask: None,
                cache: None,
            }));
        }
        if self.show_group.as_ref().is_none_or(|(shown, _)| *shown != id) {
            let Some(view) = self.view(id, TextureViewDimension::D2, 0, 1, 0, 1) else { return };
            let entries = [BindGroupEntry { binding: 0, resource: BindingResource::TextureView(&view) }, BindGroupEntry { binding: 1, resource: BindingResource::Sampler(&self.samplers[0]) }];
            self.show_group = Some((id, self.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &self.show_layout, entries: &entries })));
        }
        let view = glass.create_view(&TextureViewDescriptor::default());
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[Some(RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: Operations { load: LoadOp::Clear(Color::BLACK), store: StoreOp::Store } })],
            ..Default::default()
        });
        if let (Some(pipe), Some((_, group))) = (&self.show_pipe, &self.show_group) {
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn draw_list(&mut self, pass: &mut RenderPass<'_>, table: u32, begin: u32, count: u32) {
        let mut program = 0;
        let mut group = 0;
        for nth in begin..begin + count {
            let draw = self.lists.draws[nth as usize];
            let Some(Some(entry)) = self.tables.get(table as usize).and_then(|table| table.get(draw.part as usize)).copied() else { continue };
            let alone = entry.each != 0 || (draw.is_copied() && draw.copied > draw.count && self.is_ready(entry.alone));
            let wanted = if alone && entry.each == 0 { entry.alone } else { entry.program };
            if !self.is_ready(wanted) {
                continue;
            }
            if program != wanted {
                self.pipe(wanted, |pipe| {
                    if let Pipe::Draws(pipe) = pipe {
                        pass.set_pipeline(pipe);
                    }
                });
                program = wanted;
            }
            if group != entry.group {
                pass.set_bind_group(1, at(&self.groups, entry.group), &[]);
                group = entry.group;
            }
            self.draw_one(pass, draw, entry, alone);
        }
    }

    fn draw_batch(&mut self, pass: &mut RenderPass<'_>, batch: u32, begin: u32, count: u32) {
        let Some(rows) = self.batches.get(batch as usize).and_then(|rows| rows.get(begin as usize..(begin as usize).saturating_add(count as usize))) else { return };
        let mut held = [0; 5];
        let mut calls = 0;
        for &[program, group, vertices, index, first, many, base, from, instances, beside] in rows {
            if many == 0 || instances == 0 || !self.is_ready(program) {
                continue;
            }
            if held[0] != program {
                self.pipe(program, |pipe| {
                    if let Pipe::Draws(pipe) = pipe {
                        pass.set_pipeline(pipe);
                    }
                });
                held[0] = program;
            }
            if held[1] != group {
                pass.set_bind_group(1, at(&self.groups, group), &[]);
                held[1] = group;
            }
            for (lane, slot, buffer) in [(0, 2, vertices), (1, 3, beside)] {
                if buffer != 0
                    && held[slot] != buffer
                    && let Some(buffer) = at(&self.buffers, buffer)
                {
                    pass.set_vertex_buffer(lane, buffer.slice(..));
                }
                held[slot] = buffer;
            }
            let on = from..from + instances;
            if index == 0 {
                pass.draw(first..first + many, on);
            } else {
                if held[4] != index {
                    let Some(buffer) = at(&self.buffers, index) else { continue };
                    pass.set_index_buffer(buffer.slice(..), IndexFormat::Uint32);
                    held[4] = index;
                }
                pass.draw_indexed(first..first + many, base.cast_signed(), on);
            }
            calls += 1;
        }
        self.draws += calls;
    }

    fn is_ready(&self, program: u32) -> bool {
        at(&self.programs, program).is_some_and(|program| program.state.get() == READY)
    }

    fn draw_one(&mut self, pass: &mut RenderPass<'_>, draw: Draw, entry: Entry, alone: bool) {
        let vertices = if entry.vertices != 0 {
            let Some(zeros) = at(&self.buffers, ZEROS) else { return };
            pass.set_vertex_buffer(0, zeros.slice(..));
            entry.vertices
        } else {
            let Some(level) = self.lists.level(draw.form, draw.level) else { return };
            let Some(buffer) = at(&self.buffers, level.buffer) else { return };
            if level.count == 0 {
                return;
            }
            pass.set_vertex_buffer(0, buffer.slice(u64::from(level.offset)..));
            level.count
        };
        if entry.index != 0 {
            let Some(index) = at(&self.buffers, entry.index) else { return };
            pass.set_index_buffer(index.slice(..), IndexFormat::Uint32);
        }
        let (Some(rows), Some(lone)) = (at(&self.buffers, ROWS), at(&self.buffers, LONE)) else { return };
        let mut calls = 0;
        let mut issue = |pass: &mut RenderPass<'_>, instances: u32| {
            calls += 1;
            if entry.index != 0 {
                pass.draw_indexed(entry.index_first..entry.index_first + vertices, 0, 0..instances);
            } else {
                pass.draw(0..vertices, 0..instances);
            }
        };
        let copies = if draw.is_copied() { at(&self.buffers, draw.copies) } else { None };
        if entry.each == EACH_PACKED {
            let counts = &mut self.counts;
            counts.clear();
            memory::with(|memory| {
                let known = memory.props().get(entry.a as usize).is_some();
                counts.extend((draw.first..draw.first + draw.count).map(|row| if known { counted(memory, entry, self.lists.rows[row as usize][0]) } else { 0 }));
            });
            for (first, count, most) in packed(counts) {
                pass.set_vertex_buffer(1, rows.slice(u64::from(draw.first + first) * 8..));
                pass.draw(0..vertices.saturating_mul(most), 0..count);
                calls += 1;
            }
        } else if alone {
            if entry.copied && copies.is_none() {
                pass.set_vertex_buffer(2, lone.slice(..));
            } else if let Some(copies) = copies {
                pass.set_vertex_buffer(2, copies.slice(u64::from(draw.offset)..));
            }
            for row in draw.first..draw.first + draw.count {
                pass.set_vertex_buffer(1, rows.slice(u64::from(row) * 8..));
                match entry.each {
                    0 => issue(pass, draw.copied),
                    EACH_FIXED => issue(pass, entry.a),
                    EACH_FIELD => {
                        let thing = self.lists.rows[row as usize][0];
                        let count = memory::with(|memory| memory.props().get(entry.a as usize).map_or(0, |_| counted(memory, entry, thing)));
                        if count > 0 {
                            issue(pass, count);
                        }
                    }
                    EACH_COUNTED => {
                        if let Some(counts) = at(&self.buffers, entry.a) {
                            if entry.index != 0 {
                                pass.draw_indexed_indirect(counts, u64::from(entry.b));
                            } else {
                                pass.draw_indirect(counts, u64::from(entry.b));
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else {
            pass.set_vertex_buffer(1, rows.slice(u64::from(draw.first) * 8..));
            match copies {
                None => {
                    if entry.copied {
                        pass.set_vertex_buffer(2, lone.slice(..));
                    }
                    issue(pass, draw.count);
                }
                Some(copies) => {
                    for copy in 0..draw.copied {
                        pass.set_vertex_buffer(2, copies.slice(u64::from(draw.offset) + u64::from(copy) * u64::from(draw.stride)..));
                        issue(pass, draw.count);
                    }
                }
            }
        }
        self.draws += calls;
    }
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = performance)]
    fn now() -> f64;
}

fn spent(stamps: &[u8]) -> f32 {
    let mut whole = 0;
    for pass in stamps.chunks_exact(16) {
        let [from, to] = [0, 8].map(|at| u64::from_le_bytes(std::array::from_fn(|k| pass[at + k])));
        whole += to.checked_sub(from).filter(|spent| *spent < 1_000_000_000).unwrap_or(0);
    }
    whole as f32 / 1e6
}

fn counted(memory: &memory::Memory, entry: Entry, thing: u32) -> u32 {
    let count = memory.u32_at(memory::PropId(entry.a), thing, entry.b & 0xffff);
    if entry.b >> 16 == 1 { f32::from_bits(count).max(0.0) as u32 } else { count }
}

fn packed(counts: &[u32]) -> impl Iterator<Item = (u32, u32, u32)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        while counts.get(at).is_some_and(|count| *count == 0) {
            at += 1;
        }
        let first = at;
        let mut most = u64::from(*counts.get(at)?);
        let mut sum = most;
        at += 1;
        while let Some(count) = counts.get(at).copied().map(u64::from) {
            let wider = most.max(count);
            if wider * (at + 1 - first) as u64 > (sum + count) * 2 + PACK_SPARE {
                break;
            }
            most = wider;
            sum += count;
            at += 1;
        }
        Some((first as u32, (at - first) as u32, most as u32))
    })
}

#[wasm_bindgen]
pub fn draw_ready() -> bool {
    DRAWER.with_borrow(Option::is_some)
}

#[wasm_bindgen]
pub fn draw_buffer(id: u32, size: f64, usage: u32) {
    change(|drawer| drawer.make_buffer(id, size as u64, BufferUsages::from_bits_truncate(usage)));
}

#[wasm_bindgen]
pub fn draw_drop(kind: u32, id: u32) {
    change(|drawer| match kind {
        0 => {
            drawer.leave_buffer(id);
            place(&mut drawer.buffers, id, None)
        }
        1 => {
            drawer.leave_picture(id);
            place(&mut drawer.pictures, id, None)
        }
        2 => place(&mut drawer.programs, id, None),
        _ => place(&mut drawer.groups, id, None),
    });
}

#[wasm_bindgen]
pub fn draw_write(id: u32, offset: f64, bytes: &[u8]) {
    with(|drawer| {
        if let Some(buffer) = at(&drawer.buffers, id) {
            drawer.queue.write_buffer(buffer, offset as u64, bytes);
        }
    });
}

#[wasm_bindgen]
pub fn draw_texture(id: u32, size: &[u32], mips: u32, format: &str, solid: bool, usage: u32) -> bool {
    let (Some(format), &[width, height, depth]) = (texture_format(format), size) else { return false };
    change(|drawer| {
        drawer.leave_picture(id);
        let dimension = if solid { TextureDimension::D3 } else { TextureDimension::D2 };
        let texture = drawer.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d { width, height, depth_or_array_layers: depth },
            mip_level_count: mips,
            sample_count: 1,
            dimension,
            format,
            usage: TextureUsages::from_bits_truncate(usage),
            view_formats: &[],
        });
        place(&mut drawer.pictures, id, Some(Picture { texture, dimension }));
        true
    })
}

fn spot(texture: &Texture, mip: u32, x: u32, y: u32, z: u32) -> TexelCopyTextureInfo<'_> {
    TexelCopyTextureInfo { texture, mip_level: mip, origin: Origin3d { x, y, z }, aspect: TextureAspect::All }
}

#[wasm_bindgen]
pub fn draw_write_texture(id: u32, mip: u32, at_and_size: &[u32], bytes_per_row: u32, rows: u32, bytes: &[u8]) {
    let &[x, y, z, width, height, depth] = at_and_size else { return };
    with(|drawer| {
        if let Some(picture) = at(&drawer.pictures, id) {
            let layout = TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: Some(rows) };
            drawer.queue.write_texture(spot(&picture.texture, mip, x, y, z), bytes, layout, Extent3d { width, height, depth_or_array_layers: depth });
        }
    });
}

#[wasm_bindgen]
pub fn draw_image(id: u32, layer: u32, from: JsValue, x: u32, y: u32, width: u32, height: u32) -> bool {
    let source = if let Some(image) = from.dyn_ref::<web_sys::ImageBitmap>() {
        ExternalImageSource::ImageBitmap(image.clone())
    } else if let Some(image) = from.dyn_ref::<web_sys::OffscreenCanvas>() {
        ExternalImageSource::OffscreenCanvas(image.clone())
    } else if let Some(image) = from.dyn_ref::<web_sys::HtmlVideoElement>() {
        ExternalImageSource::HTMLVideoElement(image.clone())
    } else if let Some(image) = from.dyn_ref::<web_sys::HtmlCanvasElement>() {
        ExternalImageSource::HTMLCanvasElement(image.clone())
    } else if let Some(image) = from.dyn_ref::<web_sys::VideoFrame>() {
        ExternalImageSource::VideoFrame(Clone::clone(image))
    } else if let Some(image) = from.dyn_ref::<web_sys::ImageData>() {
        ExternalImageSource::ImageData(image.clone())
    } else {
        return false;
    };
    with(|drawer| {
        let Some(picture) = at(&drawer.pictures, id) else { return false };
        drawer.queue.copy_external_image_to_texture(
            &CopyExternalImageSourceInfo { source, origin: Origin2d { x, y }, flip_y: false },
            CopyExternalImageDestInfo { texture: &picture.texture, mip_level: 0, origin: Origin3d { x: 0, y: 0, z: layer }, aspect: TextureAspect::All, color_space: PredefinedColorSpace::Srgb, premultiplied_alpha: false },
            Extent3d { width, height, depth_or_array_layers: 1 },
        );
        true
    })
}

#[wasm_bindgen]
pub fn draw_program(id: u32, state: &str, words: &str) -> Option<String> {
    let state = match State::read(state) {
        Ok(state) => state,
        Err(fault) => return Some(fault),
    };
    with(|drawer| {
        let device = drawer.device.clone();
        let trial = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let module = device.create_shader_module(ShaderModuleDescriptor { label: None, source: ShaderSource::Wgsl(words.to_owned().into()) });
        let own = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label: None, entries: &state.groups[1] });
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&drawer.common_layout), Some(&own)], immediate_size: 0 });
        let program = Program { state: Rc::new(Cell::new(PENDING)), fault: Rc::default(), pipe: Rc::default(), layout: own };
        let (said, fault, pipe) = (program.state.clone(), program.fault.clone(), program.pipe.clone());
        let info = module.get_compilation_info();
        let end = move |made: Result<Pipe, String>, info: wgpu::CompilationInfo| match made {
            Ok(made) => {
                *pipe.borrow_mut() = Some(made);
                said.set(READY);
            }
            Err(why) => {
                let more: Vec<String> = info.messages.iter().filter(|line| line.message_type == wgpu::CompilationMessageType::Error).map(|line| format!("{} ({:?})", line.message, line.location.map(|spot| (spot.line_number, spot.line_position)))).collect();
                *fault.borrow_mut() = if more.is_empty() { why } else { more.join("\n") };
                said.set(FAILED);
            }
        };
        if let Some(name) = &state.compute {
            let made = wgpu::create_compute_pipeline_elsewhere(
                &device,
                &ComputePipelineDescriptor { label: None, layout: Some(&layout), module: &module, entry_point: Some(name), compilation_options: PipelineCompilationOptions::default(), cache: None },
            );
            wasm_bindgen_futures::spawn_local(async move { end(made.await.map(Pipe::Counts), info.await) });
        } else {
            let lanes: Vec<_> = state.lanes.iter().map(|lane| Some(VertexBufferLayout { array_stride: lane.stride, step_mode: lane.step, attributes: &lane.attributes })).collect();
            let made = wgpu::create_render_pipeline_elsewhere(
                &device,
                &RenderPipelineDescriptor {
                    label: None,
                    layout: Some(&layout),
                    vertex: VertexState { module: &module, entry_point: Some(&state.vertex), compilation_options: PipelineCompilationOptions::default(), buffers: &lanes },
                    primitive: state.shape,
                    depth_stencil: state.depth.clone(),
                    multisample: MultisampleState::default(),
                    fragment: state.fragment.as_deref().map(|name| FragmentState { module: &module, entry_point: Some(name), compilation_options: PipelineCompilationOptions::default(), targets: &state.targets }),
                    multiview_mask: None,
                    cache: None,
                },
            );
            wasm_bindgen_futures::spawn_local(async move { end(made.await.map(Pipe::Draws), info.await) });
        }
        drop(trial.pop());
        place(&mut drawer.programs, id, Some(program));
        None
    })
}

#[wasm_bindgen]
pub fn draw_program_state(id: u32) -> u8 {
    with(|drawer| at(&drawer.programs, id).map_or(FAILED, |program| program.state.get()))
}

#[wasm_bindgen]
pub fn draw_program_fault(id: u32) -> String {
    with(|drawer| at(&drawer.programs, id).map(|program| program.fault.borrow().clone()).unwrap_or_default())
}

#[wasm_bindgen]
pub fn draw_group(id: u32, program: u32, rows: &[u32]) -> bool {
    enum Held {
        Buffer(Buffer),
        View(TextureView),
    }
    change(|drawer| {
        let mut held = Vec::new();
        for row in rows.chunks_exact(8) {
            let &[binding, kind, from, dimension, mip, mips, layer, layers] = row else { return false };
            let one = if kind == 0 {
                at(&drawer.buffers, from).cloned().map(Held::Buffer)
            } else {
                view_dimension(["2d", "2d-array", "3d"][dimension.min(2) as usize]).and_then(|dimension| drawer.view(from, dimension, mip, mips, layer, layers)).map(Held::View)
            };
            let Some(one) = one else { return false };
            held.push((binding, one));
        }
        let entries: Vec<_> = held
            .iter()
            .map(|(binding, held)| BindGroupEntry {
                binding: *binding,
                resource: match held {
                    Held::Buffer(buffer) => buffer.as_entire_binding(),
                    Held::View(view) => BindingResource::TextureView(view),
                },
            })
            .collect();
        let Some(program) = at(&drawer.programs, program) else { return false };
        let group = drawer.device.create_bind_group(&BindGroupDescriptor { label: None, layout: &program.layout, entries: &entries });
        place(&mut drawer.groups, id, Some(group));
        true
    })
}

#[wasm_bindgen]
pub fn draw_table(id: u32, rows: &[u32]) {
    change(|drawer| {
        let mut table: Vec<Option<Entry>> = Vec::new();
        for row in rows.chunks_exact(11) {
            let entry = Entry { program: row[1], alone: row[2], group: row[3], vertices: row[4], each: row[5], a: row[6], b: row[7], index: row[8], index_first: row[9], copied: row[10] != 0 };
            place(&mut table, row[0], Some(entry));
        }
        if drawer.tables.len() <= id as usize {
            drawer.tables.resize_with(id as usize + 1, Vec::new);
        }
        drawer.tables[id as usize] = table;
    });
}

#[wasm_bindgen]
pub fn draw_batch(id: u32, rows: &[u32]) {
    change(|drawer| {
        if drawer.batches.len() <= id as usize {
            drawer.batches.resize_with(id as usize + 1, Vec::new);
        }
        let batch = &mut drawer.batches[id as usize];
        batch.clear();
        batch.extend(rows.as_chunks().0);
    });
}

#[wasm_bindgen]
pub fn draw_fields() -> bool {
    with(|drawer| {
        let bytes = memory::with(|memory| memory.gpu_words().len() as u64 * 4);
        if at(&drawer.buffers, FIELDS).map_or(0, Buffer::size) < bytes {
            drawer.encode();
        }
        let mut dirty = std::mem::take(&mut drawer.dirty);
        let remade = memory::with(|memory| {
            let held = at(&drawer.buffers, FIELDS).map_or(0, Buffer::size);
            let grows = bytes > held;
            if grows {
                let most = drawer.device.limits().max_storage_buffer_binding_size;
                drawer.make_buffer(FIELDS, (bytes + bytes / 2).min(most).max(bytes), BufferUsages::STORAGE | BufferUsages::COPY_DST);
            }
            dirty.clear();
            memory.take_dirty(&mut dirty);
            let Some(buffer) = at(&drawer.buffers, FIELDS) else { return grows };
            let words = memory.gpu_words();
            if grows {
                drawer.queue.write_buffer(buffer, 0, bytes_of(words));
            } else {
                for range in &dirty {
                    let end = (range.end as usize).min(words.len());
                    drawer.queue.write_buffer(buffer, u64::from(range.start) * 4, bytes_of(&words[range.start as usize..end]));
                }
            }
            grows
        });
        drawer.dirty = dirty;
        remade
    })
}

#[wasm_bindgen]
pub fn draw_part(id: u32, property: &str, flag: i32, reach: f32, facts: u32, single: u32) {
    let prop = memory::with(|memory| memory.prop(property));
    let bounds = if reach < 0.0 { Bounds::Form } else if reach.is_finite() { Bounds::Meters(reach) } else { Bounds::Endless };
    let mut part = Part::new(prop, bounds);
    part.flag = u32::try_from(flag).ok();
    part.tall = facts & 1 != 0;
    part.formless = facts & 2 != 0;
    part.blended = facts & 4 != 0;
    part.hidden = facts & 8 != 0;
    part.over = facts & 16 != 0;
    part.single = single;
    with(|drawer| drawer.lists.part(id, Some(part)));
}

#[wasm_bindgen]
pub fn draw_part_drop(id: u32) {
    with(|drawer| drawer.lists.part(id, None));
}

#[wasm_bindgen]
pub fn draw_part_lods(id: u32, lods: &[f32]) {
    with(|drawer| {
        if let Some(part) = drawer.lists.part_mut(id) {
            part.lods = lods.to_vec();
        }
    });
}

#[wasm_bindgen]
pub fn draw_part_lay(id: u32, items: &[f64]) {
    with(|drawer| {
        if let Some(part) = drawer.lists.part_mut(id) {
            part.lay(items);
        }
    });
}

#[wasm_bindgen]
pub fn draw_give(part: u32, row: u32, form: u32) {
    with(|drawer| {
        if let Some(part) = drawer.lists.part_mut(part) {
            part.give(row, form);
        }
    });
}

#[wasm_bindgen]
pub fn draw_form(id: u32, reach: &[f32], levels: &[u32], placed: &[u32]) {
    let &[x, y, z] = reach else { return };
    let form = Form {
        reach: [x, y, z],
        levels: levels.chunks_exact(3).map(|n| Level { buffer: n[0], offset: n[1], count: n[2] }).collect(),
        placed: placed.chunks_exact(7).map(|n| Placed { level: n[0], part: n[1], form: n[2], copies: n[3], offset: n[4], stride: n[5], count: n[6] }).collect(),
        ..Form::default()
    };
    change(|drawer| drawer.lists.form(id, Some(form)));
}

#[wasm_bindgen]
pub fn draw_form_drop(id: u32) {
    change(|drawer| drawer.lists.form(id, None));
}

#[wasm_bindgen]
pub fn draw_hide(row: u32, hidden: bool) {
    with(|drawer| drawer.lists.hide(row, hidden));
}

#[wasm_bindgen]
pub fn draw_begin(whole: bool) -> bool {
    with(|drawer| {
        drawer.encode();
        drawer.send();
        drawer.draws = 0;
        let is_resting = !drawer.lags.load(Relaxed);
        if let Some(meter) = drawer.meter.as_mut().filter(|_| whole) {
            meter.turn = meter.turn.wrapping_add(1);
            if is_resting && !meter.on && meter.turn.is_multiple_of(METER_TURNS) {
                meter.on = true;
                meter.used = 0;
            }
        }
        for texture in drawer.left_pictures.drain(..) {
            texture.destroy();
        }
        for buffer in drawer.left_buffers.drain(..) {
            buffer.destroy();
        }
        memory::with(|memory| drawer.lists.begin(memory));
        drawer.meter.as_ref().is_some_and(|meter| meter.on)
    })
}

#[wasm_bindgen]
pub fn draw_see(view: &[f64], parts: &[u32], sorted: bool, phase: i32) -> u32 {
    let &[space, x, y, z, fx, fy, fz, scale, flat, moving, ref planes @ ..] = view else { return 0 };
    let kind = flat as u32;
    let view = View {
        space: space as u32,
        at: [x, y, z],
        forward: [fx as f32, fy as f32, fz as f32],
        planes: planes.chunks_exact(4).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]).collect(),
        scale: scale as f32,
        flat: kind & 3 != 0,
        glass: kind & 3 == 2,
        deep: kind & 4 != 0,
        moving: (moving >= 0.0).then_some(moving != 0.0),
    };
    with(|drawer| drawer.lists.see(&view, parts, sorted, (phase >= 0).then_some(phase == 1)).1)
}

#[wasm_bindgen]
pub fn draw_said() -> f64 {
    with(|drawer| (drawer.lists.said >> 12) as f64)
}

#[wasm_bindgen]
pub fn draw_wanted() -> Vec<u32> {
    with(|drawer| drawer.lists.wanted.concat())
}

#[wasm_bindgen]
pub fn draw_rows() {
    with(|drawer| {
        let bytes = drawer.lists.rows.len() as u64 * 8;
        if at(&drawer.buffers, ROWS).map_or(0, Buffer::size) < bytes {
            drawer.encode();
            drawer.make_buffer(ROWS, bytes * 2, BufferUsages::VERTEX | BufferUsages::COPY_DST);
        }
        if let Some(buffer) = at(&drawer.buffers, ROWS)
            && bytes > 0
        {
            drawer.queue.write_buffer(buffer, 0, bytes_of(&drawer.lists.rows));
        }
    });
}

#[wasm_bindgen]
pub fn draw_pass(words: &[f64]) -> bool {
    let mut next = words.iter().copied();
    let mut take = move || next.next().unwrap_or(0.0);
    let (camera, own, stencil) = (take() as u32, take() as u32, take() as u32);
    let blend = Color { r: take(), g: take(), b: take(), a: take() };
    let viewport = [take() as f32, take() as f32, take() as f32, take() as f32];
    let scissor = [take() as u32, take() as u32, take() as u32, take() as u32];
    let (depth, depth_layer, depth_load, depth_clear) = (take(), take() as u32, take() != 0.0, take() as f32);
    let depth = (depth > 0.0).then_some(depth as u32);
    let colours: Vec<_> = (0..take() as u32).map(|_| Coloured { id: take() as u32, layer: take() as u32, mip: take() as u32, load: take() != 0.0, clear: Color { r: take(), g: take(), b: take(), a: take() } }).collect();
    let items = (0..take() as u32).map(|_| [take() as u32, take() as u32, take() as u32, take() as u32, take() as u32]).collect();
    with(|drawer| {
        let is_whole = depth.iter().chain(colours.iter().map(|colour| &colour.id)).all(|id| at(&drawer.pictures, *id).is_some());
        if is_whole {
            drawer.orders.push(Order::Round(Round { camera, own, stencil, blend, viewport, scissor, depth, depth_layer, depth_load, depth_clear, colours, items }));
        }
        is_whole
    })
}

#[wasm_bindgen]
pub fn draw_count(camera: u32, own: u32, program: u32, group: u32, x: u32, y: u32, z: u32, counts: u32, offset: u32) -> bool {
    with(|drawer| {
        let runs = at(&drawer.groups, group).is_some() && drawer.pipe(program, |pipe| matches!(pipe, Pipe::Counts(_))).unwrap_or(false);
        if runs {
            drawer.orders.push(Order::Count(Count { camera, own, program, group, groups: [x, y, z], counts, offset }));
        }
        runs
    })
}

#[wasm_bindgen]
pub fn draw_copy(is_buffer: bool, from: u32, to: u32) {
    with(|drawer| drawer.orders.push(Order::Copy { is_buffer, from, to }));
}

#[wasm_bindgen]
pub fn draw_copy_layer(from: u32, to: u32, layer: u32) {
    with(|drawer| drawer.orders.push(Order::CopyLayer { from, to, layer }));
}

#[wasm_bindgen]
pub fn draw_copy_words(from: u32, from_offset: f64, to: u32, to_offset: f64, size: f64) {
    with(|drawer| drawer.orders.push(Order::CopyWords { from, from_offset: from_offset as u64, to, to_offset: to_offset as u64, size: size as u64 }));
}

#[wasm_bindgen]
pub fn draw_read_buffer(id: u32, offset: f64, size: f64, answer: Function) -> bool {
    with(|drawer| {
        let Some(from) = at(&drawer.buffers, id).cloned() else { return false };
        let to = drawer.device.create_buffer(&BufferDescriptor { label: None, size: size as u64, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        drawer.orders.push(Order::ReadBuffer { from, offset: offset as u64, to: to.clone(), size: size as u64 });
        drawer.asked.push(Asked { from: to, bytes: size as u64, answer });
        true
    })
}

#[wasm_bindgen]
pub fn draw_read_texture(id: u32, mip: u32, at_and_size: &[u32], bytes_per_row: u32, answer: Function) -> bool {
    let &[x, y, z, width, height, depth] = at_and_size else { return false };
    with(|drawer| {
        let Some(from) = at(&drawer.pictures, id).map(|picture| picture.texture.clone()) else { return false };
        let bytes = u64::from(bytes_per_row) * u64::from(height) * u64::from(depth);
        let to = drawer.device.create_buffer(&BufferDescriptor { label: None, size: bytes, usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST, mapped_at_creation: false });
        drawer.orders.push(Order::ReadTexture { from, mip, at: [x, y, z], size: Extent3d { width, height, depth_or_array_layers: depth }, bytes_per_row, to: to.clone() });
        drawer.asked.push(Asked { from: to, bytes, answer });
        true
    })
}

#[wasm_bindgen]
pub fn draw_submit() -> u32 {
    if with(|drawer| drawer.glass.asked.is_some()) {
        crate::step();
    }
    with(|drawer| {
        drawer.encode();
        drawer.send();
        drawer.draws
    })
}

#[wasm_bindgen]
pub fn draw_lag() -> f32 {
    with(|drawer| f32::from_bits(drawer.lag.load(Relaxed)))
}

#[wasm_bindgen]
pub fn draw_open() -> u32 {
    with(|drawer| {
        if !drawer.is_fenced {
            drawer.is_fenced = true;
            drawer.open.fetch_add(1, Relaxed);
            let open = drawer.open.clone();
            drawer.queue.on_submitted_work_done(move || {
                open.fetch_sub(1, Relaxed);
            });
        }
        drawer.open.load(Relaxed)
    })
}

#[wasm_bindgen]
pub fn draw_show(texture: u32) {
    with(|drawer| drawer.glass.asked = Some(texture));
}

#[wasm_bindgen]
pub fn draw_features() -> Array {
    with(|drawer| {
        let features = drawer.device.features();
        [
            (wgpu::Features::SHADER_F16, "shader-f16"),
            (wgpu::Features::SUBGROUP, "subgroups"),
            (wgpu::Features::TIMESTAMP_QUERY, "timestamp-query"),
            (wgpu::Features::FLOAT32_FILTERABLE, "float32-filterable"),
            (wgpu::Features::TEXTURE_COMPRESSION_BC, "texture-compression-bc"),
            (wgpu::Features::TEXTURE_COMPRESSION_ASTC, "texture-compression-astc"),
            (wgpu::Features::TEXTURE_COMPRESSION_ETC2, "texture-compression-etc2"),
            (wgpu::Features::RG11B10UFLOAT_RENDERABLE, "rg11b10ufloat-renderable"),
            (wgpu::Features::DUAL_SOURCE_BLENDING, "dual-source-blending"),
            (wgpu::Features::DEPTH_CLIP_CONTROL, "depth-clip-control"),
            (wgpu::Features::INDIRECT_FIRST_INSTANCE, "indirect-first-instance"),
        ]
        .into_iter()
        .filter(|(feature, _)| features.contains(*feature))
        .map(|(_, name)| JsValue::from_str(name))
        .collect()
    })
}

#[wasm_bindgen]
pub fn draw_limits() -> Vec<f64> {
    with(|drawer| {
        let limits = drawer.device.limits();
        vec![
            f64::from(limits.max_texture_dimension_2d),
            f64::from(limits.max_texture_dimension_3d),
            f64::from(limits.max_texture_array_layers),
            f64::from(limits.max_sampled_textures_per_shader_stage),
            f64::from(limits.max_storage_buffers_per_shader_stage),
            f64::from(limits.max_storage_textures_per_shader_stage),
            f64::from(limits.max_uniform_buffers_per_shader_stage),
            limits.max_storage_buffer_binding_size as f64,
            limits.max_buffer_size as f64,
            f64::from(limits.max_color_attachments),
            f64::from(limits.max_color_attachment_bytes_per_sample),
            f64::from(limits.max_compute_workgroups_per_dimension),
            f64::from(limits.max_compute_invocations_per_workgroup),
            f64::from(limits.max_bindings_per_bind_group),
        ]
    })
}
