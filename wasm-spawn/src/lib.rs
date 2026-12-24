#![cfg(target_arch = "wasm32")]

use bevy::asset::{AssetMetaCheck, AssetPlugin};
use bevy::prelude::*;
use bevy::render::error_handler::{ErrorType, RenderError, RenderErrorHandler, RenderErrorPolicy};
use bevy::render::renderer::{RenderDevice, RenderGraph, RenderGraphSystems, RenderQueue};
use bevy::render::view::{ExtractedWindow, prepare_windows};
use bevy::render::{Render, RenderApp};
use bevy::winit::WinitSettings;
use jayzee_spawn as _;
use wasm_bindgen::prelude::wasm_bindgen;

mod drawer;

struct GlassPlugin;

impl Plugin for GlassPlugin {
    fn build(&self, app: &mut App) {
        let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
        render.add_systems(Render, keep_the_glass.before(prepare_windows)).add_systems(RenderGraph, show.in_set(RenderGraphSystems::Finish));
    }

    fn finish(&self, app: &mut App) {
        let Some(render) = app.get_sub_app(RenderApp) else { return };
        let world = render.world();
        drawer::begin(world.resource::<RenderDevice>().wgpu_device().clone(), (**world.resource::<RenderQueue>()).clone());
    }
}

fn goes_on(error: &RenderError, _: &mut World, _: &mut World) -> RenderErrorPolicy {
    if matches!(error.ty, ErrorType::DeviceLost) { RenderErrorPolicy::StopRendering } else { RenderErrorPolicy::Ignore }
}

fn keep_the_glass(mut windows: Query<&mut ExtractedWindow>) {
    for mut window in &mut windows {
        window.needs_initial_present = drawer::has_picture();
    }
}

fn show(windows: Query<&ExtractedWindow>) {
    for window in &windows {
        if let Some(surface) = &window.swap_chain_texture {
            drawer::show(&surface.texture);
        }
    }
}

#[wasm_bindgen]
pub fn draw_boot(canvas: String) {
    App::new()
        .add_plugins(
            DefaultPlugins.set(AssetPlugin { meta_check: AssetMetaCheck::Never, ..default() }).set(WindowPlugin {
                primary_window: Some(Window { canvas: Some(canvas), fit_canvas_to_parent: true, prevent_default_event_handling: false, ..default() }),
                ..default()
            }),
        )
        .insert_resource(RenderErrorHandler(goes_on))
        .insert_resource(WinitSettings::continuous())
        .add_plugins(GlassPlugin)
        .run();
}
