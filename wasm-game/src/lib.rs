use bevy::asset::{AssetMetaCheck, AssetPlugin};
use bevy::prelude::*;
use bevy::window::{Window, WindowPlugin, WindowResolution};
use bevy_jayzee::engine::adapter::load_native;
use bevy_jayzee::net::transport::{Loopback, Net};
use bevy_jayzee::shell::hud::{FillButton, HudPlugin, HudText, RemoveBotButton, StartButton};
use bevy_jayzee::shell::lobby::Lobby;
use bevy_jayzee::shell::plugin::ShellPlugin;
use bevy_jayzee::shell::seam::EngineHandle;
use wasm_bindgen::prelude::*;

const IMAGE: &[u8] = include_bytes!("../../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../../testdata/duel-routes/attr_rules.txt");
const MAX_UNITS: usize = 1024;

fn spawn_camera(mut commands: Commands) {
    commands.spawn(Camera2d);
}

fn publish_status(
    buttons: Query<(), Or<(With<FillButton>, With<StartButton>, With<RemoveBotButton>)>>,
    cameras: Query<(), With<Camera>>,
    texts: Query<&Text, With<HudText>>,
    labels: Query<&Text>,
) {
    let Some(body) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.body()) else { return };
    let dataset = body.dataset();
    let _ = dataset.set("uiButtons", &buttons.iter().count().to_string());
    let _ = dataset.set("cameras", &cameras.iter().count().to_string());
    let hud: Vec<String> = texts.iter().map(|t| t.0.clone()).collect();
    let _ = dataset.set("hudText", &hud.join("|"));
    let all: Vec<String> = labels.iter().map(|t| t.0.clone()).collect();
    let _ = dataset.set("labels", &all.join("|"));
}

#[wasm_bindgen]
pub fn start() -> Result<(), JsValue> {
    let engine = load_native(IMAGE, RULES, MAX_UNITS).map_err(|e| JsValue::from_str(&e))?;
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin { meta_check: AssetMetaCheck::Never, ..default() })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "bevy-jayzee".to_string(),
                        canvas: Some("#bevy-canvas".to_string()),
                        fit_canvas_to_parent: true,
                        resolution: WindowResolution::new(1280, 720),
                        ..default()
                    }),
                    ..default()
                }),
        )
        .insert_resource(EngineHandle(Box::new(engine)))
        .insert_resource(Net(Box::new(Loopback::default())))
        .insert_resource(Lobby::new(true))
        .add_plugins((ShellPlugin, HudPlugin))
        .add_systems(Startup, spawn_camera)
        .add_systems(Update, publish_status)
        .run();
    Ok(())
}
