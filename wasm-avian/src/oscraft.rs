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
    inputs: BTreeMap<u32, Vec<Vec<String>>>,
    mirror: AvianMirror,
}

thread_local! {
    static MATCH: RefCell<Option<Match>> = const { RefCell::new(None) };
}

#[wasm_bindgen]
pub fn oscraft_start() {
    let recording = Recording::parse(MOBA.replay).expect("moba replay parses");
    let world = load_native(MOBA.image, MOBA.rules, recording.header.max_units).expect("moba image loads");
    let mut inputs: BTreeMap<u32, Vec<Vec<String>>> = BTreeMap::new();
    for command in &recording.commands {
        if INPUT_CODES.contains(&command.tokens.first().map(String::as_str).unwrap_or("")) {
            inputs.entry(command.tick).or_default().push(command.tokens.clone());
        }
    }
    MATCH.with(|cell| *cell.borrow_mut() = Some(Match { world, rules: MobaRules::default(), inputs, mirror: AvianMirror::new() }));
}

#[wasm_bindgen]
pub fn oscraft_step() -> Vec<u32> {
    MATCH.with(|cell| {
        let mut slot = cell.borrow_mut();
        let game = slot.as_mut().expect("oscraft_start() first");
        let now = game.world.tick_number();
        for tokens in game.inputs.get(&now).into_iter().flatten() {
            apply_replay_command(&mut game.world, tokens).expect("replay command applies");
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
        ]
    })
}
