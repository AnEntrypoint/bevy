use std::sync::Mutex;

use bevy::prelude::*;
use replay::duel::MAX_UNITS;
use replay::{Recording, Replayer};
use sim::Sim;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub player: u8,
    pub cmd: u8,
    pub arg: i32,
}

#[derive(Resource)]
pub struct DuelWorld {
    pub sim: Sim,
    pub player: Mutex<Replayer>,
}

impl DuelWorld {
    pub fn load(image: &[u8], rules: &str, replay_text: &str) -> Result<Self, String> {
        let mut sim = sim::load(image, MAX_UNITS).map_err(|e| format!("load: {e:?}"))?;
        if !sim.set_attr_rules_text(rules) {
            return Err("the duel-routes rules text is refused".to_owned());
        }
        let recording = Recording::parse(replay_text).map_err(|e| format!("parse: {e:?}"))?;
        let player = Replayer::new(recording, &sim).map_err(|e| format!("start: {e:?}"))?;
        Ok(Self { sim, player: Mutex::new(player) })
    }

    pub fn step(&mut self, orders: &[Order]) -> Result<(), String> {
        if !orders.is_empty() {
            return Err(format!("{} live orders need the native fixed-point port; the replay drives this stage", orders.len()));
        }
        let tick = self.sim.ticks();
        let player = self.player.get_mut().map_err(|e| e.to_string())?;
        player.step(&mut self.sim).map_err(|e| format!("tick {tick}: {e:?}"))
    }

    pub fn hash(&self) -> (u32, u64) {
        (self.sim.ticks(), self.sim.state_hash())
    }
}
