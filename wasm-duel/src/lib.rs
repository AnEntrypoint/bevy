use replay::duel::MAX_UNITS;
use replay::{Recording, Replayer};
use sim::Sim;
use wasm_bindgen::prelude::*;

const IMAGE: &[u8] = include_bytes!("../../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../../testdata/duel-routes/attr_rules.txt");
const REPLAY: &str = include_str!("../../testdata/duel-routes/duel-routes.replay");

#[wasm_bindgen]
pub struct Duel {
    sim: Sim,
    player: Replayer,
}

#[wasm_bindgen]
impl Duel {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Duel, JsValue> {
        let mut sim = sim::load(IMAGE, MAX_UNITS).map_err(|e| JsValue::from_str(&format!("load: {e:?}")))?;
        if !sim.set_attr_rules_text(RULES) {
            return Err(JsValue::from_str("the duel-routes rules text is refused"));
        }
        let recording = Recording::parse(REPLAY).map_err(|e| JsValue::from_str(&format!("parse: {e:?}")))?;
        let player = Replayer::new(recording, &sim).map_err(|e| JsValue::from_str(&format!("start: {e:?}")))?;
        Ok(Duel { sim, player })
    }

    pub fn step(&mut self) -> Result<(), JsValue> {
        let tick = self.sim.ticks();
        self.player.step(&mut self.sim).map_err(|e| JsValue::from_str(&format!("tick {tick}: {e:?}")))
    }

    pub fn tick(&self) -> u32 {
        self.sim.ticks()
    }

    pub fn hash(&self) -> String {
        format!("{:016x}", self.sim.state_hash())
    }

    pub fn view(&self, player: u8) -> String {
        let mut out = String::from("[");
        let mut first = true;
        for i in 0..self.sim.count() {
            if !self.sim.alive(i) || !self.sim.visible(player, i) {
                continue;
            }
            let (x, y) = self.sim.position_fixed(i);
            let hp = self.sim.hp(i).clamp(0, 255);
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!("[{i},{x},{y},{hp},{}]", self.sim.player(i)));
        }
        out.push(']');
        out
    }
}
