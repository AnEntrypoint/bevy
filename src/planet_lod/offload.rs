use super::patch::{PatchRow, build_patch_sliced, decode_patch, encode_patch};
use super::quadtree::{NodeKey, QuadtreeConfig};
use super::yield_slice::set_immediate;
use crate::height::Planet;
use crate::planet_water::leaves::{LATTICE_POINTS, land_heights as lattice_heights};
use bevy::math::DVec3;
use crate::height::climate::HpfFaces;
use crate::planet_veg::gpu::buffers::VegKind;
use crate::planet_veg::stream::{PlacedChunk, VegSource, decode_placed, encode_placed, place_chunk as place_chunk_local};
use std::cell::RefCell;
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use wasm_bindgen::{JsCast, JsValue};

const POLL_LIMIT: usize = 1 << 20;

fn pool() -> Option<JsValue> {
    let window = web_sys::window()?;
    let pool = js_sys::Reflect::get(&window, &JsValue::from_str("__pumpWorkers")).ok()?;
    let ready = js_sys::Reflect::get(&pool, &JsValue::from_str("ready")).ok()?.as_bool()?;
    ready.then_some(pool)
}

pub fn available() -> bool {
    pool().is_some()
}

async fn run_job(method: &str, args: &js_sys::Array) -> Option<Vec<u8>> {
    let pool = pool()?;
    let run: js_sys::Function = js_sys::Reflect::get(&pool, &JsValue::from_str(method)).ok()?.dyn_into().ok()?;
    let promise: js_sys::Promise = run.apply(&pool, args).ok()?.dyn_into().ok()?;
    let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    Some(js_sys::Uint8Array::new(&value).to_vec())
}

pub async fn build_patch(key: NodeKey) -> Option<PatchRow> {
    let args = js_sys::Array::of4(&JsValue::from(key.face), &JsValue::from(key.level), &JsValue::from(key.x), &JsValue::from(key.y));
    decode_patch(&run_job("buildPatch", &args).await?)
}

pub async fn land_heights(keys: &[NodeKey]) -> Option<Vec<[f64; LATTICE_POINTS]>> {
    if keys.is_empty() {
        return Some(Vec::new());
    }
    let words: Vec<u32> = keys.iter().flat_map(|key| [u32::from(key.face), u32::from(key.level), key.x, key.y]).collect();
    let args = js_sys::Array::of1(&js_sys::Uint32Array::from(words.as_slice()).into());
    let bytes = run_job("landHeights", &args).await?;
    (bytes.len() == keys.len() * LATTICE_POINTS * 8).then(|| bytes.chunks_exact(LATTICE_POINTS * 8).map(|chunk| std::array::from_fn(|point| f64::from_le_bytes(chunk[point * 8..point * 8 + 8].try_into().expect("an eight-byte height")))).collect())
}

pub async fn place_chunk(kind: VegKind, key: u64) -> Option<PlacedChunk> {
    let args = js_sys::Array::of3(&JsValue::from(kind.index() as u32), &JsValue::from((key >> 32) as u32), &JsValue::from(key as u32));
    decode_placed(&run_job("placeChunk", &args).await?)
}

struct WorkerState {
    planet: Arc<Planet>,
    climate: Arc<HpfFaces>,
    config: QuadtreeConfig,
    vegetation: VegSource,
}

thread_local! {
    static WORKER: RefCell<Option<WorkerState>> = const { RefCell::new(None) };
}

fn run_now<F: Future>(work: F) -> F::Output {
    let mut work = std::pin::pin!(work);
    let mut context = Context::from_waker(Waker::noop());
    for _ in 0..POLL_LIMIT {
        if let Poll::Ready(value) = work.as_mut().poll(&mut context) {
            return value;
        }
    }
    panic!("a worker job stayed pending after {POLL_LIMIT} polls");
}

pub fn worker_configure() {
    set_immediate(true);
    let globe = crate::globe::GlobeWorld::default();
    let plugin = globe.lod_plugin();
    let vegetation = globe.veg_stream_plugin().source;
    let climate = Arc::new(run_now(super::stream::climate_for(plugin.seed)));
    WORKER.with_borrow_mut(|state| *state = Some(WorkerState { planet: plugin.planet, climate, config: plugin.config, vegetation }));
}

pub fn worker_build_patch(face: u8, level: u8, x: u32, y: u32) -> Vec<u8> {
    WORKER.with_borrow(|state| {
        let state = state.as_ref().expect("worker_configure runs before worker_build_patch");
        encode_patch(&run_now(build_patch_sliced(&state.planet, &state.climate, &state.config, NodeKey { face, level, x, y })))
    })
}

pub fn worker_place_chunk(kind: u32, key_high: u32, key_low: u32) -> Vec<u8> {
    WORKER.with_borrow(|state| {
        let state = state.as_ref().expect("worker_configure runs before worker_place_chunk");
        let kind = VegKind::ALL[kind as usize];
        encode_placed(&run_now(place_chunk_local(&state.vegetation, kind, (u64::from(key_high) << 32) | u64::from(key_low))))
    })
}

pub fn worker_land_heights(words: Vec<u32>) -> Vec<u8> {
    WORKER.with_borrow(|state| {
        let state = state.as_ref().expect("worker_configure runs before worker_land_heights");
        let radius = state.config.radius;
        let height = |dir: DVec3| state.planet.height(dir.to_array(), radius);
        words
            .chunks_exact(4)
            .flat_map(|word| lattice_heights(NodeKey { face: word[0] as u8, level: word[1] as u8, x: word[2], y: word[3] }, &height))
            .flat_map(f64::to_le_bytes)
            .collect()
    })
}
