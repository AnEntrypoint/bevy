use crate::engine::replay_commands::Command;
use crate::engine::spawn_groups::is_spawn_group_unit;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    if rules.camps_ready {
        return;
    }
    rules.camps_ready = true;
    let members: Vec<usize> = (0..w.n).filter(|&k| w.alive[k] != 0 && is_spawn_group_unit(w, k)).collect();
    for k in members {
        let kind = usize::try_from(w.type_of[k]).ok().and_then(|t| w.cat.units.get(t)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default();
        if kind == "roshan" {
            continue;
        }
        rules.queued.push(Command::Remove { unit: k });
        rules.queued.push(Command::SetRespawnDelay { unit: k, delay_s: None });
    }
}
