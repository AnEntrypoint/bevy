use jayzee_planet::map_place;
use jayzee_planet::planet_lod::offload;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn worker_configure(_seed: Option<u32>) {
    offload::worker_configure_globe(&map_place::globe());
}

#[wasm_bindgen]
pub fn worker_queue(words: Vec<u32>) {
    offload::worker_queue(&words);
}

#[wasm_bindgen]
pub fn worker_run_next() -> bool {
    offload::worker_run_next()
}

#[wasm_bindgen]
pub fn worker_take_results() -> Vec<u8> {
    offload::worker_take_results()
}

#[wasm_bindgen]
pub fn worker_ready(index: usize) {
    offload::worker_ready(index);
}

#[wasm_bindgen]
pub fn worker_lost(index: usize) {
    offload::worker_lost(index);
}

#[wasm_bindgen]
pub fn take_worker_jobs(index: usize) -> Vec<u32> {
    offload::take_worker_jobs(index)
}

#[wasm_bindgen]
pub fn accept_worker_results(packed: &[u8]) {
    offload::accept_worker_results(packed);
}

#[wasm_bindgen]
pub fn lease_worker(weight: u32) -> Option<usize> {
    offload::lease_worker(weight)
}

#[wasm_bindgen]
pub fn release_worker(index: usize, weight: u32) {
    offload::release_worker(index, weight);
}

#[wasm_bindgen]
pub fn worker_job_counts() -> Vec<u32> {
    offload::worker_job_counts()
}

#[wasm_bindgen]
pub fn worker_set_climate(res: u32, bytes: Vec<u8>) {
    offload::worker_set_climate(res, bytes);
}

#[wasm_bindgen]
pub fn worker_terrain_layers(assets: Vec<u8>) -> Vec<u8> {
    offload::worker_terrain_layers(assets)
}

#[wasm_bindgen]
pub fn worker_climate_face(seed: i32, face: u32, res: u32, max_level: u32) -> Vec<u8> {
    offload::worker_climate_face(seed, face, res, max_level)
}
