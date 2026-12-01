use replay::Command;
use sim::{fixed, Sim};

use super::clock::{Clock, ClockRules};
use super::economy::EconomyStart;
use super::harvest::{Harvest, Queued};
use super::production::{Action, Production};
use super::unit_rules::UnitRules;

const MAX_UNITS: usize = 1024;

pub enum Input {
    Research { building: &'static str, name: &'static str },
}

pub struct NativeRun {
    pub sim: Sim,
    clock: Clock,
    harvest: Harvest,
    economy: EconomyStart,
    production: Production,
    unit_rules: UnitRules,
    inputs: Vec<(u32, Input)>,
    pending: Vec<Command>,
}

impl NativeRun {
    pub fn load(image: &[u8], rules: &str, inputs: Vec<(u32, Input)>) -> Result<Self, String> {
        let mut sim = sim::load(image, MAX_UNITS).map_err(|e| format!("load: {e:?}"))?;
        if !sim.set_attr_rules_text(rules) {
            return Err("the rules text is refused".to_owned());
        }
        sim.set_kinematic_seams(super::kinematics::seams());
        let clock = Clock::new(ClockRules::from_rules(rules)?);
        let unit_rules = UnitRules::load(&sim);
        Ok(Self {
            sim,
            clock,
            harvest: Harvest::default(),
            economy: EconomyStart::default(),
            production: Production::default(),
            unit_rules,
            inputs,
            pending: Vec::new(),
        })
    }

    pub fn initial_hash(&self) -> (u32, u64) {
        (self.sim.ticks(), self.sim.state_hash())
    }

    pub fn apply_start(&mut self, commands: &[Command]) {
        for command in commands {
            command.apply(&mut self.sim);
        }
    }

    pub fn duel_orders() -> Vec<Command> {
        [(0u8, 36000i32, 12000i32), (1, 4000, 12000)]
            .into_iter()
            .map(|(player, x, y)| Command::OrderAll { player, x: fixed::from_milli(x), y: fixed::from_milli(y) })
            .collect()
    }

    fn unit_of_kind(&self, kind: &str) -> usize {
        (0..self.sim.count())
            .rev()
            .find(|&u| self.sim.alive(u) && self.sim.kind_name(u) == Some(kind))
            .unwrap_or_else(|| panic!("a live {kind} stands"))
    }

    pub fn step(&mut self) -> (u32, u64) {
        self.sim.tick_with_cadence(true, true);
        let hash = (self.sim.ticks(), self.sim.state_hash());
        for command in std::mem::take(&mut self.pending) {
            command.apply(&mut self.sim);
        }
        let before = self.sim.count();
        let mut out: Vec<Command> = Vec::new();
        self.clock.on_tick(&mut self.sim, &mut out);
        self.harvest.on_tick(&mut self.sim, &mut out);
        for queued in std::mem::take(&mut self.harvest.queued) {
            self.pending.push(match queued {
                Queued::Remove(unit) => Command::Remove { unit },
                Queued::AddGold { player, amount } => Command::AddGold { player, amount: amount as i32 },
                Queued::AddGas { .. } => panic!("a queued gas deposit needs its replay command"),
            });
        }
        self.economy.on_tick(&mut self.sim, &mut out);
        self.production.on_tick(&mut self.sim, &mut out);
        self.unit_rules.on_tick(&mut self.sim, &mut out);
        for unit in before..self.sim.count() {
            if self.sim.alive(unit) {
                self.production.on_spawned(&mut self.sim, &mut out, unit);
            }
        }
        let now = self.sim.ticks();
        let due: Vec<usize> = self.inputs.iter().enumerate().filter(|(_, (at, _))| *at == now).map(|(i, _)| i).collect();
        for i in due {
            match self.inputs[i].1 {
                Input::Research { building, name } => {
                    let unit = self.unit_of_kind(building);
                    self.production
                        .on_action(&mut self.sim, &mut out, Action::Research { unit, name: name.to_owned() }, now)
                        .expect("the research is accepted");
                }
            }
        }
        hash
    }
}
