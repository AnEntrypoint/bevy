use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::window::{PrimaryWindow, WindowPlugin, WindowResolution};
use bevy::winit::WinitPlugin;
use jayzee_engine::bots::Bots;

use super::seam::{Engine, Order, UnitView};

const SETTLING_FRAMES: usize = 6;

fn plugins_without_a_screen() -> PluginGroupBuilder {
    let render = RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { backends: None, ..default() })), ..default() };
    let window = WindowPlugin { primary_window: Some(Window { resolution: WindowResolution::new(1280, 720), ..default() }), ..default() };
    DefaultPlugins.build().disable::<bevy::log::LogPlugin>().disable::<bevy::audio::AudioPlugin>().disable::<WinitPlugin>().set(render).set(window)
}

pub struct StillEngine;

impl Engine for StillEngine {
    fn tick(&mut self, _: &[Order]) -> Result<(), String> {
        Ok(())
    }
    fn tick_number(&self) -> u32 {
        0
    }
    fn hash(&self) -> u64 {
        0
    }
    fn owner_of(&self, _: u32) -> Option<u8> {
        None
    }
    fn view(&self, _: u8) -> Vec<UnitView> {
        Vec::new()
    }
    fn units_of(&self, _: u8) -> Vec<u32> {
        Vec::new()
    }
    fn bot_orders(&mut self, _: &mut Bots, _: u32) -> Vec<Order> {
        Vec::new()
    }
}

pub fn ui_app() -> App {
    ui_app_with(|_| ())
}

pub fn ui_app_with(more: impl FnOnce(&mut App)) -> App {
    let mut app = App::new();
    app.add_plugins(plugins_without_a_screen());
    more(&mut app);
    app.finish();
    app.cleanup();
    app.world_mut().spawn(Camera2d);
    app
}

pub fn set_scale(app: &mut App, scale: f32) {
    let mut windows = app.world_mut().query_filtered::<&mut Window, With<PrimaryWindow>>();
    let mut window = windows.single_mut(app.world_mut()).expect("one window");
    window.resolution.set_scale_factor_override(Some(scale));
}

pub fn settle(app: &mut App) {
    for _ in 0..SETTLING_FRAMES {
        app.update();
    }
}

pub fn drawn_rect(world: &World, node: Entity) -> Rect {
    let laid = world.get::<ComputedNode>(node).expect("the node is laid out");
    let middle = world.get::<UiGlobalTransform>(node).expect("the node is placed").translation;
    let scale = laid.inverse_scale_factor();
    Rect::from_center_size(middle * scale, laid.size() * scale)
}
