use replay::Command;
use sim::{fixed, Sim};

use super::clock::{Clock, ClockRules};
use super::economy::EconomyStart;
use super::harvest::Harvest;
use super::unit_rules::UnitRules;

const MAX_UNITS: usize = 1024;
const MOVES: [(u8, i32, i32); 2] = [(0, 36000, 12000), (1, 4000, 12000)];

pub struct NativeDuel {
    pub sim: Sim,
    clock: Clock,
    harvest: Harvest,
    economy: EconomyStart,
    unit_rules: UnitRules,
}

impl NativeDuel {
    pub fn load(image: &[u8], rules: &str) -> Result<Self, String> {
        let mut sim = sim::load(image, MAX_UNITS).map_err(|e| format!("load: {e:?}"))?;
        if !sim.set_attr_rules_text(rules) {
            return Err("the duel-routes rules text is refused".to_owned());
        }
        let clock = Clock::new(ClockRules::from_rules(rules)?);
        let unit_rules = UnitRules::load(&sim);
        Ok(Self { sim, clock, harvest: Harvest::default(), economy: EconomyStart::default(), unit_rules })
    }

    pub fn initial_hash(&self) -> (u32, u64) {
        (self.sim.ticks(), self.sim.state_hash())
    }

    pub fn orders(&mut self) {
        for (player, x, y) in MOVES {
            Command::OrderAll { player, x: fixed::from_milli(x), y: fixed::from_milli(y) }.apply(&mut self.sim);
        }
    }

    pub fn step(&mut self) -> (u32, u64) {
        self.sim.tick_with_cadence(true, true);
        let hash = (self.sim.ticks(), self.sim.state_hash());
        let mut out: Vec<Command> = Vec::new();
        self.clock.on_tick(&mut self.sim, &mut out);
        self.harvest.on_tick(&mut self.sim, &mut out);
        self.economy.on_tick(&mut self.sim, &mut out);
        self.unit_rules.on_tick(&mut self.sim, &mut out);
        hash
    }
}
