#[cfg(test)]
mod tests;
mod data;
pub mod fixed;
pub mod hash;
mod orders;
mod rules;

use bevy::prelude::*;

pub use data::DuelData;
pub use hash::{DuelHashLog, DuelState};
pub use orders::{decode as decode_orders, DuelTick, Order, OrderFeed};

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GameSet {
    Orders,
    Rules,
    Physics,
    Hash,
    Net,
}

pub struct DuelRoutesPlugin {
    pub seed: u64,
}

impl Plugin for DuelRoutesPlugin {
    fn build(&self, app: &mut App) {
        let data = DuelData::load(self.seed);
        let state = DuelState { hash: hash::initial_state(&data.files, data.seed) };
        app.insert_resource(Time::<Fixed>::from_hz(fixed::TICK_HZ))
            .insert_resource(data)
            .insert_resource(state)
            .init_resource::<DuelHashLog>()
            .init_resource::<DuelTick>()
            .init_resource::<OrderFeed>()
            .configure_sets(FixedUpdate, (GameSet::Orders, GameSet::Rules, GameSet::Physics, GameSet::Hash, GameSet::Net).chain())
            .add_plugins(rules::RulesPlugin)
            .add_systems(FixedUpdate, orders::apply_orders.in_set(GameSet::Orders))
            .add_systems(FixedUpdate, (orders::advance_tick, hash::record_tick).chain().in_set(GameSet::Hash));
    }
}
