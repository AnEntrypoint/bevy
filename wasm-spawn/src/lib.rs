#![cfg(target_arch = "wasm32")]

use bevy::render::renderer::initialize_renderer;
use bevy::render::settings::{RenderResources, WgpuSettings};
use jayzee_spawn as _;
use wasm_bindgen::prelude::wasm_bindgen;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::HtmlCanvasElement;
use wgpu::{Backends, SurfaceTarget};

mod drawer;

async fn begin(canvas: HtmlCanvasElement) {
    let settings = WgpuSettings::default();
    let RenderResources(device, queue, _, adapter, instance) = initialize_renderer(settings.backends.unwrap_or(Backends::BROWSER_WEBGPU), None, &settings).await;
    let surface = instance.create_surface(SurfaceTarget::Canvas(canvas)).expect("the canvas takes a picture of the graphics card");
    drawer::begin(device.wgpu_device().clone(), (*queue).clone(), surface, &adapter);
}

#[wasm_bindgen]
pub fn draw_boot(canvas: &str) -> Result<(), JsValue> {
    std::panic::set_hook(Box::new(|fault| web_sys::console::error_1(&JsValue::from_str(&fault.to_string()))));
    let page = web_sys::window().and_then(|window| window.document()).ok_or("there is no page to draw on")?;
    let canvas = page.query_selector(canvas)?.and_then(|element| element.dyn_into().ok()).ok_or("the page has no such canvas")?;
    wasm_bindgen_futures::spawn_local(begin(canvas));
    Ok(())
}
