pub mod net;
pub mod wire;
#[cfg(test)]
mod loopback;
#[cfg(test)]
pub mod client;
pub mod capture;
pub mod script;
#[cfg(test)]
mod witness;

use crate::engine::adapter::load_native;
use crate::engine::world::EngineWorld;
use crate::shell::seam::Engine;
use bevy::prelude::*;
use std::path::{Path, PathBuf};

pub const RTS_TICKS_PER_SECOND: f64 = 16.0;
pub const RTS_MAX_UNITS: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Order { unit: usize, x: i32, y: i32 },
    OrderAll { player: u8, x: i32, y: i32 },
}

impl Order {
    pub fn apply(&self, world: &mut EngineWorld) {
        let _ = match *self {
            Order::Order { unit, x, y } => world.order_unit(unit, x, y),
            Order::OrderAll { player, x, y } => world.order_all(player, x, y),
        };
    }
}

#[derive(Resource)]
pub struct RtsSim(pub EngineWorld);

#[derive(Resource, Default)]
pub struct RtsOrders {
    next: usize,
    list: Vec<(u32, Order)>,
}

impl RtsOrders {
    pub fn new(list: Vec<(u32, Order)>) -> RtsOrders {
        RtsOrders { next: 0, list }
    }
}

#[derive(Resource, Default)]
pub struct RtsHashes(pub Vec<(u32, u64)>);

pub struct RtsSimPlugin {
    pub image: PathBuf,
    pub rules: PathBuf,
}

impl Plugin for RtsSimPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Time::<Fixed>::from_hz(RTS_TICKS_PER_SECOND))
            .insert_resource(RtsSim(load_image(&self.image, &self.rules)))
            .init_resource::<RtsOrders>()
            .init_resource::<RtsHashes>()
            .add_systems(FixedUpdate, step_rts_sim);
    }
}

#[cfg(test)]
pub(crate) const RULES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/rts/attr_rules.txt");

pub fn load_image(image: &Path, rules: &Path) -> EngineWorld {
    let bytes = std::fs::read(image).unwrap_or_else(|error| panic!("rts image {}: {error}", image.display()));
    let text = std::fs::read_to_string(rules).unwrap_or_else(|error| panic!("rts rules {}: {error}", rules.display()));
    load_native(&bytes, &text, RTS_MAX_UNITS).unwrap_or_else(|error| panic!("rts image {}: {error}", image.display()))
}

pub(crate) fn advance(world: &mut EngineWorld) {
    Engine::tick(world, &[]).expect("rts tick");
}

pub(crate) fn unit_position(world: &EngineWorld, unit: usize) -> (i32, i32) {
    (world.pos_x[unit], world.pos_y[unit])
}

pub(crate) fn unit_alive(world: &EngineWorld, unit: usize) -> bool {
    world.alive[unit] != 0
}

pub(crate) fn unit_visible_to(world: &EngineWorld, viewer: u8, unit: usize) -> bool {
    world.visible(viewer, unit, &|_, _| false)
}

pub(crate) fn step_rts_sim(mut rts: ResMut<RtsSim>, mut orders: ResMut<RtsOrders>, mut hashes: ResMut<RtsHashes>) {
    let tick = Engine::tick_number(&rts.0);
    let orders = &mut *orders;
    while let Some((at, order)) = orders.list.get(orders.next) {
        if *at > tick {
            break;
        }
        order.apply(&mut rts.0);
        orders.next += 1;
    }
    advance(&mut rts.0);
    hashes.0.push((Engine::tick_number(&rts.0), Engine::hash(&rts.0)));
}

#[cfg(test)]
pub fn native_hashes(mut world: EngineWorld, orders: &[(u32, Order)], ticks: usize) -> Vec<(u32, u64)> {
    let mut next = 0;
    let mut hashes = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let tick = Engine::tick_number(&world);
        while next < orders.len() && orders[next].0 <= tick {
            orders[next].1.apply(&mut world);
            next += 1;
        }
        advance(&mut world);
        hashes.push((Engine::tick_number(&world), Engine::hash(&world)));
    }
    hashes
}
