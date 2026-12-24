use std::sync::atomic::{AtomicBool, Ordering};

use bevy::prelude::*;
use bevy::render::view::window::RENDER_HIDDEN;
use bevy_jayzee::shell::catch_up::{words, PictureRests};
use wasm_bindgen::prelude::*;

static PAGE_HIDDEN: AtomicBool = AtomicBool::new(false);
static PICTURE_RESTS: AtomicBool = AtomicBool::new(false);

fn hide_or_show() {
    RENDER_HIDDEN.store(PAGE_HIDDEN.load(Ordering::Relaxed) || PICTURE_RESTS.load(Ordering::Relaxed), Ordering::Relaxed);
}

#[wasm_bindgen]
pub fn catching_up() -> String {
    words()
}

#[wasm_bindgen]
pub fn set_render_hidden(hidden: bool) {
    PAGE_HIDDEN.store(hidden, Ordering::Relaxed);
    hide_or_show();
}

pub fn rest_picture(picture: Res<PictureRests>) {
    if picture.is_changed() {
        PICTURE_RESTS.store(picture.0, Ordering::Relaxed);
        hide_or_show();
    }
}
