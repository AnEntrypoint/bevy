use replay::Command;
use sim::Sim;

const OPENING_GOLD: i32 = 0;
const OPENING_GAS: i32 = 0;
const OPENING_WORKERS: u32 = 4;
const PATCHES_PER_BASE: i32 = 8;
const GEYSERS_PER_BASE: i32 = 2;
const ONE: i32 = 65536;
const PLAYERS: u8 = 16;
const NEUTRAL_OWNER: u8 = 255;

#[derive(Default)]
pub struct Kinds {
    pub worker: Option<u32>,
    pub patch: Option<u32>,
    pub geyser: Option<u32>,
}

pub fn start_kinds(sim: &Sim) -> Kinds {
    let mut kinds = Kinds::default();
    for (index, unit) in sim.catalog().units.iter().enumerate() {
        let index = index as u32;
        if unit.is_worker() && kinds.worker.is_none() {
            kinds.worker = Some(index);
        }
        if unit.resource_kind == 1 && kinds.patch.is_none() {
            kinds.patch = Some(index);
        }
        if unit.resource_kind == 2 && kinds.geyser.is_none() {
            kinds.geyser = Some(index);
        }
    }
    kinds
}

fn seat_start(sim: &Sim, player: u8) -> Option<(i32, i32)> {
    sim.catalog().starts.iter().find(|start| start.player == player).map(|start| (start.x, start.y))
}

fn spawn(sim: &mut Sim, out: &mut Vec<Command>, player: u8, kind: u32, x: i32, y: i32) -> bool {
    let spawned = sim.spawn_for(player, kind, x, y).is_some();
    out.push(Command::SpawnFor { player, kind, x, y });
    spawned
}

fn open_player(sim: &mut Sim, out: &mut Vec<Command>, kinds: &Kinds, player: u8, x: i32, y: i32) {
    let (have_gold, have_gas) = (sim.resource_a(player), sim.resource_b(player));
    let gold = (have_gold + OPENING_GOLD).wrapping_sub(have_gold);
    let gas = (have_gas + OPENING_GAS).wrapping_sub(have_gas);
    sim.add_resources(player, gold, gas);
    out.push(Command::AddResources { player, gold, gas });
    if let Some(worker) = kinds.worker {
        for _ in 0..OPENING_WORKERS {
            if !spawn(sim, out, player, worker, x, y) {
                break;
            }
        }
    }
}

fn base_fields(sim: &mut Sim, out: &mut Vec<Command>, kinds: &Kinds, x: i32, y: i32) {
    if let Some(patch) = kinds.patch {
        for k in 0..PATCHES_PER_BASE {
            spawn(sim, out, NEUTRAL_OWNER, patch, x + (2 + k) * ONE, y - 2 * ONE);
        }
    }
    if let Some(geyser) = kinds.geyser {
        for k in 0..GEYSERS_PER_BASE {
            spawn(sim, out, NEUTRAL_OWNER, geyser, x - 2 * ONE, y + (2 + k) * ONE);
        }
    }
}

#[derive(Default)]
pub struct EconomyStart {
    started: bool,
}

impl EconomyStart {
    pub fn on_tick(&mut self, sim: &mut Sim, out: &mut Vec<Command>) {
        if self.started {
            return;
        }
        self.started = true;
        let kinds = start_kinds(sim);
        for player in 0..PLAYERS {
            if let Some((x, y)) = seat_start(sim, player) {
                open_player(sim, out, &kinds, player, x, y);
                base_fields(sim, out, &kinds, x, y);
            }
        }
    }
}
