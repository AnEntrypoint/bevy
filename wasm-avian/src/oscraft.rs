use std::cell::RefCell;
use std::collections::BTreeMap;

use bevy_jayzee::engine::adapter::{apply_replay_command, load_native};
use bevy_jayzee::engine::avian_mirror::AvianMirror;
use bevy_jayzee::engine::hash::state_hash;
use bevy_jayzee::engine::replay::Recording;
use bevy_jayzee::engine::world::EngineWorld;
use bevy_jayzee::games::moba::rules::MobaRules;
use bevy_jayzee::games::moba::witness::MOBA;
use bevy_jayzee::shell::seam::Engine;
use wasm_bindgen::prelude::*;

const INPUT_CODES: [&str; 6] = ["ui", "ta", "tg", "tm", "sg", "sw"];

struct Match {
    world: EngineWorld,
    rules: MobaRules,
    orders: BTreeMap<u32, Vec<String>>,
    mirror: AvianMirror,
    applied: u32,
}

thread_local! {
    static MATCH: RefCell<Option<Match>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
pub fn oscraft_start(with_recorded_orders: bool) {
    let recording = Recording::parse(MOBA.replay).expect("moba replay parses");
    let world = load_native(MOBA.image, MOBA.rules, recording.header.max_units).expect("moba image loads");
    let mut orders: BTreeMap<u32, Vec<String>> = BTreeMap::new();
    if with_recorded_orders {
        for command in &recording.commands {
            if INPUT_CODES.contains(&command.tokens.first().map(String::as_str).unwrap_or("")) {
                orders.entry(command.tick).or_default().push(command.tokens.join(" "));
            }
        }
    }
    MATCH.with(|cell| *cell.borrow_mut() = Some(Match { world, rules: MobaRules::default(), orders, mirror: AvianMirror::new(), applied: 0 }));
}

#[wasm_bindgen]
pub fn oscraft_tick() -> u32 {
    MATCH.with(|cell| cell.borrow().as_ref().expect("oscraft_start() first").world.tick_number())
}

#[wasm_bindgen]
pub fn oscraft_orders(tick: u32) -> String {
    MATCH.with(|cell| cell.borrow().as_ref().expect("oscraft_start() first").orders.get(&tick).map(|lines| lines.join("\n")).unwrap_or_default())
}

#[wasm_bindgen]
pub fn oscraft_step(orders: &str) -> Vec<u32> {
    MATCH.with(|cell| {
        let mut slot = cell.borrow_mut();
        let game = slot.as_mut().expect("oscraft_start() first");
        for line in orders.lines().filter(|line| !line.trim().is_empty()) {
            let tokens: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            apply_replay_command(&mut game.world, &tokens).expect("order applies");
            game.applied += 1;
        }
        Engine::tick(&mut game.world, &[]).expect("engine tick");
        game.rules.on_tick(&mut game.world);
        game.mirror.sync(&game.world);
        let agreement = game.mirror.check(&game.world);
        let engine = state_hash(&game.world);
        let alive = (0..game.world.n).filter(|&unit| game.world.alive[unit] != 0).count() as u32;
        vec![
            engine as u32,
            (engine >> 32) as u32,
            game.world.tick_number(),
            agreement.hash as u32,
            (agreement.hash >> 32) as u32,
            agreement.queries,
            agreement.disagreements,
            alive,
            game.applied,
        ]
    })
}
