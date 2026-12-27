use bevy_jayzee::games::moba::live::MobaEngine;
use bevy_jayzee::net::follow::{advance, order_of};
use bevy_jayzee::net::past::take_recorded;
use bevy_jayzee::shell::seam::{Engine, Order, MAX_SEATS};
use jayzee_engine::adapter::load_native;
use wasm_bindgen::prelude::*;

use crate::MAX_UNITS;

#[wasm_bindgen]
pub struct RecordedMatch {
    engine: MobaEngine,
    history: Vec<u8>,
    at: usize,
}

#[wasm_bindgen]
impl RecordedMatch {
    #[wasm_bindgen(constructor)]
    pub fn new(image: &[u8], rules: &str, history: Vec<u8>) -> Result<RecordedMatch, JsValue> {
        let mut engine = MobaEngine::new(load_native(image, rules, MAX_UNITS).map_err(|why| JsValue::from_str(&why.to_string()))?);
        let heroes = engine.roster().heroes;
        for seat in 0..MAX_SEATS {
            engine.seat_hero(seat as u8, heroes[seat * heroes.len() / MAX_SEATS]);
        }
        Ok(RecordedMatch { engine, history, at: 0 })
    }

    pub fn run(&mut self, ticks: u32) -> Result<u32, JsValue> {
        for done in 0..ticks {
            let Some((_, orders, length)) = take_recorded(&self.history[self.at..]).map_err(|why| JsValue::from_str(&why))? else { return Ok(done) };
            self.at += length;
            let orders: Vec<Order> = orders.iter().map(order_of).collect();
            advance(&mut self.engine, &orders);
            self.engine.take_out();
        }
        Ok(ticks)
    }

    pub fn hash(&self) -> String {
        format!("{:x}", self.engine.hash())
    }
}
