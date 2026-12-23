use crate::planet_lod::yield_slice::yield_slice;
use bevy::app::App;
use bevy::prelude::*;
use bevy::render::render_resource::{PipelineCache, PipelineMakers, PipelineQueuePolicy, ShaderKey, ShaderPreparation, ShaderWarm};
use bevy::shader::ShaderDefVal;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::tasks::AsyncComputeTaskPool;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

pub const CREATE_BUDGET: Duration = Duration::from_micros(7900);
pub const GAME_SHADER_KEYS: &str = concat!(include_str!("planet_shader_keys.txt"), "\n", include_str!("planet_play_shader_keys.txt"));
pub const READY_LIMIT_SECS: f32 = 15.0;
const SETTLED_FRAMES: usize = 3;

#[derive(Resource, Default)]
pub struct AppReady(pub bool);

#[derive(Resource, Clone, Default)]
pub struct PipelineWarmth {
    left: Arc<AtomicUsize>,
    installed: Arc<AtomicBool>,
    settled_frames: Arc<AtomicUsize>,
}

impl PipelineWarmth {
    pub fn warm(&self, elapsed_secs: f32) -> bool {
        elapsed_secs >= READY_LIMIT_SECS || (self.installed.load(Ordering::Acquire) && self.settled_frames.load(Ordering::Acquire) >= SETTLED_FRAMES)
    }

    pub fn left(&self) -> usize {
        self.left.load(Ordering::Acquire)
    }
}

#[derive(Resource)]
struct PrewarmKeys(&'static str);

#[derive(Resource, Default)]
struct PlayKeys(Vec<&'static str>);

pub fn warm_in_play(app: &mut App, keys: &'static str) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.world_mut().get_resource_or_insert_with(PlayKeys::default).0.push(keys);
    }
}

#[derive(Resource)]
struct Makers(PipelineMakers);

struct CompileLine<W, A> {
    wanted: Vec<(usize, W)>,
    ahead: VecDeque<A>,
    working: bool,
}

impl<W, A> Default for CompileLine<W, A> {
    fn default() -> Self {
        CompileLine { wanted: Vec::new(), ahead: VecDeque::new(), working: false }
    }
}

enum CompileJob<W, A> {
    Wanted(W),
    Ahead(A),
}

impl<W, A> CompileLine<W, A> {
    fn start(&mut self) -> bool {
        let starts = !self.working && !(self.wanted.is_empty() && self.ahead.is_empty());
        self.working |= starts;
        starts
    }

    fn next(&mut self) -> Option<CompileJob<W, A>> {
        let simplest = (0..self.wanted.len()).min_by_key(|&at| self.wanted[at].0);
        let job = simplest.map(|at| CompileJob::Wanted(self.wanted.remove(at).1)).or_else(|| self.ahead.pop_front().map(CompileJob::Ahead));
        self.working = job.is_some();
        job
    }
}

type SharedLine = Arc<Mutex<CompileLine<ShaderPreparation, ShaderWarm>>>;

fn held(line: &SharedLine) -> MutexGuard<'_, CompileLine<ShaderPreparation, ShaderWarm>> {
    line.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(target_arch = "wasm32")]
async fn compile(job: CompileJob<ShaderPreparation, ShaderWarm>) {
    match job {
        CompileJob::Wanted(job) => job.run_in_slices(yield_slice).await,
        CompileJob::Ahead(job) => job.run_in_slices(yield_slice).await,
    }
}

#[cfg(not(target_arch = "wasm32"))]
async fn compile(job: CompileJob<ShaderPreparation, ShaderWarm>) {
    match job {
        CompileJob::Wanted(job) => job.run(),
        CompileJob::Ahead(job) => job.run(),
    }
}

async fn work_off(line: SharedLine) {
    loop {
        yield_slice().await;
        let next = held(&line).next();
        match next {
            Some(job) => compile(job).await,
            None => return,
        }
    }
}

#[derive(Resource)]
pub struct RecordShaderKeys;

pub struct PipelineBudgetPlugin {
    pub prewarm_keys: &'static str,
    pub publish_misses: bool,
    pub makers: Option<PipelineMakers>,
}

#[derive(Resource)]
struct PublishMisses;

impl Plugin for PipelineBudgetPlugin {
    fn build(&self, app: &mut App) {
        let warmth = PipelineWarmth::default();
        app.init_resource::<AppReady>().insert_resource(warmth.clone());
        let render = app.get_sub_app_mut(RenderApp).expect("the render sub-app");
        render.insert_resource(PipelineQueuePolicy { open: self.prewarm_keys.is_empty(), budget: Some(CREATE_BUDGET), prepare_elsewhere: true });
        render.insert_resource(warmth).insert_resource(PrewarmKeys(self.prewarm_keys));
        if let Some(makers) = self.makers {
            render.insert_resource(Makers(makers));
        }
        if self.publish_misses {
            render.insert_resource(PublishMisses);
        }
        render.add_systems(RenderStartup, install_prewarm);
        render.add_systems(ExtractSchedule, open_when_ready);
        render.add_systems(Render, prepare_shaders_between_frames.in_set(RenderSystems::Prepare));
    }
}

pub fn parse_shader_keys(text: &str) -> Vec<ShaderKey> {
    text.lines()
        .filter_map(|line| {
            let (path, defs) = line.split_once('\t').unwrap_or((line, ""));
            if path.is_empty() {
                return None;
            }
            let defs = defs.split(';').filter(|def| !def.is_empty()).map(parse_def).collect::<Option<Vec<_>>>()?;
            Some((path.to_string(), defs))
        })
        .collect()
}

fn parse_def(def: &str) -> Option<ShaderDefVal> {
    let (kind, rest) = def.split_once(':')?;
    let (name, value) = rest.split_once('=')?;
    let name = std::borrow::Cow::Owned(name.to_string());
    match kind {
        "B" => Some(ShaderDefVal::Bool(name, value == "1")),
        "I" => value.parse().ok().map(|value| ShaderDefVal::Int(name, value)),
        "U" => value.parse().ok().map(|value| ShaderDefVal::UInt(name, value)),
        _ => None,
    }
}

pub fn format_shader_keys(keys: &[ShaderKey]) -> String {
    keys.iter()
        .map(|(path, defs)| {
            let defs: Vec<String> = defs
                .iter()
                .map(|def| match def {
                    ShaderDefVal::Bool(name, value) => format!("B:{name}={}", u8::from(*value)),
                    ShaderDefVal::Int(name, value) => format!("I:{name}={value}"),
                    ShaderDefVal::UInt(name, value) => format!("U:{name}={value}"),
                })
                .collect();
            format!("{path}\t{}\n", defs.join(";"))
        })
        .collect()
}

fn install_prewarm(mut cache: ResMut<PipelineCache>, keys: Res<PrewarmKeys>, play: Option<Res<PlayKeys>>, makers: Option<Res<Makers>>, warmth: Res<PipelineWarmth>) {
    if let Some(makers) = makers {
        cache.make_pipelines_with(makers.0);
    }
    cache.set_prewarm(parse_shader_keys(keys.0));
    for keys in play.iter().flat_map(|play| play.0.iter()) {
        cache.add_optional_prewarm(parse_shader_keys(keys));
    }
    warmth.installed.store(true, Ordering::Release);
}

fn open_when_ready(ready: Extract<Res<AppReady>>, mut policy: ResMut<PipelineQueuePolicy>) {
    if ready.0 {
        policy.open = true;
    }
}

fn prepare_shaders_between_frames(mut cache: ResMut<PipelineCache>, mut policy: ResMut<PipelineQueuePolicy>, warmth: Res<PipelineWarmth>, record: Option<Res<RecordShaderKeys>>, misses: Option<Res<PublishMisses>>, line: Local<SharedLine>, mut frames: Local<u32>, mut published_unlisted: Local<usize>, mut published_events: Local<usize>) {
    held(&line).ahead.extend(cache.take_prewarm_jobs());
    if !policy.open && cache.prewarm_left() == 0 && warmth.installed.load(Ordering::Acquire) {
        policy.open = true;
    }
    if policy.open && policy.prepare_elsewhere {
        held(&line).wanted.extend(cache.take_shader_preparations().into_iter().map(|job| (job.most_defs(), job)));
    }
    if held(&line).start() {
        AsyncComputeTaskPool::get().spawn(work_off(line.clone())).detach();
    }
    let left = cache.prewarm_left() + cache.pending_count();
    warmth.left.store(left, Ordering::Release);
    if left == 0 && policy.open {
        warmth.settled_frames.fetch_add(1, Ordering::AcqRel);
    } else {
        warmth.settled_frames.store(0, Ordering::Release);
    }
    *frames = frames.wrapping_add(1);
    if *frames % 60 == 0 {
        if record.is_some() {
            publish_shader_keys("__shaderKeys", &format_shader_keys(&cache.compiled_shader_keys()));
        }
        if misses.is_none() {
            return;
        }
        let unlisted = cache.unlisted_shader_keys();
        if unlisted.len() != *published_unlisted {
            *published_unlisted = unlisted.len();
            publish_shader_keys("__unlistedShaderKeys", &format_shader_keys(&unlisted));
        }
        let events = PipelineCache::shader_cache_events();
        if events.len() != *published_events {
            *published_events = events.len();
            publish_shader_keys("__shaderCacheEvents", &events.join("\n"));
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn publish_shader_keys(name: &str, keys: &str) {
    let _ = js_sys::Reflect::set(&js_sys::global(), &wasm_bindgen::JsValue::from_str(name), &wasm_bindgen::JsValue::from_str(keys));
}

#[cfg(not(target_arch = "wasm32"))]
fn publish_shader_keys(_name: &str, _keys: &str) {}

#[cfg(test)]
mod sliced_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::uuid::Uuid;
    use bevy::render::render_resource::{SlicedShaderCache, may_create};
    use bevy::shader::{ShaderCache, ShaderCacheError, ShaderCacheSource, ValidateShader};
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    fn text(_: &(), source: ShaderCacheSource, _: &ValidateShader) -> Result<String, ShaderCacheError> {
        match source {
            ShaderCacheSource::Wgsl(text) => Ok(text),
            ShaderCacheSource::SpirV(_) => panic!("the shaders are text"),
        }
    }

    fn shader_files(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().map(|entry| entry.unwrap().path()) {
            if entry.is_dir() {
                shader_files(&entry, found);
            } else if entry.extension().is_some_and(|extension| extension == "wesl") {
                found.push(entry);
            }
        }
    }

    fn lines(text: &str) -> Vec<&str> {
        let mut lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
        lines.sort_unstable();
        lines
    }

    #[test]
    fn every_listed_engine_shader_composes_to_the_text_of_the_plain_cache() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut sliced = SlicedShaderCache::new((), text as fn(&(), ShaderCacheSource, &ValidateShader) -> Result<String, ShaderCacheError>);
        let mut plain = ShaderCache::new((), text);
        let mut ids = HashMap::new();
        let mut add = |path: String, source: String| {
            let id = AssetId::Uuid { uuid: Uuid::from_u128(1 + ids.len() as u128) };
            let shader = Shader::from_wesl(source, path.clone());
            sliced.set_shader(id, shader.clone());
            plain.set_shader(id, shader);
            ids.insert(path, id);
        };
        for name in ["bevy_pbr", "bevy_render", "bevy_core_pipeline"] {
            let sources = root.join("vendor").join(name).join("src");
            let mut files = Vec::new();
            shader_files(&sources, &mut files);
            for file in files {
                add(format!("embedded://{name}/{}", file.strip_prefix(&sources).unwrap().to_string_lossy()), std::fs::read_to_string(&file).unwrap());
            }
        }
        let ground = "shaders/game/ground.wesl";
        add(ground.into(), std::fs::read_to_string(root.join("assets").join(ground)).unwrap());
        let globals: Vec<ShaderDefVal> = [("MAX_DIRECTIONAL_LIGHTS", 10), ("MAX_CASCADES_PER_LIGHT", 4), ("MAX_RECT_LIGHTS", 8), ("AVAILABLE_STORAGE_BUFFER_BINDINGS", 8)].map(|(name, count)| ShaderDefVal::UInt(name.into(), count)).into_iter().chain(["AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_3", "AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_6"].map(ShaderDefVal::from)).collect();
        let game = ["shader_keys.txt", "shader_keys_bare.txt"].map(|name| std::fs::read_to_string(root.join("wasm-game/src").join(name)).unwrap()).join("\n");
        let mut compared = 0;
        for (path, defs) in parse_shader_keys(&[GAME_SHADER_KEYS, &game].join("\n")) {
            let Some(&id) = ids.get(&path) else { continue };
            let defs = [defs, globals.clone()].concat();
            let made = sliced.get(0, id, &defs).unwrap_or_else(|error| panic!("{path}: {error}"));
            let wanted = plain.get(0, id, &defs).unwrap_or_else(|error| panic!("{path}: {error}"));
            assert_eq!(lines(&made), lines(&wanted), "{path}");
            naga::front::wgsl::parse_str(&made).unwrap_or_else(|error| panic!("{path}: {}", error.emit_to_string(&made)));
            compared += 1;
        }
        assert!(compared > 20, "only {compared} listed shaders were compared");
    }

    #[test]
    fn one_slow_pipeline_does_not_keep_every_later_one_from_being_made() {
        let slow_ms = 4.0 * CREATE_BUDGET.as_secs_f64() * 1000.0;
        assert!(may_create(Some(CREATE_BUDGET), Duration::ZERO, slow_ms, false), "a frame that has made nothing must make one");
        assert!(!may_create(Some(CREATE_BUDGET), Duration::ZERO, slow_ms, true), "a second one this slow waits for the next frame");
        assert!(!may_create(Some(CREATE_BUDGET), 2 * CREATE_BUDGET, 0.0, false), "a frame whose budget is spent makes none");
        assert!(may_create(None, 2 * CREATE_BUDGET, slow_ms, true));
    }

    #[test]
    fn a_shader_a_pipeline_waits_for_goes_before_the_ones_warmed_ahead() {
        let mut line = CompileLine::<u8, u8>::default();
        assert!(!line.start(), "an empty line needs no worker");
        line.ahead.extend([1, 2]);
        assert!(line.start());
        assert!(!line.start(), "one worker is enough");
        assert!(matches!(line.next(), Some(CompileJob::Ahead(1))));
        line.wanted.push((13, 7));
        line.wanted.push((1, 9));
        line.wanted.push((1, 8));
        let wanted: Vec<u8> = (0..3).map(|_| match line.next() { Some(CompileJob::Wanted(job)) => job, _ => panic!("a wanted shader waits") }).collect();
        assert_eq!(wanted, [9, 8, 7], "the interface has few definitions and is drawn before the models");
        assert!(matches!(line.next(), Some(CompileJob::Ahead(2))));
        assert!(line.next().is_none());
        line.ahead.push_back(3);
        assert!(line.start(), "a finished worker must be followed by another");
    }

    #[test]
    fn shader_keys_survive_the_text_list() {
        let keys: Vec<ShaderKey> = vec![
            ("embedded://bevy_pbr/render/pbr.wesl".into(), vec![ShaderDefVal::Bool("VERTEX_UVS".into(), true), ShaderDefVal::Bool("FOG".into(), false), ShaderDefVal::Int("MAX_LIGHTS".into(), -3), ShaderDefVal::UInt("SAMPLES".into(), 4)]),
            ("shaders/planet/sky.wgsl".into(), Vec::new()),
        ];
        assert_eq!(parse_shader_keys(&format_shader_keys(&keys)), keys);
        assert!(parse_shader_keys("\n").is_empty());
    }
}
