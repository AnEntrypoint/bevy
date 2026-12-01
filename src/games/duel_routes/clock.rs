use replay::Command;
use sim::Sim;

pub const TICKS_PER_SECOND: u32 = 16;

pub struct ClockRules {
    pub day: u32,
    pub night: u32,
}

impl ClockRules {
    pub fn from_rules(text: &str) -> Result<Self, String> {
        let seconds = |key: &str| -> Result<u32, String> {
            text.lines()
                .find_map(|line| line.strip_prefix(key).and_then(|rest| rest.strip_prefix('=')))
                .ok_or_else(|| format!("rule {key} is missing"))?
                .trim()
                .parse::<u32>()
                .map_err(|e| format!("rule {key}: {e}"))
        };
        Ok(Self { day: seconds("day_s")? * TICKS_PER_SECOND, night: seconds("night_s")? * TICKS_PER_SECOND })
    }
}

pub fn set_clock(time: u32, rules: &ClockRules) -> Command {
    let phase = time % (rules.day + rules.night);
    Command::SetClock { night: phase >= rules.day, cycle: [phase, rules.day, rules.night] }
}

pub struct Clock {
    rules: ClockRules,
}

impl Clock {
    pub fn new(rules: ClockRules) -> Self {
        Self { rules }
    }

    pub fn on_tick(&self, sim: &mut Sim, out: &mut Vec<Command>) {
        let command = set_clock(sim.ticks(), &self.rules);
        command.apply(sim);
        out.push(command);
    }
}
