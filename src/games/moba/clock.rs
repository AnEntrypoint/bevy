use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::rules::{rule, MobaRules, TICKS_PER_SECOND};

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let day = rule(w, "day_s") * TICKS_PER_SECOND;
    let night = rule(w, "night_s") * TICKS_PER_SECOND;
    let phase = i64::from(w.ticks) % (day + night);
    let cycle = [phase as u32, day as u32, night as u32];
    rules.emit(w, Command::SetClock { night: phase >= day, cycle });
}
