use wasm_bindgen::prelude::wasm_bindgen;

use crate::memory::with;

#[wasm_bindgen]
pub fn memory_begin(words: u32) {
    with(|memory| memory.begin(words));
}

#[wasm_bindgen]
pub fn memory_grow(words: u32) {
    with(|memory| memory.grow(words));
}

#[wasm_bindgen]
pub fn memory_define(words: &[u32], names: &str) -> bool {
    with(|memory| memory.define(words, names))
}

#[wasm_bindgen]
pub fn memory_arena() -> u32 {
    with(|memory| memory.arena_at() as u32)
}

#[wasm_bindgen]
pub fn memory_words() -> u32 {
    with(|memory| memory.arena_words())
}

#[wasm_bindgen]
pub fn memory_dirty() -> u32 {
    with(|memory| memory.dirty_at() as u32)
}

#[wasm_bindgen]
pub fn memory_side() -> u32 {
    with(|memory| memory.side_at() as u32)
}

#[wasm_bindgen]
pub fn memory_find(shape: u32, with_names: u32, without_names: u32) -> u32 {
    with(|memory| memory.find_asked(shape, with_names, without_names))
}

#[wasm_bindgen]
pub fn memory_tell() -> u32 {
    with(|memory| memory.tell())
}
