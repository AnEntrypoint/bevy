use std::collections::BTreeMap;

use replay::Command;
use sim::Sim;

const SIZE_UNITS: [i64; 3] = [1, 2, 4];
const ARRIVE_SLACK: i64 = 32768;
const MAP_UNIT: i64 = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Load { transport: usize, unit: usize },
    Unload { transport: usize, at: Option<(i64, i64)> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    NoTarget,
    InvalidOrderTarget,
    TransportFull,
}

#[derive(Default)]
pub struct Transport {
    cargo: BTreeMap<usize, Vec<usize>>,
}

fn ext_size(sim: &Sim, u: usize) -> u8 {
    sim.catalog().unit_ext.get(u).map_or(0, |e| e.size)
}

fn ext_transport(sim: &Sim, u: usize) -> u16 {
    sim.catalog().unit_ext.get(u).map_or(0, |e| e.transport)
}

fn is_air(sim: &Sim, u: usize) -> bool {
    sim.catalog().units[u].is_air()
}

fn size_of(sim: &Sim, u: usize) -> i64 {
    let size = i64::from(ext_size(sim, u));
    usize::try_from(size + 1).ok().and_then(|i| SIZE_UNITS.get(i - 1).copied()).unwrap_or(4)
}

fn radius_q16(sim: &Sim, u: usize) -> i64 {
    i64::from(sim.radius_fixed(u))
}

fn arrived(sim: &Sim, i: usize, t: usize) -> bool {
    let reach = radius_q16(sim, i) + radius_q16(sim, t) + ARRIVE_SLACK;
    let (ix, iy) = sim.position_fixed(i);
    let (tx, ty) = sim.position_fixed(t);
    let dx = i64::from(ix) - i64::from(tx);
    let dy = i64::from(iy) - i64::from(ty);
    dx * dx + dy * dy <= reach * reach
}

impl Transport {
    pub fn act(&mut self, sim: &mut Sim, out: &mut Vec<Command>, action: Action) -> Result<usize, Refusal> {
        match action {
            Action::Load { transport, unit } => self.load(sim, out, transport, unit).map(|()| 0),
            Action::Unload { transport, at: Some((x, y)) } => self.unload_at(sim, out, transport, x, y),
            Action::Unload { transport, at: None } => {
                if !sim.alive(transport) {
                    return Err(Refusal::NoTarget);
                }
                let (x, y) = sim.position_fixed(transport);
                self.unload_at(sim, out, transport, i64::from(x), i64::from(y))
            }
        }
    }

    fn load(&mut self, sim: &mut Sim, out: &mut Vec<Command>, t: usize, i: usize) -> Result<(), Refusal> {
        if t == i || !sim.alive(t) || !sim.alive(i) {
            return Err(Refusal::NoTarget);
        }
        let capacity = i64::from(ext_transport(sim, t));
        if capacity <= 0 || is_air(sim, i) || sim.player(i) != sim.player(t) || !arrived(sim, i, t) {
            return Err(Refusal::InvalidOrderTarget);
        }
        let used: i64 = self.cargo.get(&t).map_or(0, |list| list.iter().map(|&u| size_of(sim, u)).sum());
        if used + size_of(sim, i) > capacity {
            return Err(Refusal::TransportFull);
        }
        let removed = sim.remove_unit(i);
        out.push(Command::Remove { unit: i });
        if !removed {
            return Err(Refusal::NoTarget);
        }
        self.cargo.entry(t).or_default().push(i);
        Ok(())
    }

    fn unload_at(&mut self, sim: &mut Sim, out: &mut Vec<Command>, t: usize, x: i64, y: i64) -> Result<usize, Refusal> {
        if !sim.alive(t) {
            return Err(Refusal::NoTarget);
        }
        let grid = sim.grid();
        let map_w = grid.w as i64 * MAP_UNIT;
        let map_h = grid.h as i64 * MAP_UNIT;
        let x = x.clamp(0, map_w - MAP_UNIT);
        let y = y.clamp(0, map_h - MAP_UNIT);
        let list = self.cargo.get(&t).cloned().unwrap_or_default();
        if !list.is_empty() && !sim.grid().walkable((x >> 16) as i32, (y >> 16) as i32) {
            if list.iter().any(|&u| !is_air(sim, u)) {
                return Err(Refusal::InvalidOrderTarget);
            }
        }
        for &u in &list {
            let (x32, y32) = (x as i32, y as i32);
            sim.revive_unit(u, x32, y32);
            out.push(Command::Revive { unit: u, x: x32, y: y32 });
        }
        self.cargo.insert(t, Vec::new());
        Ok(list.len())
    }
}
