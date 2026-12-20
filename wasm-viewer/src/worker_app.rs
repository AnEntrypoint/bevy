use bevy::app::PluginsState;
use bevy::prelude::*;
use bevy::window::{PrimaryWindow, RawHandleWrapper, RawHandleWrapperHolder, WindowResolution, WindowWrapper};
use bevy::winit::{WinitStartupWarmup, WinitUpdateGate};
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle, WebDisplayHandle, WebOffscreenCanvasWindowHandle, WindowHandle};
use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen::closure::Closure;

thread_local! {
    static CANVAS: RefCell<Option<(JsValue, u32, u32)>> = const { RefCell::new(None) };
}

pub fn global() -> JsValue {
    js_sys::global().into()
}

pub fn in_worker() -> bool {
    web_sys::window().is_none()
}

pub fn global_flag(name: &str) -> Option<bool> {
    js_sys::Reflect::get(&global(), &JsValue::from_str(name)).ok().and_then(|value| value.as_bool())
}

pub fn search() -> Option<String> {
    let scope = global();
    if let Some(page) = js_sys::Reflect::get(&scope, &JsValue::from_str("__pageSearch")).ok().and_then(|value| value.as_string()) {
        return Some(page);
    }
    let location = js_sys::Reflect::get(&scope, &JsValue::from_str("location")).ok()?;
    js_sys::Reflect::get(&location, &JsValue::from_str("search")).ok()?.as_string()
}

pub fn post(message: &JsValue) {
    if !in_worker() {
        return;
    }
    let scope = global();
    if let Some(post) = js_sys::Reflect::get(&scope, &JsValue::from_str("postMessage")).ok().and_then(|value| value.dyn_into::<js_sys::Function>().ok()) {
        let _ = post.call1(&scope, message);
    }
}

pub fn post_fields(kind: &str, fields: &[(&str, &str)]) {
    let message = js_sys::Object::new();
    let _ = js_sys::Reflect::set(&message, &JsValue::from_str("type"), &JsValue::from_str(kind));
    for (name, value) in fields {
        let _ = js_sys::Reflect::set(&message, &JsValue::from_str(name), &JsValue::from_str(value));
    }
    post(&message);
}

pub fn request_frame(callback: &js_sys::Function) {
    let scope = global();
    if let Some(request) = js_sys::Reflect::get(&scope, &JsValue::from_str("requestAnimationFrame")).ok().and_then(|value| value.dyn_into::<js_sys::Function>().ok()) {
        let _ = request.call1(&scope, callback);
    }
}

pub fn set_canvas(canvas: JsValue, width: u32, height: u32) {
    CANVAS.with_borrow_mut(|slot| *slot = Some((canvas, width, height)));
}

pub fn active() -> bool {
    CANVAS.with_borrow(Option::is_some)
}

struct OffscreenWindow(Box<JsValue>);

unsafe impl Send for OffscreenWindow {}
unsafe impl Sync for OffscreenWindow {}

impl HasWindowHandle for OffscreenWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let pointer = NonNull::from(&*self.0).cast();
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::WebOffscreenCanvas(WebOffscreenCanvasWindowHandle::new(pointer))) })
    }
}

impl HasDisplayHandle for OffscreenWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(unsafe { DisplayHandle::borrow_raw(RawDisplayHandle::Web(WebDisplayHandle::new())) })
    }
}

pub fn attach_window(app: &mut App) {
    let Some((canvas, width, height)) = CANVAS.with_borrow(Clone::clone) else { return };
    let wrapper = WindowWrapper::new(OffscreenWindow(Box::new(canvas)));
    let raw = RawHandleWrapper::new(&wrapper).expect("an offscreen canvas window handle");
    let world = app.world_mut();
    let Ok(entity) = world.query_filtered::<Entity, With<PrimaryWindow>>().single(world) else { return };
    let mut window = world.entity_mut(entity);
    window.insert((raw.clone(), RawHandleWrapperHolder(Arc::new(Mutex::new(Some(raw))))));
    if let Some(mut primary) = window.get_mut::<Window>() {
        primary.resolution = WindowResolution::new(width, height);
    }
}

fn tick(app: &mut App) {
    match app.plugins_state() {
        PluginsState::Cleaned => {}
        PluginsState::Ready => {
            app.finish();
            app.cleanup();
            return;
        }
        PluginsState::Finished => {
            app.cleanup();
            return;
        }
        PluginsState::Adding => return,
    }
    let gate = app.world().get_resource::<WinitUpdateGate>().copied();
    if gate.is_some_and(|gate| !(gate.open)()) {
        return;
    }
    if let Some(WinitStartupWarmup(step)) = app.world().get_resource::<WinitStartupWarmup>().copied() {
        if step(app) {
            app.world_mut().remove_resource::<WinitStartupWarmup>();
        }
    } else {
        app.update();
    }
    if let Some(gate) = gate {
        (gate.finished)();
    }
}

pub fn run(app: App) {
    let app = Rc::new(RefCell::new(app));
    let slot: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
    let again = slot.clone();
    *slot.borrow_mut() = Some(Closure::new(move |_time: f64| {
        tick(&mut app.borrow_mut());
        if let Some(callback) = again.borrow().as_ref() {
            request_frame(callback.as_ref().unchecked_ref());
        }
    }));
    if let Some(callback) = slot.borrow().as_ref() {
        request_frame(callback.as_ref().unchecked_ref());
    }
    std::mem::forget(slot);
}
