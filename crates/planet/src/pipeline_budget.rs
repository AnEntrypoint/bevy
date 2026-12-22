use crate::planet_lod::origin::StreamHold;
use bevy::app::App;
use bevy::prelude::*;
use bevy::render::render_resource::{PipelineCache, PipelineQueuePolicy, ShaderKey};
use bevy::shader::ShaderDefVal;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};
use bevy::tasks::AsyncComputeTaskPool;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
struct HeldKeys(&'static str);

pub fn warm_after_hold(app: &mut App, keys: &'static str) {
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(HeldKeys(keys)).add_systems(ExtractSchedule, release_held_keys.run_if(resource_exists::<HeldKeys>));
    }
}

fn release_held_keys(mut commands: Commands, hold: Extract<Option<Res<StreamHold>>>, held: Res<HeldKeys>, mut cache: ResMut<PipelineCache>) {
    if hold.is_none() {
        cache.add_optional_prewarm(parse_shader_keys(held.0));
        commands.remove_resource::<HeldKeys>();
    }
}

#[derive(Resource)]
pub struct RecordShaderKeys;

pub struct PipelineBudgetPlugin {
    pub prewarm_keys: &'static str,
}

impl Plugin for PipelineBudgetPlugin {
    fn build(&self, app: &mut App) {
        let warmth = PipelineWarmth::default();
        app.init_resource::<AppReady>().insert_resource(warmth.clone());
        let render = app.get_sub_app_mut(RenderApp).expect("the render sub-app");
        render.insert_resource(PipelineQueuePolicy { open: false, budget: Some(CREATE_BUDGET), prepare_elsewhere: true });
        render.insert_resource(warmth).insert_resource(PrewarmKeys(self.prewarm_keys));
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

fn install_prewarm(mut cache: ResMut<PipelineCache>, keys: Res<PrewarmKeys>, play: Option<Res<PlayKeys>>, warmth: Res<PipelineWarmth>) {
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

fn prepare_shaders_between_frames(mut cache: ResMut<PipelineCache>, mut policy: ResMut<PipelineQueuePolicy>, warmth: Res<PipelineWarmth>, record: Option<Res<RecordShaderKeys>>, mut frames: Local<u32>, mut published_unlisted: Local<usize>, mut published_events: Local<usize>) {
    for job in cache.take_prewarm_jobs() {
        AsyncComputeTaskPool::get().spawn(crate::planet_lod::yield_slice::sliced(async move { job.run() })).detach();
    }
    if !policy.open && cache.prewarm_left() == 0 && warmth.installed.load(Ordering::Acquire) {
        policy.open = true;
    }
    if policy.open && policy.prepare_elsewhere {
        for preparation in cache.take_shader_preparations() {
            AsyncComputeTaskPool::get().spawn(crate::planet_lod::yield_slice::sliced(async move { preparation.run() })).detach();
        }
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
mod tests {
    use super::*;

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
