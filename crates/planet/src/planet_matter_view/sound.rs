use jayzee_world::material::Material;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Strike,
    Crack,
    Creak,
    Crash,
    Hiss,
}

impl Cue {
    pub fn name(self) -> &'static str {
        match self {
            Cue::Strike => "strike",
            Cue::Crack => "crack",
            Cue::Creak => "creak",
            Cue::Crash => "crash",
            Cue::Hiss => "hiss",
        }
    }
}

pub fn heard(metres: f64) -> f64 {
    1.0 / (1.0 + metres / 7.0)
}

pub fn numbers(made_of: &Material, level: f64, pan: f64) -> [f64; 7] {
    [
        f64::from(made_of.toughness),
        f64::from(made_of.brittle) / 255.0,
        f64::from(made_of.fibrous) / 255.0,
        f64::from(made_of.density),
        if made_of.fibre { 1.0 } else { 0.0 },
        level.clamp(0.0, 1.0),
        pan.clamp(-1.0, 1.0),
    ]
}

#[cfg(target_arch = "wasm32")]
mod page {
    use js_sys::{Array, Function, Reflect};
    use wasm_bindgen::{JsCast, JsValue};

    fn call(method: &str, arguments: &Array) {
        let Ok(player) = Reflect::get(&js_sys::global(), &JsValue::from_str("__planetSound")) else { return };
        if player.is_undefined() || player.is_null() {
            return;
        }
        let Ok(found) = Reflect::get(&player, &JsValue::from_str(method)) else { return };
        if let Ok(method) = found.dyn_into::<Function>() {
            let _ = method.apply(&player, arguments);
        }
    }

    pub fn play(name: &str, numbers: &[f64]) {
        let arguments = Array::new();
        arguments.push(&JsValue::from_str(name));
        numbers.iter().for_each(|number| {
            arguments.push(&JsValue::from_f64(*number));
        });
        call("play", &arguments);
    }

    pub fn fire(level: f64, pan: f64) {
        let arguments = Array::new();
        arguments.push(&JsValue::from_f64(level));
        arguments.push(&JsValue::from_f64(pan));
        call("fire", &arguments);
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod page {
    pub fn play(_: &str, _: &[f64]) {}

    pub fn fire(_: f64, _: f64) {}
}

pub fn play(cue: Cue, made_of: &Material, level: f64, pan: f64) {
    page::play(cue.name(), &numbers(made_of, level, pan));
}

pub fn fire(level: f64, pan: f64) {
    page::fire(level, pan);
}
