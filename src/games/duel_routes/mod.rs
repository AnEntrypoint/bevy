#[cfg(test)]
mod tests;
mod data;
mod hash;
mod rules;

use bevy::prelude::*;

pub use data::DuelData;
pub use hash::DuelHashLog;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameSet {
    Orders,
    Rules,
    Physics,
    Hash,
    Net,
}

pub struct DuelRoutesPlugin;

impl Plugin for DuelRoutesPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DuelData::load())
            .init_resource::<DuelHashLog>()
            .configure_sets(FixedUpdate, (GameSet::Orders, GameSet::Rules, GameSet::Physics, GameSet::Hash, GameSet::Net).chain())
            .add_plugins(rules::RulesPlugin)
            .add_systems(FixedUpdate, hash::record_tick.in_set(GameSet::Hash));
    }
}
