use bevy::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Order {
    pub player: u8,
    pub cmd: u8,
    pub arg: i32,
}

#[derive(Resource, Default, Debug)]
pub struct DuelTick(pub u64);

#[derive(Resource, Default, Debug)]
pub struct OrderFeed {
    pub orders: Vec<Order>,
}

pub fn advance_tick(mut tick: ResMut<DuelTick>) {
    tick.0 += 1;
}

pub fn apply_orders(mut feed: ResMut<OrderFeed>, mut state: ResMut<super::hash::DuelState>) {
    for order in feed.orders.drain(..) {
        state.hash = super::hash::mix(state.hash, &[order.player, order.cmd]);
        state.hash = super::hash::mix(state.hash, &order.arg.to_le_bytes());
    }
}

pub fn decode(bytes: &[u8]) -> Result<Vec<Order>, String> {
    if bytes.len() % 6 != 0 {
        return Err(format!("orders are {} bytes, not a multiple of 6", bytes.len()));
    }
    Ok(bytes.chunks_exact(6).map(|c| Order { player: c[0], cmd: c[1], arg: i32::from_le_bytes([c[2], c[3], c[4], c[5]]) }).collect())
}
