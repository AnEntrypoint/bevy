use super::{advance, unit_alive, unit_position, unit_visible_to, Order};
use jayzee_engine::world::EngineWorld;
use bevy_jayzee::shell::seam::Engine;
use serde::{Deserialize, Serialize};

pub const SNAPSHOT_EVERY: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitState {
    pub unit: u32,
    pub x: i32,
    pub y: i32,
    pub alive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrderWire {
    Order { unit: u32, x: i32, y: i32 },
    OrderAll { player: u8, x: i32, y: i32 },
}

impl OrderWire {
    pub fn command(self) -> Order {
        match self {
            OrderWire::Order { unit, x, y } => Order::Order { unit: unit as usize, x, y },
            OrderWire::OrderAll { player, x, y } => Order::OrderAll { player, x, y },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RtsMessage {
    Orders { tick: u32, orders: Vec<OrderWire> },
    Snapshot { tick: u32, hash: u64, units: Vec<UnitState> },
    Delta { tick: u32, hash: u64, changed: Vec<UnitState> },
}

#[derive(Debug, PartialEq, Eq)]
pub enum StreamError {
    Gap { expected: u32, got: u32 },
}

fn units(world: &EngineWorld, viewer: Option<u8>) -> Vec<UnitState> {
    (0..world.n)
        .filter(|&i| viewer.is_none_or(|player| unit_visible_to(world, player, i)))
        .map(|i| {
            let (x, y) = unit_position(world, i);
            UnitState { unit: i as u32, x, y, alive: unit_alive(world, i) }
        })
        .collect()
}

fn changed(previous: &[UnitState], now: &[UnitState]) -> Vec<UnitState> {
    now.iter().enumerate().filter(|(i, state)| previous.get(*i) != Some(state)).map(|(_, state)| *state).collect()
}

pub fn next_message(world: &EngineWorld, previous: &mut Vec<UnitState>, viewer: Option<u8>) -> RtsMessage {
    let tick = Engine::tick_number(world);
    let hash = Engine::hash(world);
    let now = units(world, viewer);
    let message = if tick % SNAPSHOT_EVERY == 0 {
        RtsMessage::Snapshot { tick, hash, units: now.clone() }
    } else {
        RtsMessage::Delta { tick, hash, changed: changed(previous, &now) }
    };
    *previous = now;
    message
}

pub fn server_stream(world: EngineWorld, orders: &[(u32, OrderWire)], ticks: u32, viewer: Option<u8>) -> Vec<RtsMessage> {
    server_stream_timed(world, orders, ticks, viewer).0
}

pub fn server_stream_timed(mut world: EngineWorld, orders: &[(u32, OrderWire)], ticks: u32, viewer: Option<u8>) -> (Vec<RtsMessage>, Vec<f64>) {
    let mut previous: Vec<UnitState> = Vec::new();
    let mut next = 0;
    let mut messages = Vec::new();
    let mut tick_ms = Vec::with_capacity(ticks as usize);
    for _ in 0..ticks {
        let started = std::time::Instant::now();
        let tick = Engine::tick_number(&world);
        let mut due = Vec::new();
        while next < orders.len() && orders[next].0 <= tick {
            due.push(orders[next].1);
            orders[next].1.command().apply(&mut world);
            next += 1;
        }
        if !due.is_empty() {
            messages.push(RtsMessage::Orders { tick, orders: due });
        }
        advance(&mut world);
        messages.push(next_message(&world, &mut previous, viewer));
        tick_ms.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    (messages, tick_ms)
}

#[derive(Default)]
pub struct Mirror {
    pub tick: u32,
    pub hash: u64,
    pub units: Vec<UnitState>,
}

impl Mirror {
    pub fn accept(&mut self, message: &RtsMessage) -> Result<(), StreamError> {
        match message {
            RtsMessage::Orders { .. } => Ok(()),
            RtsMessage::Snapshot { tick, hash, units } => {
                self.tick = *tick;
                self.hash = *hash;
                self.units = units.clone();
                Ok(())
            }
            RtsMessage::Delta { tick, hash, changed } => {
                if *tick != self.tick + 1 {
                    return Err(StreamError::Gap { expected: self.tick + 1, got: *tick });
                }
                for state in changed {
                    let slot = state.unit as usize;
                    if slot >= self.units.len() {
                        self.units.resize(slot + 1, *state);
                    }
                    self.units[slot] = *state;
                }
                self.tick = *tick;
                self.hash = *hash;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rts::load_image;
    use jayzee_engine::fixed::from_int;
    use std::path::Path;

    const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/rts/duel-routes.osdt");

    fn centre_orders(world: &EngineWorld) -> Vec<(u32, OrderWire)> {
        let grid = &world.grid;
        let (x, y) = (from_int((grid.w / 2) as i32), from_int((grid.h / 2) as i32));
        vec![(0, OrderWire::OrderAll { player: 0, x, y }), (0, OrderWire::OrderAll { player: 1, x, y })]
    }

    fn stream(ticks: u32) -> Vec<RtsMessage> {
        let world = load_image(Path::new(IMAGE), Path::new(crate::rts::RULES));
        let orders = centre_orders(&world);
        server_stream(world, &orders, ticks, None)
    }

    #[test]
    fn mirror_tracks_the_server_on_every_message() {
        let messages = stream(200);
        let mut mirror = Mirror::default();
        for message in &messages {
            mirror.accept(message).expect("no gap");
        }
        let last = messages.last().expect("a stream");
        assert!(matches!(last, RtsMessage::Snapshot { tick: 200, .. }));
        assert_eq!(mirror.tick, 200);
        if let RtsMessage::Snapshot { hash, units, .. } = last {
            assert_eq!(mirror.hash, *hash);
            assert_eq!(&mirror.units, units);
        }
    }

    #[test]
    fn red_a_dropped_delta_is_named_by_its_tick() {
        let mut messages = stream(200);
        messages.retain(|message| !matches!(message, RtsMessage::Delta { tick: 101, .. }));
        let mut mirror = Mirror::default();
        let error = messages.iter().find_map(|message| mirror.accept(message).err()).expect("a gap");
        assert_eq!(error, StreamError::Gap { expected: 101, got: 102 });
    }
}

#[cfg(test)]
mod bytes {
    use super::{server_stream, server_stream_timed, OrderWire};
    use crate::rts::{load_image, script, Order};
    use std::path::Path;

    const IMAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/testdata/rts/duel-routes.osdt");
    const ORDERS: &str = include_str!("../../testdata/rts/oscraft-duel-routes.orders");
    const TICKS: u32 = 1280;
    const TICKS_PER_SECOND: f64 = 16.0;
    const VIEW_CAP_BYTES_PER_SECOND: f64 = 1500.0;
    const TICK_BUDGET_MS: f64 = 14.0;

    #[test]
    fn duel_routes_server_tick_time() {
        let orders: Vec<(u32, OrderWire)> = script::parse(ORDERS)
            .expect("orders")
            .into_iter()
            .map(|(tick, order)| {
                let wire = match order {
                    Order::Order { unit, x, y } => OrderWire::Order { unit: unit as u32, x, y },
                    Order::OrderAll { player, x, y } => OrderWire::OrderAll { player, x, y },
                };
                (tick, wire)
            })
            .collect();
        let (messages, tick_ms) = server_stream_timed(load_image(Path::new(IMAGE), Path::new(crate::rts::RULES)), &orders, TICKS, Some(0));
        let per_tick = tick_ms.iter().sum::<f64>() / f64::from(TICKS);
        eprintln!("S5_TICK_MS {:.4} per tick over {} ticks, {} messages (player 0 view, sim plus encoding)", per_tick, TICKS, messages.len());
        let mut slowest: Vec<(usize, f64)> = tick_ms.iter().copied().enumerate().collect();
        slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (tick, ms) in slowest.iter().take(3) {
            eprintln!("S5_TICK_SPIKE tick {tick} {ms:.3} ms");
        }
        if let Some(ms) = tick_ms.get(188) {
            eprintln!("S5_TICK_188 {ms:.3} ms");
        }
        assert!(messages.len() >= TICKS as usize);
        assert!(per_tick < TICK_BUDGET_MS, "server tick {per_tick:.2} ms is over the {TICK_BUDGET_MS} ms budget");
    }

    #[test]
    fn duel_routes_stream_bytes_per_second() {
        let orders: Vec<(u32, OrderWire)> = script::parse(ORDERS)
            .expect("orders")
            .into_iter()
            .map(|(tick, order)| {
                let wire = match order {
                    Order::Order { unit, x, y } => OrderWire::Order { unit: unit as u32, x, y },
                    Order::OrderAll { player, x, y } => OrderWire::OrderAll { player, x, y },
                };
                (tick, wire)
            })
            .collect();
        let seconds = f64::from(TICKS) / TICKS_PER_SECOND;
        let all = server_stream(load_image(Path::new(IMAGE), Path::new(crate::rts::RULES)), &orders, TICKS, None);
        let all_bytes: usize = all.iter().map(|message| serde_json::to_vec(message).expect("encode").len()).sum();
        let viewer = server_stream(load_image(Path::new(IMAGE), Path::new(crate::rts::RULES)), &orders, TICKS, Some(0));
        let viewer_bytes: usize = viewer.iter().map(|message| serde_json::to_vec(message).expect("encode").len()).sum();
        eprintln!("S5_BYTES_PER_SECOND all units {:.0} (player 0 view {:.0}) over {} messages", all_bytes as f64 / seconds, viewer_bytes as f64 / seconds, all.len());
        assert!(all_bytes > 0);
        assert!(viewer_bytes < all_bytes, "interest filtering did not reduce the stream");
        assert!(viewer_bytes as f64 / seconds <= VIEW_CAP_BYTES_PER_SECOND, "player 0 stream is over the cap");
        assert!(load_image(Path::new(IMAGE), Path::new(crate::rts::RULES)).fog, "duel-routes has no fog, so the filter cannot reduce it");
    }
}