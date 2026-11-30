use super::data::{DuelData, FILES};
use super::hash::{data_hash, initial_state, DuelHashLog};
use super::orders::{decode, Order, OrderFeed};
use super::DuelRoutesPlugin;
use bevy::prelude::*;

fn run(seed: u64, orders_at: &[(u64, Vec<Order>)], ticks: u64) -> Vec<(u64, u64)> {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, DuelRoutesPlugin { seed }));
    app.finish();
    app.cleanup();
    for tick in 1..=ticks {
        if let Some((_, orders)) = orders_at.iter().find(|(at, _)| *at == tick) {
            app.world_mut().resource_mut::<OrderFeed>().orders.extend(orders.iter().copied());
        }
        app.world_mut().run_schedule(FixedUpdate);
    }
    app.world().resource::<DuelHashLog>().ticks.clone()
}

#[test]
fn plugin_hashes_the_data_and_each_tick_once() {
    let log = run(7, &[], 5);
    assert_eq!(log.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
    assert_ne!(log[0].1, log[1].1);
    assert!(log.iter().all(|(_, hash)| *hash != 0));
    assert!(data_hash(&FILES) != initial_state(&FILES, 7));
    let data = DuelData::load(7);
    assert_eq!(data.seed, 7);
}

#[test]
fn same_seed_and_orders_give_the_same_hashes() {
    let orders = vec![(3, vec![Order { player: 1, cmd: 1, arg: 42 }])];
    assert_eq!(run(7, &orders, 5), run(7, &orders, 5));
}

#[test]
fn orders_change_the_hash_from_their_tick_on() {
    let plain = run(7, &[], 5);
    let ordered = run(7, &[(3, vec![Order { player: 1, cmd: 1, arg: 42 }])], 5);
    assert_eq!(plain[..2], ordered[..2]);
    assert!(plain[2..] != ordered[2..]);
}

#[test]
fn order_bytes_decode_to_orders() {
    let bytes = [1u8, 1, 42, 0, 0, 0];
    assert_eq!(decode(&bytes).unwrap(), vec![Order { player: 1, cmd: 1, arg: 42 }]);
    assert!(decode(&bytes[..5]).is_err());
}
