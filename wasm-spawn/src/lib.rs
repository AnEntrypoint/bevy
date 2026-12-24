#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;

use bevy::app::{App, AppExit, Plugin, PluginsState, SubApp, TaskPoolPlugin};
use bevy::diagnostic::{FrameCount, FrameCountPlugin};
use bevy::ecs::schedule::{IntoScheduleConfigs, ScheduleLabel};
use bevy::render::renderer::{RenderDevice, RenderQueue, initialize_renderer};
use bevy::render::settings::{RenderResources, WgpuSettings};
use bevy::render::{Render, RenderApp, RenderSystems};
use jayzee_spawn as _;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::HtmlCanvasElement;
use wgpu::{Backends, SurfaceTarget};

mod drawer;

thread_local! {
    static GAME: RefCell<Option<App>> = const { RefCell::new(None) };
    static CARD: RefCell<Option<(RenderDevice, RenderQueue)>> = const { RefCell::new(None) };
}

struct GlassPlugin;

impl Plugin for GlassPlugin {
    fn build(&self, app: &mut App) {
        let mut render = SubApp::new();
        render.update_schedule = Some(Render.intern());
        render.add_schedule(Render::base_schedule());
        render.add_systems(
            Render,
            (
                drawer::acquire.in_set(RenderSystems::PrepareViews),
                (drawer::encode, drawer::show, drawer::submit).chain().in_set(RenderSystems::Render),
                drawer::present.in_set(RenderSystems::Cleanup),
            ),
        );
        render.set_extract(|main, render| {
            if let Some(count) = main.get_resource::<FrameCount>() {
                render.insert_resource(*count);
            }
        });
        app.insert_sub_app(RenderApp, render);
    }

    fn ready(&self, _: &App) -> bool {
        CARD.with_borrow(Option::is_some)
    }

    fn finish(&self, app: &mut App) {
        if let (Some((device, queue)), Some(render)) = (CARD.take(), app.get_sub_app_mut(RenderApp)) {
            render.insert_resource(device).insert_resource(queue);
        }
    }
}

fn by_the_page(app: App) -> AppExit {
    GAME.set(Some(app));
    AppExit::Success
}

pub fn step() {
    GAME.with_borrow_mut(|game| {
        let Some(app) = game else { return };
        match app.plugins_state() {
            PluginsState::Adding => return,
            PluginsState::Ready => {
                app.finish();
                app.cleanup();
            }
            PluginsState::Finished | PluginsState::Cleaned => {}
        }
        app.update();
    });
}

async fn begin(canvas: HtmlCanvasElement) {
    let settings = WgpuSettings::default();
    let RenderResources(device, queue, _, adapter, instance) = initialize_renderer(settings.backends.unwrap_or(Backends::BROWSER_WEBGPU), None, &settings).await;
    let surface = instance.create_surface(SurfaceTarget::Canvas(canvas)).expect("the canvas takes a picture of the graphics card");
    drawer::begin(device.wgpu_device().clone(), (*queue).clone(), surface, &adapter);
    CARD.set(Some((device, queue)));
}

#[wasm_bindgen]
pub fn draw_boot(canvas: &str) -> Result<(), JsValue> {
    std::panic::set_hook(Box::new(|fault| web_sys::console::error_1(&JsValue::from_str(&fault.to_string()))));
    let page = web_sys::window().and_then(|window| window.document()).ok_or("there is no page to draw on")?;
    let canvas = page.query_selector(canvas)?.and_then(|element| element.dyn_into().ok()).ok_or("the page has no such canvas")?;
    wasm_bindgen_futures::spawn_local(begin(canvas));
    App::new().add_plugins((TaskPoolPlugin::default(), FrameCountPlugin, GlassPlugin)).set_runner(by_the_page).run();
    Ok(())
}
