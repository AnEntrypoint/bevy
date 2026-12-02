use std::collections::BTreeMap;

use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::{clock, economy_start, harvest, production, transport, unit_rules};

pub const TICKS_PER_SECOND: i64 = 16;
pub const PLAYERS: u8 = 16;
pub const NEUTRAL: u8 = 255;

pub fn rule(w: &EngineWorld, key: &str) -> i64 {
    i64::from(w.attributed.rule(key).unwrap_or_else(|| panic!("rule missing from the scenario's rules file: {key}")))
}

pub fn map_size(w: &EngineWorld) -> (i64, i64) {
    ((w.grid.w as i64) << 16, (w.grid.h as i64) << 16)
}

pub fn units_of(w: &EngineWorld, player: Option<u8>) -> Vec<usize> {
    (0..w.n).filter(|&u| w.alive[u] != 0 && player.is_none_or(|p| w.player[u] == p)).collect()
}

pub fn alive(w: &EngineWorld, u: i64) -> bool {
    usize::try_from(u).is_ok_and(|i| i < w.n && w.alive[i] != 0)
}

pub fn position(w: &EngineWorld, u: usize) -> (i64, i64) {
    (i64::from(w.pos_x[u]), i64::from(w.pos_y[u]))
}

pub fn dist2(a: (i64, i64), b: (i64, i64)) -> i64 {
    let (dx, dy) = (a.0 - b.0, a.1 - b.1);
    dx * dx + dy * dy
}

pub enum Action {
    CancelTrain { unit: usize },
    ResumeTrain { unit: usize },
    Research { unit: usize, name: String },
    Load { transport: usize, unit: usize },
    Unload { transport: usize, at: Option<(i32, i32)> },
}

#[derive(Default)]
pub struct Rules {
    pub issued: Vec<String>,
    pub pending: Vec<Command>,
    pub spawned: Vec<usize>,
    pub harvest: harvest::State,
    pub economy: economy_start::State,
    pub production: production::State,
    pub cargo: BTreeMap<usize, Vec<usize>>,
}

impl Rules {
    pub fn record(&mut self, cmd: &Command) {
        self.issued.push(cmd.encode());
    }

    pub fn emit(&mut self, w: &mut EngineWorld, cmd: Command) {
        self.record(&cmd);
        cmd.apply(w);
    }

    pub fn queue(&mut self, cmd: Command) {
        self.pending.push(cmd);
    }

    pub fn spawn(&mut self, w: &mut EngineWorld, player: u8, kind: u32, x: i32, y: i32) -> Option<usize> {
        let placed = w.spawn_for(player, kind, x, y);
        self.record(&Command::SpawnFor { player, kind, x, y });
        if let Some(u) = placed {
            self.spawned.push(u);
        }
        placed
    }

    pub fn on_tick(&mut self, w: &mut EngineWorld) {
        self.issued.clear();
        for cmd in std::mem::take(&mut self.pending) {
            self.emit(w, cmd);
        }
        for u in std::mem::take(&mut self.spawned) {
            production::on_spawned(self, w, u);
        }
        clock::on_tick(self, w);
        harvest::on_tick(self, w);
        economy_start::on_tick(self, w);
        production::on_tick(self, w);
        unit_rules::on_tick(self, w);
    }

    pub fn action(&mut self, w: &mut EngineWorld, action: &Action) {
        production::on_action(self, w, action);
        transport::on_action(self, w, action);
    }
}
