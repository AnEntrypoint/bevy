use std::time::Duration;

use super::hash::state_hash;
use super::replay::Recording;
use super::replay_commands::{decode_command_line, Command};
use super::world::EngineWorld;

const TICKS_PER_SECOND: u32 = 16;
const SNAP_EVERY: u32 = 64;
const MAX_SPEED: u32 = 64;

pub struct Playback {
    world: EngineWorld,
    base: u32,
    end: u32,
    commands: Vec<(u32, Command)>,
    checks: Vec<(u32, u64)>,
    snapshots: Vec<(u32, EngineWorld)>,
    speed: u32,
    paused: bool,
    carry: f64,
}

impl Playback {
    pub fn new(recording: &Recording, fresh: &EngineWorld) -> Result<Playback, String> {
        let base = fresh.ticks;
        let start_hash = state_hash(fresh);
        if base == 0 && start_hash != recording.header.init {
            return Err(format!("the start hash {start_hash:016x} does not match the recording init {:016x}", recording.header.init));
        }
        let commands = recording
            .commands
            .iter()
            .map(|line| {
                let text = line.tokens.join(" ");
                decode_command_line(&text).map(|command| (line.tick, command)).ok_or_else(|| format!("tick {}: unsupported command {text}", line.tick))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let checks = recording.checks.clone();
        let last_check = checks.last().map_or(0, |check| check.0);
        let last_command = commands.last().map_or(0, |command| command.0 + 1);
        let end = last_check.max(last_command);
        if base > end {
            return Err(format!("the recording ends at tick {end}, before the start tick {base}"));
        }
        if commands.first().is_some_and(|command| command.0 < base) {
            return Err(format!("a command is at a tick before the start tick {base}"));
        }
        let mut verification = fresh.clone();
        check_hash(&verification, &checks)?;
        while verification.ticks < end {
            advance_one(&mut verification, &commands, &checks)?;
        }
        Ok(Playback {
            world: fresh.clone(),
            base,
            end,
            commands,
            checks,
            snapshots: vec![(base, fresh.clone())],
            speed: 1,
            paused: false,
            carry: 0.0,
        })
    }

    pub fn tick(&self) -> u32 {
        self.world.ticks
    }

    pub fn end(&self) -> u32 {
        self.end
    }

    pub fn at_end(&self) -> bool {
        self.tick() >= self.end
    }

    pub fn hash(&self) -> u64 {
        state_hash(&self.world)
    }

    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    pub fn set_speed(&mut self, speed: u32) -> Result<(), String> {
        if speed == 0 || speed > MAX_SPEED {
            return Err(format!("speed {speed} is outside 1..={MAX_SPEED}"));
        }
        self.speed = speed;
        Ok(())
    }

    pub fn advance(&mut self, elapsed: Duration) -> Result<u32, String> {
        if self.paused || self.at_end() {
            return Ok(self.tick());
        }
        self.carry += elapsed.as_secs_f64() * f64::from(TICKS_PER_SECOND) * f64::from(self.speed);
        let due = self.carry.floor() as u64;
        self.carry -= due as f64;
        let mut stepped = 0;
        while stepped < due && !self.at_end() {
            self.step()?;
            stepped += 1;
        }
        Ok(self.tick())
    }

    pub fn seek(&mut self, tick: u32) -> Result<u32, String> {
        if tick < self.base || tick > self.end {
            return Err(format!("tick {tick} is outside the recording {}..={}", self.base, self.end));
        }
        if tick < self.world.ticks {
            let index = self.snapshots.partition_point(|snapshot| snapshot.0 <= tick) - 1;
            self.world = self.snapshots[index].1.clone();
            self.snapshots.truncate(index + 1);
        }
        while self.world.ticks < tick {
            self.step()?;
        }
        Ok(self.tick())
    }

    pub fn step(&mut self) -> Result<(), String> {
        let tick = self.world.ticks;
        let last_snapshot = self.snapshots.last().map_or(self.base, |snapshot| snapshot.0);
        if tick - last_snapshot >= SNAP_EVERY {
            self.snapshots.push((tick, self.world.clone()));
        }
        advance_one(&mut self.world, &self.commands, &self.checks)
    }
}

fn advance_one(world: &mut EngineWorld, commands: &[(u32, Command)], checks: &[(u32, u64)]) -> Result<(), String> {
    let tick = world.ticks;
    let mut cadence = (true, true);
    let first = commands.partition_point(|command| command.0 < tick);
    for (_, command) in commands[first..].iter().take_while(|command| command.0 == tick) {
        match command {
            Command::Cadence { paths, vision } => cadence = (*paths, *vision),
            other => {
                other.apply(world);
            }
        }
    }
    world.tick_with_cadence(cadence.0, cadence.1);
    check_hash(world, checks)
}

fn check_hash(world: &EngineWorld, checks: &[(u32, u64)]) -> Result<(), String> {
    let tick = world.ticks;
    let index = checks.partition_point(|check| check.0 < tick);
    match checks.get(index) {
        Some(&(check_tick, expected)) if check_tick == tick => {
            let actual = state_hash(world);
            if actual == expected {
                Ok(())
            } else {
                Err(format!("hash mismatch at tick {tick}: expected {expected:016x}, got {actual:016x}"))
            }
        }
        _ => Ok(()),
    }
}
