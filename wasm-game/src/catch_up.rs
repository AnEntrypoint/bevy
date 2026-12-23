use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn catching_up() -> String {
    bevy_jayzee::shell::catch_up::words()
}
