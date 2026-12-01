#[cfg(test)]
mod clock_tests;
#[cfg(test)]
mod harness;
#[cfg(test)]
mod harvest_tests;
#[cfg(test)]
mod unit_rules_tests;
#[cfg(test)]
mod economy_tests;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
mod transport_tests;
#[cfg(test)]
mod production_tests;
#[cfg(test)]
mod production_pack_tests;
#[cfg(test)]
mod kinematics_tests;
#[cfg(test)]
mod tests;

mod clock;
mod economy;
mod engine;
mod transport;
mod harvest;
mod kinematics;
mod pathing;
mod production;
mod unit_rules;
mod data;
mod hash;
mod world;

use bevy::prelude::*;

pub use data::{parse_hashes, HASHES, IMAGE, REPLAY, RULES, TICK_RATE_HZ};
pub use hash::DuelHashLog;
pub use world::{DuelWorld, Order};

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
        let world = DuelWorld::load(IMAGE, RULES, REPLAY).expect("the duel-routes image, rules and replay load");
        app.insert_resource(world)
            .init_resource::<DuelHashLog>()
            .insert_resource(Time::<Fixed>::from_hz(TICK_RATE_HZ))
            .configure_sets(FixedUpdate, (GameSet::Orders, GameSet::Rules, GameSet::Physics, GameSet::Hash, GameSet::Net).chain())
            .add_systems(FixedUpdate, step_world.in_set(GameSet::Rules))
            .add_systems(FixedUpdate, record_hash.in_set(GameSet::Hash));
    }
}

fn step_world(mut world: ResMut<DuelWorld>) {
    world.step(&[]).expect("the duel replay steps");
}

fn record_hash(world: Res<DuelWorld>, mut log: ResMut<DuelHashLog>) {
    log.ticks.push(world.hash());
}
