use crate::engine::data::types::Start;
use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::info;
use super::rules::{Rules, NEUTRAL, PLAYERS};

const OPENING_WORKERS: u32 = 4;
const PATCHES_PER_BASE: i32 = 8;
const GEYSERS_PER_BASE: i32 = 2;
const ONE: i32 = 65_536;

#[derive(Default)]
pub struct State {
    pub started: bool,
}

struct Kinds {
    worker: Option<usize>,
    patch: Option<usize>,
    geyser: Option<usize>,
}

fn start_kinds(w: &EngineWorld) -> Kinds {
    let mut kinds = Kinds { worker: None, patch: None, geyser: None };
    for i in 0..w.cat.units.len() {
        let Some(row) = info::of_kind(w, i) else { continue };
        if row.worker && kinds.worker.is_none() {
            kinds.worker = Some(i);
        }
        if row.resource == 1 && kinds.patch.is_none() {
            kinds.patch = Some(i);
        }
        if row.resource == 2 && kinds.geyser.is_none() {
            kinds.geyser = Some(i);
        }
    }
    kinds
}

fn seat_start(w: &EngineWorld, p: u8) -> Option<Start> {
    w.cat.starts.iter().copied().find(|s| s.player == p)
}

pub fn on_tick(rules: &mut Rules, w: &mut EngineWorld) {
    if rules.economy.started {
        return;
    }
    rules.economy.started = true;
    let kinds = start_kinds(w);
    for p in 0..PLAYERS {
        if let Some(start) = seat_start(w, p) {
            open_player(rules, w, &kinds, p, start);
            base_fields(rules, w, &kinds, start);
        }
    }
}

fn open_player(rules: &mut Rules, w: &mut EngineWorld, kinds: &Kinds, p: u8, start: Start) {
    rules.emit(w, Command::AddResources { player: p, gold: 0, gas: 0 });
    if let Some(kind) = kinds.worker {
        for _ in 0..OPENING_WORKERS {
            if rules.spawn(w, p, kind as u32, start.x, start.y).is_none() {
                break;
            }
        }
    }
}

fn base_fields(rules: &mut Rules, w: &mut EngineWorld, kinds: &Kinds, start: Start) {
    if let Some(patch) = kinds.patch {
        for k in 0..PATCHES_PER_BASE {
            rules.spawn(w, NEUTRAL, patch as u32, start.x + (2 + k) * ONE, start.y - 2 * ONE);
        }
    }
    if let Some(geyser) = kinds.geyser {
        for k in 0..GEYSERS_PER_BASE {
            rules.spawn(w, NEUTRAL, geyser as u32, start.x - 2 * ONE, start.y + (2 + k) * ONE);
        }
    }
}
