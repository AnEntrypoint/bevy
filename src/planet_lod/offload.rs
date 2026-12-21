use super::patch::{PatchRow, build_patch_sliced, decode_patch, encode_patch};
use super::quadtree::{NodeKey, QuadtreeConfig};
use super::yield_slice::set_immediate;
use crate::height::Planet;
use crate::planet_water::leaves::{LATTICE_POINTS, land_heights as lattice_heights};
use bevy::math::DVec3;
use crate::height::climate::{HpfFaces, bake_face_sliced, face_from_bytes, face_to_bytes};
use crate::planet_veg::gpu::buffers::VegKind;
use crate::planet_veg::stream::{PlacedChunk, VegSource, decode_placed, encode_placed, place_chunk as place_chunk_local};
use std::cell::RefCell;
use std::future::Future;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use wasm_bindgen::{JsCast, JsValue};

const POLL_LIMIT: usize = 1 << 20;

thread_local! {
    static READY_POOL: RefCell<Option<JsValue>> = const { RefCell::new(None) };
    static KEYS: RefCell<Vec<(&'static str, JsValue)>> = const { RefCell::new(Vec::new()) };
}

fn key(name: &'static str) -> JsValue {
    KEYS.with_borrow_mut(|keys| {
        if let Some((_, value)) = keys.iter().find(|(cached, _)| core::ptr::eq(*cached, name) || *cached == name) {
            return value.clone();
        }
        let value = JsValue::from_str(name);
        keys.push((name, value.clone()));
        value
    })
}

fn pool() -> Option<JsValue> {
    if let Some(pool) = READY_POOL.with_borrow(Clone::clone) {
        return Some(pool);
    }
    let window = web_sys::window()?;
    let pool = js_sys::Reflect::get(&window, &key("__pumpWorkers")).ok()?;
    let ready = js_sys::Reflect::get(&pool, &key("ready")).ok()?.as_bool()?;
    if ready {
        READY_POOL.with_borrow_mut(|cached| *cached = Some(pool.clone()));
    }
    ready.then_some(pool)
}

pub fn available() -> bool {
    pool().is_some()
}

fn call_pool(pool: &JsValue, method: &'static str, args: &js_sys::Array) -> Option<JsValue> {
    let run: js_sys::Function = js_sys::Reflect::get(pool, &key(method)).ok()?.dyn_into().ok()?;
    run.apply(pool, args).ok()
}

fn start_job(pool: &JsValue, method: &'static str, args: &js_sys::Array) -> Option<wasm_bindgen_futures::JsFuture> {
    let promise: js_sys::Promise = call_pool(pool, method, args)?.dyn_into().ok()?;
    Some(wasm_bindgen_futures::JsFuture::from(promise))
}

fn release(bytes: &js_sys::Uint8Array) {
    let buffer = bytes.buffer();
    if let Some(transfer) = js_sys::Reflect::get(&buffer, &key("transfer")).ok().and_then(|transfer| transfer.dyn_into::<js_sys::Function>().ok()) {
        let _ = transfer.call1(&buffer, &JsValue::from(0));
    }
}

fn taken(value: JsValue) -> Option<Vec<u8>> {
    let bytes: js_sys::Uint8Array = value.dyn_into().ok()?;
    let copied = bytes.to_vec();
    release(&bytes);
    Some(copied)
}

async fn run_job(method: &'static str, args: &js_sys::Array) -> Option<Vec<u8>> {
    taken(start_job(&pool()?, method, args)?.await.ok()?)
}

async fn ready_pool() -> Option<JsValue> {
    let window = web_sys::window()?;
    let pool = js_sys::Reflect::get(&window, &key("__pumpWorkers")).ok().filter(|pool| pool.is_object())?;
    let ready: js_sys::Promise = js_sys::Reflect::get(&pool, &key("whenReady")).ok()?.dyn_into().ok()?;
    wasm_bindgen_futures::JsFuture::from(ready).await.ok()?;
    Some(pool)
}

pub async fn bake_climate(seed: i32, res: usize, max_level: u32) -> Option<HpfFaces> {
    let pool = ready_pool().await?;
    let jobs: Vec<_> = (0..6u32)
        .map(|face| start_job(&pool, "climateFace", &js_sys::Array::of4(&JsValue::from(seed), &JsValue::from(face), &JsValue::from(res as u32), &JsValue::from(max_level))))
        .collect::<Option<_>>()?;
    let mut faces = Vec::with_capacity(jobs.len());
    for job in jobs {
        faces.push(face_from_bytes(&taken(job.await.ok()?)?));
    }
    let climate = HpfFaces::from_faces(res, faces)?;
    let bytes = js_sys::Uint8Array::from(climate.to_bytes().as_slice());
    call_pool(&pool, "setClimate", &js_sys::Array::of2(&JsValue::from(res as u32), &bytes.into()))?;
    Some(climate)
}

const COPY_SLICE_BYTES: u32 = 1 << 20;

pub static COLLIDER_OFFLOAD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

async fn copy_sliced(bytes: &js_sys::Uint8Array, start: u32, end: u32) -> Vec<u8> {
    let mut copied = Vec::with_capacity((end - start) as usize);
    let mut at = start;
    while at < end {
        let next = end.min(at + COPY_SLICE_BYTES);
        let filled = copied.len();
        copied.resize(filled + (next - at) as usize, 0);
        bytes.subarray(at, next).copy_to(&mut copied[filled..]);
        at = next;
        super::yield_slice::yield_slice().await;
    }
    copied
}

pub async fn terrain_layers() -> Option<crate::planet_material::layers::LayerArrays> {
    use crate::planet_material::layers::{LAYER_ARRAYS_BYTES, LayerArrays, array_bytes};
    let pool = ready_pool().await?;
    let bytes: js_sys::Uint8Array = start_job(&pool, "terrainLayers", &js_sys::Array::new())?.await.ok()?.dyn_into().ok()?;
    if bytes.length() as usize != LAYER_ARRAYS_BYTES {
        return None;
    }
    let half = array_bytes() as u32;
    let albedo = copy_sliced(&bytes, 0, half).await;
    let normals = copy_sliced(&bytes, half, 2 * half).await;
    let means = bytes.subarray(2 * half, bytes.length()).to_vec();
    release(&bytes);
    LayerArrays::from_parts(albedo, normals, &means)
}

pub async fn collider_field(lattice: &super::collider::Lattice, body: bevy::math::Vec3) -> Option<super::collider::Field> {
    if !COLLIDER_OFFLOAD.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let args = js_sys::Array::new();
    for value in [f64::from(body.x), f64::from(body.y), f64::from(body.z), lattice.n as f64, lattice.spacing, lattice.extent] {
        args.push(&JsValue::from(value));
    }
    super::collider::decode_field(&run_job("colliderField", &args).await?)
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
    globe_centre: bevy::math::Vec3,
    globe_radius: f64,
    relief_scale: Option<f64>,
    planet: Arc<Planet>,
    climate: Option<Arc<HpfFaces>>,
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

pub fn worker_configure(seed: Option<u32>) {
    set_immediate(true);
    let globe = crate::globe::GlobeWorld::seeded(seed.map(u64::from));
    let plugin = globe.lod_plugin();
    let vegetation = globe.veg_stream_plugin().source;
    let climate = super::stream::shipped_climate(plugin.seed).map(Arc::new);
    let (globe_centre, globe_radius, relief_scale) = (globe.center, f64::from(globe.radius), globe.relief_scale);
    WORKER.with_borrow_mut(|state| *state = Some(WorkerState { globe_centre, globe_radius, relief_scale, planet: plugin.planet, climate, config: plugin.config, vegetation }));
}

pub fn worker_set_climate(res: u32, bytes: Vec<u8>) {
    let climate = HpfFaces::from_bytes(res as usize, &bytes).map(Arc::new);
    WORKER.with_borrow_mut(|state| {
        if let (Some(state), Some(climate)) = (state.as_mut(), climate) {
            state.climate = Some(climate);
        }
    });
}

pub fn worker_climate_face(seed: i32, face: u32, res: u32, max_level: u32) -> Vec<u8> {
    face_to_bytes(&run_now(bake_face_sliced(i64::from(seed), face as usize, res as usize, max_level)))
}

pub fn worker_terrain_layers() -> Vec<u8> {
    run_now(async {
        let layers = crate::planet_material::terrain::decoded_layers().await.ok()?;
        Some(crate::planet_material::layers::layer_bytes_sliced(&layers).await)
    })
    .unwrap_or_default()
}

pub fn worker_collider_field(x: f64, y: f64, z: f64, n: u32, spacing: f64, extent: f64) -> Vec<u8> {
    WORKER.with_borrow(|state| {
        let state = state.as_ref().expect("worker_configure runs before worker_collider_field");
        let body = bevy::math::Vec3::new(x as f32, y as f32, z as f32);
        let lattice = super::collider::Lattice { n: n as usize, spacing, extent };
        let chart = crate::globe::chart_at(&state.planet, state.globe_centre, state.globe_radius, state.relief_scale, body);
        super::collider::encode_field(&super::collider::sample_field(&lattice, chart.body, chart.height.as_ref()))
    })
}

pub fn worker_build_patch(face: u8, level: u8, x: u32, y: u32) -> Vec<u8> {
    WORKER.with_borrow(|state| {
        let state = state.as_ref().expect("worker_configure runs before worker_build_patch");
        let Some(climate) = state.climate.as_ref() else { return Vec::new() };
        encode_patch(&run_now(build_patch_sliced(&state.planet, climate, &state.config, NodeKey { face, level, x, y })))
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
