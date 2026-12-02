use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    rules.issued.push(Command::TakeBlocks {}.encode());
    let blocks = w.take_blocks();
    if !blocks.is_empty() {
        rules.unported.push(format!("item_forms absorb_blocks: {} blocks taken, the sphere absorption is not ported", blocks.len()));
    }
    let note = "item_forms forms.on_tick: watch(hero) and rescan(courier) are not ported";
    if !rules.unported.iter().any(|n| n == note) {
        rules.unported.push(note.to_owned());
    }
}
