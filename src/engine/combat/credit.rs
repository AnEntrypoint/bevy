use super::super::data::types::UnitExt;
use super::damage::next_rng;

pub const HITTER_SLOTS: usize = 4;
pub const KILL_QUEUE_CAP: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KillEvent {
    pub tick: u32,
    pub killer: u32,
    pub killer_player: u8,
    pub victim: u32,
    pub victim_player: u8,
}

#[derive(Clone, Debug)]
pub struct HitterTable {
    pub id: Vec<i32>,
    pub tick: Vec<u32>,
}

impl HitterTable {
    pub fn new(units: usize) -> HitterTable {
        HitterTable { id: vec![-1; units * HITTER_SLOTS], tick: vec![0; units * HITTER_SLOTS] }
    }

    pub fn remember(&mut self, victim: usize, hitter: i32, now: u32) {
        let base = victim * HITTER_SLOTS;
        let slots = base..base + HITTER_SLOTS;
        let slot = slots
            .clone()
            .find(|&s| self.id[s] == hitter)
            .or_else(|| slots.clone().find(|&s| self.id[s] < 0))
            .unwrap_or_else(|| slots.min_by_key(|&s| self.tick[s]).unwrap_or(base));
        self.id[slot] = hitter;
        self.tick[slot] = now;
    }

    pub fn recent(&self, victim: usize, window: u32, now: u32, units: usize) -> Vec<u32> {
        let base = victim * HITTER_SLOTS;
        (base..base + HITTER_SLOTS)
            .filter_map(|s| {
                let id = self.id[s];
                (id >= 0 && (id as usize) < units && now.wrapping_sub(self.tick[s]) <= window).then_some(id as u32)
            })
            .collect()
    }

    pub fn clear(&mut self, victim: usize) {
        let base = victim * HITTER_SLOTS;
        self.id[base..base + HITTER_SLOTS].fill(-1);
    }
}

#[derive(Clone, Debug, Default)]
pub struct KillQueue {
    pub events: Vec<KillEvent>,
}

impl KillQueue {
    pub fn push(&mut self, event: KillEvent) {
        if self.events.len() < KILL_QUEUE_CAP {
            self.events.push(event);
        }
    }

    pub fn drain(&mut self) -> Vec<KillEvent> {
        std::mem::take(&mut self.events)
    }
}

pub fn rand_below(rng: &mut u64, n: u32) -> u32 {
    ((next_rng(rng) >> 33) % n.max(1) as u64) as u32
}

pub fn roll_bounty(ext: &UnitExt, rng: &mut u64) -> i32 {
    if ext.bounty_max <= ext.bounty_min {
        return ext.bounty;
    }
    ext.bounty_min + rand_below(rng, (ext.bounty_max - ext.bounty_min + 1) as u32) as i32
}
