use bevy_material::descriptor::{
    BindGroupLayoutDescriptor, CachedComputePipelineId, ComputePipelineDescriptor,
    MeshPipelineDescriptor, PipelineDescriptor, RenderPipelineDescriptor,
};
use smallvec::SmallVec;

use crate::{
    render_resource::*,
    renderer::{wgpu_wrapper, RenderDevice},
    Extract,
};
use alloc::{borrow::Cow, collections::VecDeque, sync::Arc};
use bevy_platform::time::Instant;
use core::time::Duration;
use bevy_asset::{AssetEvent, AssetId, Assets, Handle};
use bevy_ecs::{
    message::MessageReader,
    resource::Resource,
    system::{Res, ResMut},
};
use bevy_log::error;
use bevy_platform::collections::{hash_map::RawEntryMut, HashMap};
use bevy_shader::{
    CachedPipelineId, Shader, ShaderCacheError, ShaderCacheSource, ShaderDefVal, ValidateShader,
};
use bevy_utils::default;
use core::future::Future;
use std::sync::{Mutex, PoisonError};
use wgpu::{PipelineCompilationOptions, VertexBufferLayout as RawVertexBufferLayout};

#[derive(Debug)]
pub enum Pipeline {
    RenderPipeline(RenderPipeline),
    ComputePipeline(ComputePipeline),
    MeshPipeline(RenderPipeline),
}

pub struct CachedPipeline {
    pub descriptor: PipelineDescriptor,
    pub state: CachedPipelineState,
}

#[derive(Debug)]
pub enum CachedPipelineState {
    Queued,
    Ok(Pipeline),
    Err(ShaderCacheError),
}

impl CachedPipelineState {
    pub fn unwrap(&self) -> &Pipeline {
        match self {
            CachedPipelineState::Ok(pipeline) => pipeline,
            CachedPipelineState::Queued => {
                panic!("Pipeline has not been compiled yet. It is still in the 'Queued' state.")
            }
            CachedPipelineState::Err(err) => panic!("{}", err),
        }
    }
}

const BIND_GROUP_LAYOUTS_INLINE_CAPACITY: usize = 8;

type ImmediateSize = u32;
type LayoutCacheKey = (
    SmallVec<[BindGroupLayoutId; BIND_GROUP_LAYOUTS_INLINE_CAPACITY]>,
    ImmediateSize,
);

wgpu_wrapper! {
    struct WgpuPipelineLayout(PipelineLayout);

    struct WgpuShaderModule(ShaderModule);
}

#[derive(Default)]
struct LayoutCache {
    layouts: HashMap<LayoutCacheKey, Arc<WgpuPipelineLayout>>,
}

impl LayoutCache {
    fn get(
        &mut self,
        render_device: &RenderDevice,
        bind_group_layouts: &[BindGroupLayout],
        immediate_size: u32,
    ) -> Arc<WgpuPipelineLayout> {
        let bind_group_ids = bind_group_layouts.iter().map(BindGroupLayout::id).collect();
        self.layouts
            .entry((bind_group_ids, immediate_size))
            .or_insert_with_key(|(_, immediate_size)| {
                let bind_group_layouts = bind_group_layouts
                    .iter()
                    .map(BindGroupLayout::value)
                    .map(Some)
                    .collect::<SmallVec<[_; BIND_GROUP_LAYOUTS_INLINE_CAPACITY]>>();
                Arc::new(WgpuPipelineLayout::new(
                    render_device.create_pipeline_layout(&PipelineLayoutDescriptor {
                        bind_group_layouts: &bind_group_layouts,
                        immediate_size: *immediate_size,
                        ..default()
                    }),
                ))
            })
            .clone()
    }
}

static SHADER_CACHE_EVENTS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static MODULE_SOURCES: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static CACHE_CLOCK: std::sync::OnceLock<bevy_platform::time::Instant> = std::sync::OnceLock::new();
const SHADER_CACHE_EVENT_LIMIT: usize = 1024;

fn note_shader_cache_event(event: impl FnOnce(u128) -> String) {
    let elapsed = CACHE_CLOCK.get_or_init(bevy_platform::time::Instant::now).elapsed().as_millis();
    let mut events = SHADER_CACHE_EVENTS.lock().unwrap_or_else(PoisonError::into_inner);
    if events.len() < SHADER_CACHE_EVENT_LIMIT {
        events.push(event(elapsed));
    }
}

fn first_entry_point(source: &str) -> &str {
    ["@fragment", "@vertex", "@compute"]
        .iter()
        .filter_map(|stage| source.find(stage))
        .min()
        .and_then(|at| source[at..].find("fn ").map(|name| at + name + 3))
        .map_or("?", |name| source[name..].split(|c: char| !(c.is_alphanumeric() || c == '_')).next().unwrap_or("?"))
}

fn source_hash(source: &str) -> u64 {
    use core::hash::BuildHasher;
    bevy_platform::hash::FixedHasher.hash_one(source)
}

fn note_module_source(source: &str, hash: u64) {
    let mut seen = MODULE_SOURCES.lock().unwrap_or_else(PoisonError::into_inner);
    match seen.binary_search(&hash) {
        Ok(_) => note_shader_cache_event(|ms| format!("{ms}\trecompiled\t{}\t{hash:016x}\t{} bytes", first_entry_point(source), source.len())),
        Err(at) => {
            seen.insert(at, hash);
            note_shader_cache_event(|ms| format!("{ms}\tcompiled\t{}\t{hash:016x}\t{} bytes", first_entry_point(source), source.len()));
        }
    }
}

#[derive(Default)]
struct CompiledModules {
    generation: u64,
    modules: HashMap<u64, ShaderModule>,
}

impl CompiledModules {
    fn for_device(&mut self, device: &RenderDevice) -> &mut HashMap<u64, ShaderModule> {
        if self.generation != device.generation() {
            self.modules.clear();
            self.generation = device.generation();
        }
        &mut self.modules
    }
}

std::thread_local! {
    static COMPILED_MODULES: core::cell::RefCell<CompiledModules> = core::cell::RefCell::new(CompiledModules::default());
}

fn load_module(
    render_device: &RenderDevice,
    shader_source: ShaderCacheSource,
    validate_shader: &ValidateShader,
) -> Result<WgpuShaderModule, ShaderCacheError> {
    let hash = match &shader_source {
        ShaderCacheSource::Wgsl(source) => Some((source_hash(source), first_entry_point(source).to_owned(), source.len())),
        _ => None,
    };
    if let Some((hash, entry, bytes)) = &hash {
        if let Some(module) = COMPILED_MODULES.with_borrow_mut(|modules| modules.for_device(render_device).get(hash).cloned()) {
            note_shader_cache_event(|ms| format!("{ms}\treused\t{entry}\t{hash:016x}\t{bytes} bytes"));
            return Ok(WgpuShaderModule::new(module));
        }
    }
    if let (ShaderCacheSource::Wgsl(source), Some((hash, ..))) = (&shader_source, &hash) {
        note_module_source(source, *hash);
    }
    let shader_source = match shader_source {
        #[cfg(feature = "shader_format_spirv")]
        ShaderCacheSource::SpirV(data) => wgpu::util::make_spirv(data),
        #[cfg(not(feature = "shader_format_spirv"))]
        ShaderCacheSource::SpirV(_) => {
            unimplemented!("Enable feature \"shader_format_spirv\" to use SPIR-V shaders")
        }
        ShaderCacheSource::Wgsl(src) => ShaderSource::Wgsl(Cow::Owned(src)),
    };
    let module_descriptor = ShaderModuleDescriptor {
        label: None,
        source: shader_source,
    };

    let scope = render_device
        .wgpu_device()
        .push_error_scope(wgpu::ErrorFilter::Validation);

    let shader_module = WgpuShaderModule::new(match validate_shader {
        ValidateShader::Enabled => {
            render_device.create_and_validate_shader_module(module_descriptor)
        }
        ValidateShader::Disabled => unsafe {
            render_device.create_shader_module(module_descriptor)
        },
    });

    let error = scope.pop();

    #[cfg(target_arch = "wasm32")]
    {
        let entry = hash.as_ref().map(|(_, entry, _)| entry.clone()).unwrap_or_default();
        bevy_tasks::IoTaskPool::get()
            .spawn(async move {
                if let Some(error) = error.await {
                    bevy_log::error!("the browser refused the shader module of {entry}: {error}");
                }
            })
            .detach();
    }

    #[cfg(not(target_arch = "wasm32"))]

    if let Some(Some(wgpu::Error::Validation { description, .. })) =
        bevy_tasks::futures::now_or_never(error)
    {
        return Err(ShaderCacheError::CreateShaderModule(description));
    }

    if let Some((hash, ..)) = hash {
        COMPILED_MODULES.with_borrow_mut(|modules| modules.for_device(render_device).insert(hash, (*shader_module).clone()));
    }
    Ok(shader_module)
}

#[derive(Default)]
struct BindGroupLayoutCache {
    bgls: HashMap<BindGroupLayoutDescriptor, BindGroupLayout>,
}

impl BindGroupLayoutCache {
    fn get(
        &mut self,
        render_device: &RenderDevice,
        descriptor: &BindGroupLayoutDescriptor,
    ) -> BindGroupLayout {
        match self.bgls.raw_entry_mut().from_key(descriptor) {
            RawEntryMut::Occupied(entry) => entry.into_mut(),
            RawEntryMut::Vacant(slot) => {
                let created = render_device
                    .create_bind_group_layout(descriptor.label.as_ref(), &descriptor.entries);
                slot.insert(descriptor.clone(), created).1
            }
        }
        .clone()
    }
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct PipelineQueuePolicy {
    pub open: bool,
    pub budget: Option<Duration>,
    pub prepare_elsewhere: bool,
}

impl PipelineQueuePolicy {
    pub const UNLIMITED: Self = Self {
        open: true,
        budget: None,
        prepare_elsewhere: false,
    };
}

type SharedShaderCache = Arc<Mutex<SlicedShaderCache<WgpuShaderModule, RenderDevice>>>;

async fn compile_in_slices<F: Future<Output = ()>>(cache: &SharedShaderCache, pipeline: CachedPipelineId, shader: AssetId<Shader>, defs: &[ShaderDefVal], rest: &impl Fn() -> F) -> Result<(), ShaderCacheError> {
    let found = cache.lock().unwrap_or_else(PoisonError::into_inner).look_up(pipeline, shader, defs)?;
    if let ShaderLookup::Compose(job) = found {
        let composed = job.compose_in_slices(rest).await;
        cache.lock().unwrap_or_else(PoisonError::into_inner).settle(pipeline, &job, composed)?;
        rest().await;
    }
    Ok(())
}

pub type MadeRenderPipeline = core::pin::Pin<Box<dyn Future<Output = Result<wgpu::RenderPipeline, String>>>>;
pub type MadeComputePipeline = core::pin::Pin<Box<dyn Future<Output = Result<wgpu::ComputePipeline, String>>>>;

#[derive(Clone, Copy)]
pub struct PipelineMakers {
    pub render: fn(&wgpu::Device, &RawRenderPipelineDescriptor) -> MadeRenderPipeline,
    pub compute: fn(&wgpu::Device, &RawComputePipelineDescriptor) -> MadeComputePipeline,
}

type Outcome = Arc<Mutex<Option<Result<Pipeline, String>>>>;

enum Started {
    Now(Pipeline),
    Later(Outcome),
}

fn outcome_of(made: impl Future<Output = Result<Pipeline, String>> + 'static) -> Outcome {
    let outcome = Outcome::default();
    let kept = outcome.clone();
    let work = async move {
        let result = made.await;
        *kept.lock().unwrap_or_else(PoisonError::into_inner) = Some(result);
    };
    #[cfg(target_arch = "wasm32")]
    bevy_tasks::IoTaskPool::get().spawn(work).detach();
    #[cfg(not(target_arch = "wasm32"))]
    bevy_tasks::block_on(work);
    outcome
}

#[derive(Default)]
struct PreparationState {
    dispatched: bevy_platform::collections::HashSet<CachedPipelineId>,
    prepared: bevy_platform::collections::HashSet<CachedPipelineId>,
}

pub struct ShaderPreparation {
    pipeline: CachedPipelineId,
    cache: SharedShaderCache,
    state: Arc<Mutex<PreparationState>>,
    shaders: Vec<(AssetId<Shader>, Vec<ShaderDefVal>)>,
}

impl ShaderPreparation {
    pub fn pipeline(&self) -> CachedPipelineId {
        self.pipeline
    }

    pub fn run(self) {
        let outcome = {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            self.shaders.iter().try_for_each(|(shader, defs)| cache.get(self.pipeline, *shader, defs).map(drop))
        };
        self.note(outcome);
    }

    pub fn most_defs(&self) -> usize {
        self.shaders.iter().map(|(_, defs)| defs.len()).max().unwrap_or(0)
    }

    pub async fn run_in_slices<F: Future<Output = ()>>(self, rest: impl Fn() -> F) {
        let mut outcome = Ok(());
        for (shader, defs) in &self.shaders {
            outcome = compile_in_slices(&self.cache, self.pipeline, *shader, defs, &rest).await;
            if outcome.is_err() {
                break;
            }
        }
        self.note(outcome);
    }

    fn note(self, outcome: Result<(), ShaderCacheError>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match outcome {
            Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) => {
                state.dispatched.remove(&self.pipeline);
            }
            _ => {
                state.prepared.insert(self.pipeline);
            }
        }
    }
}

pub const PREWARM_PIPELINE: CachedPipelineId = CachedPipelineId::MAX;

pub type ShaderKey = (String, Vec<ShaderDefVal>);

#[derive(Default)]
struct Prewarm {
    waiting: Vec<ShaderKey>,
    optional: bevy_platform::collections::HashSet<ShaderKey>,
    running: usize,
}

pub struct ShaderWarm {
    cache: SharedShaderCache,
    prewarm: Arc<Mutex<Prewarm>>,
    shaders: Vec<AssetId<Shader>>,
    key: ShaderKey,
}

impl ShaderWarm {
    pub fn run(self) {
        let mut retry = false;
        {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            for shader in &self.shaders {
                if let Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable) = cache.get(PREWARM_PIPELINE, *shader, &self.key.1) {
                    retry = true;
                }
            }
        }
        self.note(retry);
    }

    pub async fn run_in_slices<F: Future<Output = ()>>(self, rest: impl Fn() -> F) {
        let mut retry = false;
        for shader in &self.shaders {
            let outcome = compile_in_slices(&self.cache, PREWARM_PIPELINE, *shader, &self.key.1, &rest).await;
            retry |= matches!(outcome, Err(ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable));
        }
        self.note(retry);
    }

    fn note(self, retry: bool) {
        let mut prewarm = self.prewarm.lock().unwrap_or_else(PoisonError::into_inner);
        prewarm.running -= 1;
        if retry {
            prewarm.waiting.push(self.key);
        }
    }
}

#[derive(Default, Clone, Copy)]
struct StepCost {
    prepare_ms: f64,
    create_ms: f64,
}

fn blend(previous_ms: f64, measured: Duration) -> f64 {
    let measured_ms = measured.as_secs_f64() * 1000.0;
    if previous_ms == 0.0 {
        measured_ms
    } else {
        0.5 * previous_ms + 0.5 * measured_ms
    }
}

fn fits(budget: Option<Duration>, spent: Duration, next_ms: f64) -> bool {
    budget.is_none_or(|budget| spent.as_secs_f64() * 1000.0 + next_ms <= budget.as_secs_f64() * 1000.0)
}

pub fn may_create(budget: Option<Duration>, spent: Duration, create_ms: f64, created: bool) -> bool {
    fits(budget, spent, if created { create_ms } else { 0.0 })
}

#[derive(Resource)]
pub struct PipelineCache {
    layout_cache: Arc<Mutex<LayoutCache>>,
    bindgroup_layout_cache: Arc<Mutex<BindGroupLayoutCache>>,
    shader_cache: SharedShaderCache,
    device: RenderDevice,
    pipelines: Vec<CachedPipeline>,
    pending: VecDeque<CachedPipelineId>,
    cost: StepCost,
    preparation: Arc<Mutex<PreparationState>>,
    new_pipelines: Mutex<Vec<CachedPipeline>>,
    global_shader_defs: Vec<ShaderDefVal>,
    needs_shader_reload: bool,
    shader_paths: HashMap<AssetId<Shader>, String>,
    compiled_keys: Mutex<bevy_platform::collections::HashSet<(AssetId<Shader>, Vec<ShaderDefVal>)>>,
    prewarm: Arc<Mutex<Prewarm>>,
    listed: bevy_platform::collections::HashSet<ShaderKey>,
    shader_fingerprints: HashMap<AssetId<Shader>, u64>,
    makers: Option<PipelineMakers>,
    making: Vec<(CachedPipelineId, Outcome)>,
}

impl PipelineCache {
    pub fn pipelines(&self) -> impl Iterator<Item = &CachedPipeline> {
        self.pipelines.iter()
    }

    pub fn waiting_pipelines(&self) -> impl Iterator<Item = CachedPipelineId> + '_ {
        self.pending.iter().copied()
    }

    pub fn new(device: RenderDevice) -> Self {
        let mut global_shader_defs = Vec::new();
        #[cfg(all(feature = "webgl", target_arch = "wasm32", not(feature = "webgpu")))]
        {
            global_shader_defs.push("NO_ARRAY_TEXTURES_SUPPORT".into());
            global_shader_defs.push("NO_CUBE_ARRAY_TEXTURES_SUPPORT".into());
            global_shader_defs.push("SIXTEEN_BYTE_ALIGNMENT".into());
        }

        if cfg!(target_abi = "sim") {
            global_shader_defs.push("NO_CUBE_ARRAY_TEXTURES_SUPPORT".into());
        }

        let available_storage_buffer_bindings =
            device.limits().max_storage_buffers_per_shader_stage;
        global_shader_defs.push(ShaderDefVal::UInt(
            "AVAILABLE_STORAGE_BUFFER_BINDINGS".into(),
            available_storage_buffer_bindings,
        ));
        global_shader_defs.push(ShaderDefVal::Bool(
            "AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_3".into(),
            available_storage_buffer_bindings >= 3,
        ));
        global_shader_defs.push(ShaderDefVal::Bool(
            "AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_6".into(),
            available_storage_buffer_bindings >= 6,
        ));

        Self {
            shader_cache: Arc::new(Mutex::new(SlicedShaderCache::new(device.clone(), load_module))),
            device,
            layout_cache: default(),
            bindgroup_layout_cache: default(),
            pending: VecDeque::new(),
            cost: StepCost::default(),
            preparation: default(),
            new_pipelines: default(),
            pipelines: default(),
            global_shader_defs,
            needs_shader_reload: true,
            shader_paths: default(),
            compiled_keys: default(),
            prewarm: default(),
            listed: default(),
            shader_fingerprints: default(),
            makers: None,
            making: Vec::new(),
        }
    }

    pub fn make_pipelines_with(&mut self, makers: PipelineMakers) {
        self.makers = Some(makers);
    }

    fn take_made(&mut self) {
        let mut index = 0;
        while index < self.making.len() {
            let Some(made) = self.making[index].1.lock().unwrap_or_else(PoisonError::into_inner).take() else {
                index += 1;
                continue;
            };
            let (id, _) = self.making.swap_remove(index);
            match made {
                Ok(pipeline) => self.pipelines[id].state = CachedPipelineState::Ok(pipeline),
                Err(why) => self.settle_failed(id, ShaderCacheError::CreateShaderModule(why)),
            }
        }
    }

    pub fn set_prewarm(&mut self, keys: Vec<ShaderKey>) {
        self.listed = keys.iter().cloned().collect();
        self.prewarm.lock().unwrap_or_else(PoisonError::into_inner).waiting = keys;
    }

    pub fn add_optional_prewarm(&mut self, keys: Vec<ShaderKey>) {
        let mut prewarm = self.prewarm.lock().unwrap_or_else(PoisonError::into_inner);
        for key in keys {
            if self.listed.insert(key.clone()) {
                prewarm.optional.insert(key.clone());
                prewarm.waiting.push(key);
            }
        }
    }

    pub fn unlisted_shader_keys(&self) -> Vec<ShaderKey> {
        self.compiled_shader_keys().into_iter().filter(|key| !self.listed.contains(key)).collect()
    }

    pub fn take_prewarm_jobs(&mut self) -> Vec<ShaderWarm> {
        let mut prewarm = self.prewarm.lock().unwrap_or_else(PoisonError::into_inner);
        let waiting = core::mem::take(&mut prewarm.waiting);
        let mut jobs = Vec::new();
        for key in waiting {
            let shaders: Vec<AssetId<Shader>> = self.shader_paths.iter().filter(|(_, path)| **path == key.0).map(|(id, _)| *id).collect();
            if shaders.is_empty() {
                prewarm.waiting.push(key);
                continue;
            }
            prewarm.running += 1;
            jobs.push(ShaderWarm { cache: self.shader_cache.clone(), prewarm: self.prewarm.clone(), shaders, key });
        }
        jobs
    }

    pub fn prewarm_left(&self) -> usize {
        let prewarm = self.prewarm.lock().unwrap_or_else(PoisonError::into_inner);
        prewarm.waiting.iter().filter(|key| !prewarm.optional.contains(*key)).count() + prewarm.running
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len() + self.making.len() + self.new_pipelines.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    pub fn compiled_shader_keys(&self) -> Vec<ShaderKey> {
        let compiled = self.compiled_keys.lock().unwrap_or_else(PoisonError::into_inner);
        let mut keys: Vec<ShaderKey> = compiled.iter().filter_map(|(id, defs)| self.shader_paths.get(id).map(|path| (path.clone(), defs.clone()))).collect();
        keys.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| format!("{:?}", a.1).cmp(&format!("{:?}", b.1))));
        keys.dedup();
        keys
    }

    fn record_compiled(&self, shaders: &[(AssetId<Shader>, Vec<ShaderDefVal>)]) {
        let mut compiled = self.compiled_keys.lock().unwrap_or_else(PoisonError::into_inner);
        for key in shaders {
            if !compiled.contains(key) {
                compiled.insert(key.clone());
            }
        }
    }

    #[inline]
    pub fn get_render_pipeline_state(&self, id: CachedRenderPipelineId) -> &CachedPipelineState {
        self.pipelines
            .get(id.id())
            .map_or(&CachedPipelineState::Queued, |pipeline| &pipeline.state)
    }

    #[inline]
    pub fn get_compute_pipeline_state(&self, id: CachedComputePipelineId) -> &CachedPipelineState {
        self.pipelines
            .get(id.id())
            .map_or(&CachedPipelineState::Queued, |pipeline| &pipeline.state)
    }

    #[inline]
    pub fn get_render_pipeline_descriptor(
        &self,
        id: CachedRenderPipelineId,
    ) -> &RenderPipelineDescriptor {
        match &self.pipelines[id.id()].descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(descriptor) => descriptor,
            PipelineDescriptor::ComputePipelineDescriptor(_)
            | PipelineDescriptor::MeshPipelineDescriptor(_) => unreachable!(),
        }
    }

    #[inline]
    pub fn get_compute_pipeline_descriptor(
        &self,
        id: CachedComputePipelineId,
    ) -> &ComputePipelineDescriptor {
        match &self.pipelines[id.id()].descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(_)
            | PipelineDescriptor::MeshPipelineDescriptor(_) => unreachable!(),
            PipelineDescriptor::ComputePipelineDescriptor(descriptor) => descriptor,
        }
    }

    #[inline]
    pub fn get_mesh_pipeline_descriptor(
        &self,
        id: CachedRenderPipelineId,
    ) -> &MeshPipelineDescriptor {
        match &self.pipelines[id.id()].descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(_)
            | PipelineDescriptor::ComputePipelineDescriptor(_) => unreachable!(),
            PipelineDescriptor::MeshPipelineDescriptor(descriptor) => descriptor,
        }
    }

    #[inline]
    pub fn get_render_pipeline(&self, id: CachedRenderPipelineId) -> Option<&RenderPipeline> {
        if let CachedPipelineState::Ok(
            Pipeline::RenderPipeline(pipeline) | Pipeline::MeshPipeline(pipeline),
        ) = &self.pipelines.get(id.id())?.state
        {
            Some(pipeline)
        } else {
            None
        }
    }

    #[inline]
    pub fn get_compute_pipeline(&self, id: CachedComputePipelineId) -> Option<&ComputePipeline> {
        if let CachedPipelineState::Ok(Pipeline::ComputePipeline(pipeline)) =
            &self.pipelines.get(id.id())?.state
        {
            Some(pipeline)
        } else {
            None
        }
    }

    pub fn queue_render_pipeline(
        &self,
        descriptor: RenderPipelineDescriptor,
    ) -> CachedRenderPipelineId {
        let mut new_pipelines = self
            .new_pipelines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let id = CachedRenderPipelineId::new(self.pipelines.len() + new_pipelines.len());
        let path = |shader: &Handle<Shader>| self.shader_paths.get(&shader.id()).cloned().unwrap_or_else(|| String::from("?"));
        let fragment = descriptor.fragment.as_ref().map_or_else(|| String::from("-"), |fragment| format!("{} {}", path(&fragment.shader), fragment.shader_defs.len()));
        note_shader_cache_event(|ms| format!("{ms}\tqueued render\t{}\t{} {} | {fragment}", descriptor.label.as_deref().unwrap_or("-"), path(&descriptor.vertex.shader), descriptor.vertex.shader_defs.len()));
        new_pipelines.push(CachedPipeline {
            descriptor: PipelineDescriptor::RenderPipelineDescriptor(Box::new(descriptor)),
            state: CachedPipelineState::Queued,
        });
        id
    }

    pub fn queue_compute_pipeline(
        &self,
        descriptor: ComputePipelineDescriptor,
    ) -> CachedComputePipelineId {
        let mut new_pipelines = self
            .new_pipelines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let id = CachedComputePipelineId::new(self.pipelines.len() + new_pipelines.len());
        let path = self.shader_paths.get(&descriptor.shader.id()).cloned().unwrap_or_else(|| String::from("?"));
        note_shader_cache_event(|ms| format!("{ms}\tqueued compute\t{}\t{path} {}", descriptor.label.as_deref().unwrap_or("-"), descriptor.shader_defs.len()));
        new_pipelines.push(CachedPipeline {
            descriptor: PipelineDescriptor::ComputePipelineDescriptor(Box::new(descriptor)),
            state: CachedPipelineState::Queued,
        });
        id
    }

    pub fn queue_mesh_pipeline(
        &self,
        descriptor: MeshPipelineDescriptor,
    ) -> CachedRenderPipelineId {
        let mut new_pipelines = self
            .new_pipelines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let id = CachedRenderPipelineId::new(self.pipelines.len() + new_pipelines.len());
        new_pipelines.push(CachedPipeline {
            descriptor: PipelineDescriptor::MeshPipelineDescriptor(Box::new(descriptor)),
            state: CachedPipelineState::Queued,
        });
        id
    }

    pub fn get_bind_group_layout(
        &self,
        bind_group_layout_descriptor: &BindGroupLayoutDescriptor,
    ) -> BindGroupLayout {
        self.bindgroup_layout_cache
            .lock()
            .unwrap()
            .get(&self.device, bind_group_layout_descriptor)
    }

    pub fn shader_cache_events() -> Vec<String> {
        SHADER_CACHE_EVENTS.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub fn set_shader(&mut self, id: AssetId<Shader>, shader: Shader) {
        let path = shader.path.clone();
        let fingerprint = source_hash(&format!("{:?}{:?}{:?}{:?}", shader.source, shader.import_path, shader.imports, shader.shader_defs));
        if self.shader_fingerprints.insert(id, fingerprint) == Some(fingerprint) {
            note_shader_cache_event(|ms| format!("{ms}\tset unchanged\t{path}\t0 pipelines"));
            return;
        }
        let known = self.shader_paths.insert(id, path.clone()).is_some();
        let cleared = self.shader_cache.lock().unwrap().set_shader(id, shader);
        if known {
            note_shader_cache_event(|ms| format!("{ms}\tset again\t{path}\t{} pipelines", cleared.len()));
        }
        let pipelines_to_queue: Vec<CachedPipelineId> = cleared.into_iter().filter(|pipeline| *pipeline != PREWARM_PIPELINE).collect();
        for cached_pipeline in pipelines_to_queue {
            self.pipelines[cached_pipeline].state = CachedPipelineState::Queued;
            self.enqueue(cached_pipeline);
        }
    }

    pub fn remove_shader(&mut self, shader: AssetId<Shader>) {
        self.shader_fingerprints.remove(&shader);
        let path = self.shader_paths.remove(&shader);
        let cleared = self.shader_cache.lock().unwrap().remove(shader);
        note_shader_cache_event(|ms| format!("{ms}\tremoved\t{}\t{} pipelines", path.as_deref().unwrap_or("?"), cleared.len()));
        let pipelines_to_queue: Vec<CachedPipelineId> = cleared.into_iter().filter(|pipeline| *pipeline != PREWARM_PIPELINE).collect();
        for cached_pipeline in pipelines_to_queue {
            self.pipelines[cached_pipeline].state = CachedPipelineState::Queued;
            self.enqueue(cached_pipeline);
        }
    }

    fn start_create_render_pipeline(
        &mut self,
        id: CachedPipelineId,
        descriptor: RenderPipelineDescriptor,
    ) -> Result<Started, ShaderCacheError> {
        let device = self.device.clone();
        let makers = self.makers;
        let shader_cache = self.shader_cache.clone();
        let layout_cache = self.layout_cache.clone();
        let mut bindgroup_layout_cache = self.bindgroup_layout_cache.lock().unwrap();
        let bind_group_layout = descriptor
            .layout
            .iter()
            .map(|bind_group_layout_descriptor| {
                bindgroup_layout_cache.get(&self.device, bind_group_layout_descriptor)
            })
            .collect::<SmallVec<[_; BIND_GROUP_LAYOUTS_INLINE_CAPACITY]>>();

        create_pipeline_task(
            async move {
                let mut shader_cache = shader_cache.lock().unwrap();
                let mut layout_cache = layout_cache.lock().unwrap();

                let vertex_module = match shader_cache.get(
                    id,
                    descriptor.vertex.shader.id(),
                    &descriptor.vertex.shader_defs,
                ) {
                    Ok(module) => module,
                    Err(err) => return Err(err),
                };

                let fragment_module = match &descriptor.fragment {
                    Some(fragment) => {
                        match shader_cache.get(id, fragment.shader.id(), &fragment.shader_defs) {
                            Ok(module) => Some(module),
                            Err(err) => return Err(err),
                        }
                    }
                    None => None,
                };

                let layout = if descriptor.layout.is_empty() && descriptor.immediate_size == 0 {
                    None
                } else {
                    Some(layout_cache.get(&device, &bind_group_layout, descriptor.immediate_size))
                };

                drop((shader_cache, layout_cache));

                let vertex_buffer_layouts = descriptor
                    .vertex
                    .buffers
                    .iter()
                    .map(|layout| {
                        Some(RawVertexBufferLayout {
                            array_stride: layout.array_stride,
                            attributes: &layout.attributes,
                            step_mode: layout.step_mode,
                        })
                    })
                    .collect::<Vec<_>>();

                let fragment_data = descriptor.fragment.as_ref().map(|fragment| {
                    (
                        fragment_module.unwrap(),
                        fragment.entry_point.as_deref(),
                        fragment.targets.as_slice(),
                        fragment
                            .constants
                            .iter()
                            .map(|(k, v)| (k.as_ref(), *v))
                            .collect::<Vec<_>>(),
                    )
                });

                let vertex_constants: Vec<(&str, f64)> = descriptor
                    .vertex
                    .constants
                    .iter()
                    .map(|(k, v)| (k.as_ref(), *v))
                    .collect();

                let descriptor = RawRenderPipelineDescriptor {
                    multiview_mask: None,
                    depth_stencil: descriptor.depth_stencil.clone(),
                    label: descriptor.label.as_deref(),
                    layout: layout.as_ref().map(|layout| -> &PipelineLayout { layout }),
                    multisample: descriptor.multisample,
                    primitive: descriptor.primitive,
                    vertex: RawVertexState {
                        buffers: &vertex_buffer_layouts,
                        entry_point: descriptor.vertex.entry_point.as_deref(),
                        module: &vertex_module,
                        compilation_options: PipelineCompilationOptions {
                            constants: &vertex_constants,
                            zero_initialize_workgroup_memory: descriptor
                                .zero_initialize_workgroup_memory,
                        },
                    },
                    fragment: fragment_data.as_ref().map(
                        |(module, entry_point, targets, constants)| RawFragmentState {
                            entry_point: entry_point.as_deref(),
                            module,
                            targets,
                            compilation_options: PipelineCompilationOptions {
                                constants,
                                zero_initialize_workgroup_memory: descriptor
                                    .zero_initialize_workgroup_memory,
                            },
                        },
                    ),
                    cache: None,
                };

                Ok(match makers {
                    Some(makers) => {
                        let made = (makers.render)(device.wgpu_device(), &descriptor);
                        Started::Later(outcome_of(async move { made.await.map(|pipeline| Pipeline::RenderPipeline(pipeline.into())) }))
                    }
                    None => Started::Now(Pipeline::RenderPipeline(device.create_render_pipeline(&descriptor))),
                })
            },
        )
    }

    fn start_create_compute_pipeline(
        &mut self,
        id: CachedPipelineId,
        descriptor: ComputePipelineDescriptor,
    ) -> Result<Started, ShaderCacheError> {
        let device = self.device.clone();
        let makers = self.makers;
        let shader_cache = self.shader_cache.clone();
        let layout_cache = self.layout_cache.clone();
        let mut bindgroup_layout_cache = self.bindgroup_layout_cache.lock().unwrap();
        let bind_group_layout = descriptor
            .layout
            .iter()
            .map(|bind_group_layout_descriptor| {
                bindgroup_layout_cache.get(&self.device, bind_group_layout_descriptor)
            })
            .collect::<SmallVec<[_; BIND_GROUP_LAYOUTS_INLINE_CAPACITY]>>();

        create_pipeline_task(
            async move {
                let mut shader_cache = shader_cache.lock().unwrap();
                let mut layout_cache = layout_cache.lock().unwrap();

                let compute_module =
                    match shader_cache.get(id, descriptor.shader.id(), &descriptor.shader_defs) {
                        Ok(module) => module,
                        Err(err) => return Err(err),
                    };

                let layout = if descriptor.layout.is_empty() && descriptor.immediate_size == 0 {
                    None
                } else {
                    Some(layout_cache.get(&device, &bind_group_layout, descriptor.immediate_size))
                };

                drop((shader_cache, layout_cache));

                let constants: Vec<(&str, f64)> = descriptor
                    .constants
                    .iter()
                    .map(|(k, v)| (k.as_ref(), *v))
                    .collect();
                let descriptor = RawComputePipelineDescriptor {
                    label: descriptor.label.as_deref(),
                    layout: layout.as_ref().map(|layout| -> &PipelineLayout { layout }),
                    module: &compute_module,
                    entry_point: descriptor.entry_point.as_deref(),
                    compilation_options: PipelineCompilationOptions {
                        constants: &constants,
                        zero_initialize_workgroup_memory: descriptor
                            .zero_initialize_workgroup_memory,
                    },
                    cache: None,
                };

                Ok(match makers {
                    Some(makers) => {
                        let made = (makers.compute)(device.wgpu_device(), &descriptor);
                        Started::Later(outcome_of(async move { made.await.map(|pipeline| Pipeline::ComputePipeline(pipeline.into())) }))
                    }
                    None => Started::Now(Pipeline::ComputePipeline(device.create_compute_pipeline(&descriptor))),
                })
            },
        )
    }

    fn start_create_mesh_pipeline(
        &mut self,
        id: CachedPipelineId,
        descriptor: MeshPipelineDescriptor,
    ) -> Result<Started, ShaderCacheError> {
        let device = self.device.clone();
        let shader_cache = self.shader_cache.clone();
        let layout_cache = self.layout_cache.clone();
        let mut bindgroup_layout_cache = self.bindgroup_layout_cache.lock().unwrap();
        let bind_group_layout = descriptor
            .layout
            .iter()
            .map(|bind_group_layout_descriptor| {
                bindgroup_layout_cache.get(&self.device, bind_group_layout_descriptor)
            })
            .collect::<SmallVec<[_; BIND_GROUP_LAYOUTS_INLINE_CAPACITY]>>();

        create_pipeline_task(
            async move {
                let mut shader_cache = shader_cache.lock().unwrap();
                let mut layout_cache = layout_cache.lock().unwrap();

                let mesh_module = match shader_cache.get(
                    id,
                    descriptor.mesh.shader.id(),
                    &descriptor.mesh.shader_defs,
                ) {
                    Ok(module) => module,
                    Err(err) => return Err(err),
                };

                let fragment_module = match &descriptor.fragment {
                    Some(fragment) => {
                        match shader_cache.get(id, fragment.shader.id(), &fragment.shader_defs) {
                            Ok(module) => Some(module),
                            Err(err) => return Err(err),
                        }
                    }
                    None => None,
                };

                let task_module = match &descriptor.task {
                    Some(task) => match shader_cache.get(id, task.shader.id(), &task.shader_defs) {
                        Ok(module) => Some(module),
                        Err(err) => return Err(err),
                    },
                    None => None,
                };

                let layout = if descriptor.layout.is_empty() && descriptor.immediate_size == 0 {
                    None
                } else {
                    Some(layout_cache.get(&device, &bind_group_layout, descriptor.immediate_size))
                };

                drop((shader_cache, layout_cache));

                let fragment_data = descriptor.fragment.as_ref().map(|fragment| {
                    (
                        fragment_module.unwrap(),
                        fragment.entry_point.as_deref(),
                        fragment.targets.as_slice(),
                        fragment
                            .constants
                            .iter()
                            .map(|(k, v)| (k.as_ref(), *v))
                            .collect::<Vec<_>>(),
                    )
                });

                let mesh_constants: Vec<(&str, f64)> = descriptor
                    .mesh
                    .constants
                    .iter()
                    .map(|(k, v)| (k.as_ref(), *v))
                    .collect();

                let task_data = descriptor.task.as_ref().map(|task| {
                    (
                        task_module.unwrap(),
                        task.entry_point.as_deref(),
                        task.constants
                            .iter()
                            .map(|(k, v)| (k.as_ref(), *v))
                            .collect::<Vec<_>>(),
                    )
                });

                let descriptor = RawMeshPipelineDescriptor {
                    multiview: None,
                    depth_stencil: descriptor.depth_stencil.clone(),
                    label: descriptor.label.as_deref(),
                    layout: layout.as_ref().map(|layout| -> &PipelineLayout { layout }),
                    multisample: descriptor.multisample,
                    primitive: descriptor.primitive,
                    task: task_data
                        .as_ref()
                        .map(|(module, entry_point, constants)| RawTaskState {
                            entry_point: entry_point.as_deref(),
                            module,
                            compilation_options: PipelineCompilationOptions {
                                constants,
                                zero_initialize_workgroup_memory: descriptor
                                    .zero_initialize_workgroup_memory,
                            },
                        }),
                    mesh: RawMeshState {
                        module: &mesh_module,
                        entry_point: descriptor.mesh.entry_point.as_deref(),
                        compilation_options: PipelineCompilationOptions {
                            constants: &mesh_constants,
                            zero_initialize_workgroup_memory: descriptor
                                .zero_initialize_workgroup_memory,
                        },
                    },
                    fragment: fragment_data.as_ref().map(
                        |(module, entry_point, targets, constants)| RawFragmentState {
                            entry_point: entry_point.as_deref(),
                            module,
                            targets,
                            compilation_options: PipelineCompilationOptions {
                                constants,
                                zero_initialize_workgroup_memory: descriptor
                                    .zero_initialize_workgroup_memory,
                            },
                        },
                    ),
                    cache: None,
                };

                Ok(Started::Now(Pipeline::MeshPipeline(
                    device.create_mesh_pipeline(&descriptor),
                )))
            },
        )
    }
    pub fn process_queue_under(&mut self, policy: PipelineQueuePolicy) {
        self.admit_new_pipelines();
        self.take_made();
        if !policy.open {
            return;
        }
        let started = Instant::now();
        let mut ran_step = false;
        let mut created = false;
        let mut attempts = self.pending.len();
        while attempts > 0 {
            attempts -= 1;
            let Some(&id) = self.pending.front() else {
                break;
            };
            if policy.prepare_elsewhere && !self.preparation.lock().unwrap_or_else(PoisonError::into_inner).prepared.contains(&id) {
                self.pending.rotate_left(1);
                continue;
            }
            if ran_step && !fits(policy.budget, started.elapsed(), self.cost.prepare_ms) {
                break;
            }
            let began = Instant::now();
            let prepared = self.prepare_shaders(id);
            self.cost.prepare_ms = blend(self.cost.prepare_ms, began.elapsed());
            ran_step = true;
            if let Err(err) = prepared {
                self.pending.pop_front();
                self.settle_failed(id, err);
                continue;
            }
            if !may_create(policy.budget, started.elapsed(), self.cost.create_ms, created) {
                break;
            }
            self.pending.pop_front();
            self.forget_preparation(id);
            let began = Instant::now();
            self.create_pipeline(id);
            created = true;
            self.cost.create_ms = blend(self.cost.create_ms, began.elapsed());
        }
    }

    fn admit_new_pipelines(&mut self) {
        let mut new_pipelines = self
            .new_pipelines
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        for new_pipeline in new_pipelines.drain(..) {
            let id = self.pipelines.len();
            self.pipelines.push(new_pipeline);
            self.pending.push_back(id);
        }
    }

    fn forget_preparation(&self, id: CachedPipelineId) {
        let mut state = self.preparation.lock().unwrap_or_else(PoisonError::into_inner);
        state.dispatched.remove(&id);
        state.prepared.remove(&id);
    }

    pub fn take_shader_preparations(&mut self) -> Vec<ShaderPreparation> {
        self.admit_new_pipelines();
        let mut state = self.preparation.lock().unwrap_or_else(PoisonError::into_inner);
        let mut preparations = Vec::new();
        for &id in &self.pending {
            if !state.dispatched.insert(id) {
                continue;
            }
            let shaders = match &self.pipelines[id].descriptor {
                PipelineDescriptor::RenderPipelineDescriptor(descriptor) => core::iter::once((descriptor.vertex.shader.id(), descriptor.vertex.shader_defs.clone()))
                    .chain(descriptor.fragment.iter().map(|fragment| (fragment.shader.id(), fragment.shader_defs.clone())))
                    .collect(),
                PipelineDescriptor::ComputePipelineDescriptor(descriptor) => vec![(descriptor.shader.id(), descriptor.shader_defs.clone())],
                PipelineDescriptor::MeshPipelineDescriptor(descriptor) => descriptor
                    .task
                    .iter()
                    .map(|task| (task.shader.id(), task.shader_defs.clone()))
                    .chain(core::iter::once((descriptor.mesh.shader.id(), descriptor.mesh.shader_defs.clone())))
                    .chain(descriptor.fragment.iter().map(|fragment| (fragment.shader.id(), fragment.shader_defs.clone())))
                    .collect(),
            };
            self.record_compiled(&shaders);
            preparations.push(ShaderPreparation { pipeline: id, cache: self.shader_cache.clone(), state: self.preparation.clone(), shaders });
        }
        preparations
    }

    fn enqueue(&mut self, id: CachedPipelineId) {
        self.forget_preparation(id);
        self.making.retain(|(making, _)| *making != id);
        if !self.pending.contains(&id) {
            self.pending.push_back(id);
        }
    }

    fn prepare_shaders(&self, id: CachedPipelineId) -> Result<(), ShaderCacheError> {
        let used: Vec<(AssetId<Shader>, Vec<ShaderDefVal>)> = match &self.pipelines[id].descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(descriptor) => core::iter::once((descriptor.vertex.shader.id(), descriptor.vertex.shader_defs.clone()))
                .chain(descriptor.fragment.iter().map(|fragment| (fragment.shader.id(), fragment.shader_defs.clone())))
                .collect(),
            PipelineDescriptor::ComputePipelineDescriptor(descriptor) => vec![(descriptor.shader.id(), descriptor.shader_defs.clone())],
            PipelineDescriptor::MeshPipelineDescriptor(_) => Vec::new(),
        };
        self.record_compiled(&used);
        let mut shader_cache = self.shader_cache.lock().unwrap();
        match &self.pipelines[id].descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(descriptor) => {
                shader_cache.get(id, descriptor.vertex.shader.id(), &descriptor.vertex.shader_defs)?;
                if let Some(fragment) = &descriptor.fragment {
                    shader_cache.get(id, fragment.shader.id(), &fragment.shader_defs)?;
                }
            }
            PipelineDescriptor::ComputePipelineDescriptor(descriptor) => {
                shader_cache.get(id, descriptor.shader.id(), &descriptor.shader_defs)?;
            }
            PipelineDescriptor::MeshPipelineDescriptor(descriptor) => {
                if let Some(task) = &descriptor.task {
                    shader_cache.get(id, task.shader.id(), &task.shader_defs)?;
                }
                shader_cache.get(id, descriptor.mesh.shader.id(), &descriptor.mesh.shader_defs)?;
                if let Some(fragment) = &descriptor.fragment {
                    shader_cache.get(id, fragment.shader.id(), &fragment.shader_defs)?;
                }
            }
        }
        Ok(())
    }

    fn create_pipeline(&mut self, id: CachedPipelineId) {
        let started = match &self.pipelines[id].descriptor {
            PipelineDescriptor::RenderPipelineDescriptor(descriptor) => {
                let descriptor = descriptor.clone();
                self.start_create_render_pipeline(id, *descriptor)
            }
            PipelineDescriptor::ComputePipelineDescriptor(descriptor) => {
                let descriptor = descriptor.clone();
                self.start_create_compute_pipeline(id, *descriptor)
            }
            PipelineDescriptor::MeshPipelineDescriptor(descriptor) => {
                let descriptor = descriptor.clone();
                self.start_create_mesh_pipeline(id, *descriptor)
            }
        };
        match started {
            Err(err) => self.settle_failed(id, err),
            Ok(Started::Now(pipeline)) => self.pipelines[id].state = CachedPipelineState::Ok(pipeline),
            Ok(Started::Later(outcome)) => self.making.push((id, outcome)),
        }
    }

    fn settle_failed(&mut self, id: CachedPipelineId, err: ShaderCacheError) {
        match &err {
            ShaderCacheError::ShaderNotLoaded(_) | ShaderCacheError::ShaderImportNotYetAvailable => {
                bevy_log::debug!("retry processing pipeline {id}: {err}");
                self.pipelines[id].state = CachedPipelineState::Queued;
                self.enqueue(id);
            }
            ShaderCacheError::ProcessShaderError(error_detail) => {
                if std::env::var("VERBOSE_SHADER_ERROR")
                    .is_ok_and(|v| !(v.is_empty() || v == "0" || v == "false"))
                {
                    error!("{}", pipeline_error_context(&self.pipelines[id]));
                }
                error!("failed to process shader error:\n{}", error_detail);
                self.pipelines[id].state = CachedPipelineState::Err(err);
            }
            ShaderCacheError::CreateShaderModule(description) => {
                error!("failed to create shader module: {}", description);
                self.pipelines[id].state = CachedPipelineState::Err(err);
            }
        }
    }

    pub(crate) fn process_pipeline_queue_system(
        mut cache: ResMut<Self>,
        policy: Option<Res<PipelineQueuePolicy>>,
    ) {
        let policy = policy.map_or(PipelineQueuePolicy::UNLIMITED, |policy| *policy);
        cache.process_queue_under(policy);
    }

    pub(crate) fn extract_shaders(
        mut cache: ResMut<Self>,
        shaders: Extract<Res<Assets<Shader>>>,
        mut events: Extract<MessageReader<AssetEvent<Shader>>>,
    ) {
        if cache.needs_shader_reload {
            cache.needs_shader_reload = false;
            for (id, shader) in shaders.iter() {
                let mut shader = shader.clone();
                shader
                    .shader_defs
                    .splice(0..0, cache.global_shader_defs.iter().cloned());
                cache.set_shader(id, shader);
            }
            for _ in events.read() {}
            return;
        }

        for event in events.read() {
            #[expect(
                clippy::match_same_arms,
                reason = "LoadedWithDependencies is marked as a TODO, so it's likely this will no longer lint soon."
            )]
            match event {
                AssetEvent::Added { id } | AssetEvent::Modified { id } => {
                    if let Some(shader) = shaders.get(*id) {
                        let mut shader = shader.clone();
                        shader
                            .shader_defs
                            .splice(0..0, cache.global_shader_defs.iter().cloned());

                        cache.set_shader(*id, shader);
                    }
                }
                AssetEvent::Removed { id } => cache.remove_shader(*id),
                AssetEvent::Unused { .. } => {}
                AssetEvent::LoadedWithDependencies { .. } => {
                }
            }
        }
    }
}

fn pipeline_error_context(cached_pipeline: &CachedPipeline) -> String {
    fn format(
        shader: &Handle<Shader>,
        entry: &Option<Cow<'static, str>>,
        shader_defs: &[ShaderDefVal],
    ) -> String {
        let source = match shader.path() {
            Some(path) => path.path().to_string_lossy().to_string(),
            None => String::new(),
        };
        let entry = match entry {
            Some(entry) => entry.to_string(),
            None => String::new(),
        };
        let shader_defs = shader_defs
            .iter()
            .flat_map(|def| match def {
                ShaderDefVal::Bool(k, v) if *v => Some(k.to_string()),
                ShaderDefVal::Int(k, v) => Some(format!("{k} = {v}")),
                ShaderDefVal::UInt(k, v) => Some(format!("{k} = {v}")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", ");
        format!("{source}:{entry}\nshader defs: {shader_defs}")
    }
    match &cached_pipeline.descriptor {
        PipelineDescriptor::RenderPipelineDescriptor(desc) => {
            let vert = &desc.vertex;
            let vert_str = format(&vert.shader, &vert.entry_point, &vert.shader_defs);
            let Some(frag) = desc.fragment.as_ref() else {
                return vert_str;
            };
            let frag_str = format(&frag.shader, &frag.entry_point, &frag.shader_defs);
            format!("vertex {vert_str}\nfragment {frag_str}")
        }
        PipelineDescriptor::ComputePipelineDescriptor(desc) => {
            format(&desc.shader, &desc.entry_point, &desc.shader_defs)
        }
        PipelineDescriptor::MeshPipelineDescriptor(desc) => {
            let mesh = &desc.mesh;
            let mesh_str = format(&mesh.shader, &mesh.entry_point, &mesh.shader_defs);

            let task = &desc.task;
            let task_str = task
                .as_ref()
                .map(|task| format(&task.shader, &task.entry_point, &task.shader_defs));

            let frag = &desc.fragment;
            let frag_str = frag
                .as_ref()
                .map(|frag| format(&frag.shader, &frag.entry_point, &frag.shader_defs));

            match (task_str, frag_str) {
                (None, None) => format!("mesh {mesh_str}"),
                (None, Some(frag_str)) => format!("mesh {mesh_str}\nfragment {frag_str}"),
                (Some(task_str), None) => format!("task {task_str}\nmesh {mesh_str}"),
                (Some(task_str), Some(frag_str)) => {
                    format!("task {task_str}\nmesh {mesh_str}\nfragment {frag_str}")
                }
            }
        }
    }
}

fn create_pipeline_task(task: impl Future<Output = Result<Started, ShaderCacheError>>) -> Result<Started, ShaderCacheError> {
    bevy_tasks::block_on(task)
}

#[cfg(test)]
mod preparation_tests {
    use super::*;
    use crate::test_utils::create_dummy_device;

    const SHADER: Handle<Shader> = bevy_asset::uuid_handle!("6f1a4c0e-2b7d-4e59-9c3a-0d8e5b7f1a21");

    const ELSEWHERE: PipelineQueuePolicy = PipelineQueuePolicy { open: true, budget: None, prepare_elsewhere: true };

    const IN_PLACE: PipelineQueuePolicy = PipelineQueuePolicy { open: true, budget: None, prepare_elsewhere: false };

    fn compute(cache: &PipelineCache) -> CachedComputePipelineId {
        cache.queue_compute_pipeline(ComputePipelineDescriptor {
            label: None,
            layout: Vec::new(),
            immediate_size: 0,
            shader: SHADER,
            shader_defs: Vec::new(),
            entry_point: Some("main".into()),
            zero_initialize_workgroup_memory: false,
            constants: Vec::new(),
        })
    }

    fn cache_with_broken_shader() -> PipelineCache {
        let (device, _) = create_dummy_device();
        let mut cache = PipelineCache::new(device);
        cache.set_shader(SHADER.id(), Shader::from_wgsl("this is not a shader", "preparation_test.wgsl"));
        cache
    }

    fn failed(cache: &PipelineCache, id: CachedComputePipelineId) -> bool {
        matches!(cache.get_compute_pipeline_state(id), CachedPipelineState::Err(_))
    }

    fn queued(cache: &PipelineCache, id: CachedComputePipelineId) -> bool {
        matches!(cache.get_compute_pipeline_state(id), CachedPipelineState::Queued)
    }

    #[test]
    fn an_identical_shader_set_again_keeps_its_pipelines_and_a_changed_one_requeues_them() {
        let mut cache = cache_with_broken_shader();
        let id = compute(&cache);
        cache.process_queue_under(IN_PLACE);
        assert!(failed(&cache, id));
        cache.set_shader(SHADER.id(), Shader::from_wgsl("this is not a shader", "preparation_test.wgsl"));
        assert!(failed(&cache, id), "an identical shader cleared the cache and requeued its pipeline");
        cache.set_shader(SHADER.id(), Shader::from_wgsl("this is still not a shader", "preparation_test.wgsl"));
        assert!(queued(&cache, id), "a changed shader must requeue its pipeline");
    }

    #[test]
    fn an_optional_key_with_no_shader_does_not_hold_the_page_back_and_is_warmed_once_it_loads() {
        let (device, _) = create_dummy_device();
        let mut cache = PipelineCache::new(device);
        let key = |path: &str| (String::from(path), Vec::new());
        cache.set_prewarm(alloc::vec![key("listed.wgsl")]);
        cache.add_optional_prewarm(alloc::vec![key("preparation_test.wgsl"), key("listed.wgsl")]);
        assert!(cache.take_prewarm_jobs().is_empty());
        assert_eq!(cache.prewarm_left(), 1, "only the listed key may hold the page back");
        cache.set_shader(SHADER.id(), Shader::from_wgsl("this is not a shader", "preparation_test.wgsl"));
        let jobs = cache.take_prewarm_jobs();
        assert_eq!(jobs.len(), 1);
        assert_eq!(cache.prewarm_left(), 2, "a running optional key is work in hand");
        jobs.into_iter().for_each(ShaderWarm::run);
        assert_eq!(cache.prewarm_left(), 1);
    }

    #[test]
    fn a_source_compiled_once_is_reused_instead_of_created_again() {
        let (device, _) = create_dummy_device();
        let source = String::from("@compute @workgroup_size(1) fn reused_once_main() {}");
        let hash = source_hash(&source);
        assert!(load_module(&device, ShaderCacheSource::Wgsl(source.clone()), &ValidateShader::Disabled).is_ok());
        assert!(COMPILED_MODULES.with_borrow_mut(|modules| modules.for_device(&device).contains_key(&hash)));
        assert!(load_module(&device, ShaderCacheSource::Wgsl(source), &ValidateShader::Disabled).is_ok());
        let events = PipelineCache::shader_cache_events();
        let mark = format!("{hash:016x}");
        assert!(events.iter().any(|event| event.contains("\treused\t") && event.contains(&mark)), "{events:?}");
        assert!(!events.iter().any(|event| event.contains("\trecompiled\t") && event.contains(&mark)), "{events:?}");
    }

    #[test]
    fn in_place_the_queue_compiles_the_shader_in_the_frame() {
        let mut cache = cache_with_broken_shader();
        let id = compute(&cache);
        cache.process_queue_under(IN_PLACE);
        assert!(failed(&cache, id));
    }

    #[test]
    fn elsewhere_the_queue_waits_for_the_preparation_and_dispatches_it_once() {
        let mut cache = cache_with_broken_shader();
        let id = compute(&cache);
        cache.process_queue_under(ELSEWHERE);
        assert!(queued(&cache, id));
        let preparations = cache.take_shader_preparations();
        assert_eq!(preparations.iter().map(ShaderPreparation::pipeline).collect::<Vec<_>>(), vec![id.id()]);
        assert!(cache.take_shader_preparations().is_empty());
        cache.process_queue_under(ELSEWHERE);
        assert!(queued(&cache, id));
        preparations.into_iter().for_each(ShaderPreparation::run);
        cache.process_queue_under(ELSEWHERE);
        assert!(failed(&cache, id));
    }

    #[test]
    fn a_preparation_that_meets_a_missing_shader_is_dispatched_again() {
        let (device, _) = create_dummy_device();
        let mut cache = PipelineCache::new(device);
        let id = compute(&cache);
        cache.take_shader_preparations().into_iter().for_each(ShaderPreparation::run);
        cache.process_queue_under(ELSEWHERE);
        assert!(queued(&cache, id));
        cache.set_shader(SHADER.id(), Shader::from_wgsl("this is not a shader", "preparation_test.wgsl"));
        let again = cache.take_shader_preparations();
        assert_eq!(again.len(), 1);
        again.into_iter().for_each(ShaderPreparation::run);
        cache.process_queue_under(ELSEWHERE);
        assert!(failed(&cache, id));
    }
}
