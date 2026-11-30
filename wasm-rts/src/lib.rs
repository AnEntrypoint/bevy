mod glb;
mod rts_scene;

use bevy::asset::{AssetMetaCheck, AssetPlugin};
use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{Backends, RenderCreation, WgpuSettings};
use bevy::window::{Window, WindowPlugin, WindowResolution};
use wasm_bindgen::prelude::*;

fn query_value(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(name)
}

#[wasm_bindgen]
pub fn start() {
    let Some(request) = rts_scene::request() else {
        web_sys::console::error_1(&"rts: the tick parameter is missing".into());
        return;
    };
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(AssetPlugin {
                meta_check: AssetMetaCheck::Never,
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "bevy-jayzee RTS WebGL2".to_string(),
                    canvas: Some("#bevy-canvas".to_string()),
                    fit_canvas_to_parent: false,
                    resolution: WindowResolution::new(1280, 720).with_scale_factor_override(2.0),
                    ..default()
                }),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: Some(Backends::GL),
                    ..default()
                })),
                ..default()
            }),
    );
    app.add_plugins(glb::GlbPlugin);
    rts_scene::add(&mut app, request);
    app.run();
}
