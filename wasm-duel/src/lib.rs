use replay::duel::MAX_UNITS;
use replay::{Recording, Replayer};
use sim::Sim;
use wasm_bindgen::prelude::*;

const IMAGE: &[u8] = include_bytes!("../../testdata/duel-routes/duel-routes.osdt");
const RULES: &str = include_str!("../../testdata/duel-routes/attr_rules.txt");
const REPLAY: &str = include_str!("../../testdata/duel-routes/duel-routes.replay");
const STRESS_IMAGE: &[u8] = include_bytes!("../../testdata/stress-routes/stress-routes.osdt");
const STRESS_MAX_UNITS: usize = 4096;
const STRESS_RULES: &str = include_str!("../../testdata/stress-routes/attr_rules.txt");
const STRESS_REPLAY: &str = include_str!("../../testdata/stress-routes/stress-routes.replay");

fn start() -> Result<Sim, JsValue> {
    let mut sim = sim::load(IMAGE, MAX_UNITS).map_err(|e| JsValue::from_str(&format!("load: {e:?}")))?;
    if !sim.set_attr_rules_text(RULES) {
        return Err(JsValue::from_str("the duel-routes rules text is refused"));
    }
    Ok(sim)
}

#[wasm_bindgen]
pub struct Duel {
    sim: Sim,
    player: Option<Replayer>,
}

#[wasm_bindgen]
impl Duel {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Duel, JsValue> {
        let sim = start()?;
        let recording = Recording::parse(REPLAY).map_err(|e| JsValue::from_str(&format!("parse: {e:?}")))?;
        let player = Replayer::new(recording, &sim).map_err(|e| JsValue::from_str(&format!("start: {e:?}")))?;
        Ok(Duel { sim, player: Some(player) })
    }

    pub fn stress() -> Result<Duel, JsValue> {
        let mut sim = sim::load(STRESS_IMAGE, STRESS_MAX_UNITS).map_err(|e| JsValue::from_str(&format!("load: {e:?}")))?;
        if !sim.set_attr_rules_text(STRESS_RULES) {
            return Err(JsValue::from_str("the stress-routes rules text is refused"));
        }
        let recording = Recording::parse(STRESS_REPLAY).map_err(|e| JsValue::from_str(&format!("parse: {e:?}")))?;
        let player = Replayer::new(recording, &sim).map_err(|e| JsValue::from_str(&format!("start: {e:?}")))?;
        Ok(Duel { sim, player: Some(player) })
    }

    pub fn live() -> Result<Duel, JsValue> {
        Ok(Duel { sim: start()?, player: None })
    }

    pub fn step(&mut self) -> Result<(), JsValue> {
        let tick = self.sim.ticks();
        match self.player.as_mut() {
            Some(player) => player.step(&mut self.sim).map_err(|e| JsValue::from_str(&format!("tick {tick}: {e:?}"))),
            None => Err(JsValue::from_str("a live duel steps with advance()")),
        }
    }

    pub fn advance(&mut self) {
        self.sim.tick();
    }

    pub fn apply(&mut self, unit: u32, kind: u8, x: i32, y: i32) -> bool {
        self.sim.issue_order_kind(unit as usize, kind, x, y).is_ok()
    }

    pub fn owner(&self, unit: u32) -> i32 {
        let i = unit as usize;
        if i < self.sim.count() && self.sim.alive(i) { i32::from(self.sim.player(i)) } else { -1 }
    }

    pub fn units(&self, player: u8) -> Vec<u32> {
        (0..self.sim.count()).filter(|&i| self.sim.alive(i) && self.sim.player(i) == player).map(|i| i as u32).collect()
    }

    pub fn position(&self, unit: u32) -> Vec<i32> {
        let (x, y) = self.sim.position_fixed(unit as usize);
        vec![x, y]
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
