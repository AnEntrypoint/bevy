use super::session::{Mail, Parcel};
use bevy::prelude::*;
use bevy::render::view::window::RENDER_HIDDEN;
use std::sync::atomic::Ordering;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub right: f64,
    pub ahead: f64,
    pub look_right: f64,
    pub look_up: f64,
    pub jump: bool,
    pub using: bool,
    pub tool: usize,
    pub heap: bool,
    pub hidden: bool,
}

#[cfg(target_arch = "wasm32")]
mod page {
    use super::*;
    use js_sys::{Array, Function, JSON, Reflect, Uint8Array};
    use wasm_bindgen::{JsCast, JsValue};

    const DATA: u32 = 0;
    const OPENED: u32 = 1;
    const CLOSED: u32 = 2;
    const HOST: u32 = 3;

    fn window_value(name: &str) -> Option<JsValue> {
        let found = Reflect::get(&js_sys::global(), &JsValue::from_str(name)).ok()?;
        (!found.is_undefined() && !found.is_null()).then_some(found)
    }

    fn call(name: &str, arguments: &[JsValue]) -> Option<JsValue> {
        let room = window_value("__planetRoom")?;
        let method: Function = Reflect::get(&room, &JsValue::from_str(name)).ok()?.dyn_into().ok()?;
        let list: Array = arguments.iter().collect();
        method.apply(&room, &list).ok()
    }

    pub fn controls() -> Option<Controls> {
        let taken: Array = call("takeInput", &[])?.dyn_into().ok()?;
        let number = |index: u32| taken.get(index).as_f64().unwrap_or(0.0);
        Some(Controls {
            right: number(0),
            ahead: number(1),
            look_right: number(2),
            look_up: number(3),
            jump: number(5) > 0.0,
            using: number(6) > 0.0,
            tool: number(7) as usize,
            heap: number(8) > 0.0,
            hidden: number(9) > 0.0,
        })
    }

    pub fn mail() -> Vec<(u32, Mail)> {
        let Some(taken) = call("drain", &[]).and_then(|value| value.dyn_into::<Array>().ok()) else { return Vec::new() };
        taken
            .iter()
            .filter_map(|item| {
                let item: Array = item.dyn_into().ok()?;
                let peer = item.get(1).as_f64()? as u32;
                let mail = match item.get(0).as_f64()? as u32 {
                    DATA => Mail::Data(item.get(2).dyn_into::<Uint8Array>().ok()?.to_vec()),
                    OPENED => Mail::Opened,
                    CLOSED => Mail::Closed,
                    HOST => Mail::Host,
                    _ => return None,
                };
                Some((peer, mail))
            })
            .collect()
    }

    pub fn send(parcel: &Parcel) {
        call("send", &[JsValue::from(parcel.to), Uint8Array::from(parcel.bytes.as_slice()).into(), JsValue::from_bool(parcel.reliable)]);
    }

    pub fn say(text: &str) {
        call("say", &[JsValue::from_str(text)]);
    }

    pub fn hold(tool: u8) {
        call("hold", &[JsValue::from(tool)]);
    }

    pub fn publish(state: &str) {
        if let Ok(value) = JSON::parse(state) {
            let _ = Reflect::set(&js_sys::global(), &JsValue::from_str("__planetLiving"), &value);
        }
    }

    pub fn wall_seconds() -> f64 {
        js_sys::Date::now() / 1000.0
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod page {
    use super::*;

    pub fn controls() -> Option<Controls> {
        None
    }

    pub fn mail() -> Vec<(u32, Mail)> {
        Vec::new()
    }

    pub fn send(_: &Parcel) {}

    pub fn say(text: &str) {
        info!("{text}");
    }

    pub fn hold(_: u8) {}

    pub fn publish(_: &str) {}

    pub fn wall_seconds() -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64())
    }
}

pub use page::{hold, mail, publish, say, send, wall_seconds};

pub fn read_controls(
    mut controls: ResMut<Controls>,
    keys: Option<Res<ButtonInput<KeyCode>>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    motion: Option<Res<bevy::input::mouse::AccumulatedMouseMotion>>,
) {
    if let Some(taken) = page::controls() {
        if taken.hidden != controls.hidden {
            RENDER_HIDDEN.store(taken.hidden, Ordering::Relaxed);
        }
        *controls = taken;
        return;
    }
    if cfg!(target_arch = "wasm32") {
        *controls = Controls { tool: controls.tool, ..Controls::default() };
        return;
    }
    let (Some(keys), Some(buttons), Some(motion)) = (keys, buttons, motion) else { return };
    let axis = |more: [KeyCode; 2], less: [KeyCode; 2]| f64::from(i8::from(keys.any_pressed(more)) - i8::from(keys.any_pressed(less)));
    let picked = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4].iter().position(|key| keys.just_pressed(*key));
    *controls = Controls {
        right: axis([KeyCode::KeyD, KeyCode::ArrowRight], [KeyCode::KeyA, KeyCode::ArrowLeft]),
        ahead: axis([KeyCode::KeyW, KeyCode::ArrowUp], [KeyCode::KeyS, KeyCode::ArrowDown]),
        look_right: f64::from(motion.delta.x) * 0.0022,
        look_up: -f64::from(motion.delta.y) * 0.0022,
        jump: keys.pressed(KeyCode::Space),
        using: buttons.pressed(MouseButton::Left) || keys.pressed(KeyCode::KeyE),
        tool: picked.unwrap_or(controls.tool),
        heap: keys.pressed(KeyCode::ShiftLeft),
        hidden: false,
    };
}
