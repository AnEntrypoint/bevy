use std::time::Instant;

use jayzee_engine::adapter::load_native;
use jayzee_engine::bots::{BotWorld, Bots};
use jayzee_engine::inventory::{inventory_slot, INV_SLOTS};

use super::live::MobaEngine;
use super::witness::MOBA;
use crate::net::follow::{advance, order_of, wire_of};
use crate::net::frames::{encode, Frame};
use crate::net::past::take_recorded;
use crate::shell::plugin::{orders_of_bots, BotRoutes};
use crate::shell::seam::{Engine, Order, MAX_SEATS};

const TICKS_PER_MINUTE: u32 = 16 * 60;
const TOLD_EVERY_MINUTES: u32 = 5;

fn setting(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"))
}

fn minutes() -> u32 {
    setting("REPLAY_MINUTES").parse().expect("a number of minutes")
}

fn seated() -> MobaEngine {
    let mut engine = MobaEngine::new(load_native(MOBA.image, MOBA.rules, 1024).expect("the pack loads"));
    let heroes = engine.roster().heroes;
    for seat in 0..MAX_SEATS {
        assert!(engine.seat_hero(seat as u8, heroes[seat * heroes.len() / MAX_SEATS]), "seat {seat} gets its hero");
    }
    engine
}

fn purse(engine: &MobaEngine, bots: &Bots, seat: u8) -> String {
    let world = &engine.world;
    let Some(hero) = (0..world.n).find(|&unit| world.is_hero(unit) && world.owner(unit) == seat) else { return format!("seat {seat} has no hero") };
    let held: Vec<&str> = (0..INV_SLOTS)
        .map(|slot| inventory_slot(world, hero, slot))
        .filter(|&(kind, _)| kind != 0)
        .map(|(kind, _)| world.cat.name(world.cat.items[kind as usize - 1].name))
        .collect();
    let bot = bots.seats.iter().find(|bot| bot.seat == seat).expect("a bot in every seat");
    let next = Bots::wanted(world, hero, bot.shopped).unwrap_or("nothing");
    let kind = world.cat.name(world.cat.units[world.type_of[hero] as usize].name);
    format!("seat {seat} {kind}: {} gold, next {next} after {} with {} asks, {:?}, holds {}", world.gold(seat), bot.shopped, bot.asks, bot.decision, held.join(" "))
}

#[test]
#[ignore]
fn record_a_match_of_bots() {
    let mut engine = seated();
    let terrain = engine.terrain();
    let seats: Vec<u8> = (0..MAX_SEATS as u8).collect();
    let (mut bots, mut routes, mut history) = (Bots::default(), BotRoutes::default(), Vec::new());
    for tick in 0..minutes() * TICKS_PER_MINUTE {
        let mut orders: Vec<Order> = Vec::new();
        orders_of_bots(&mut engine, &terrain, &seats, &mut bots, &mut routes, tick, &mut orders);
        advance(&mut engine, &orders);
        engine.take_out();
        let frame = encode(&Frame::Orders { tick: tick.into(), orders: orders.iter().map(wire_of).collect() });
        history.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        history.extend_from_slice(&frame);
        if tick % (TOLD_EVERY_MINUTES * TICKS_PER_MINUTE) == 0 {
            println!("minute {}, winner {:?}, {} units", tick / TICKS_PER_MINUTE, engine.world.winner(), engine.world.n);
            for &seat in &seats {
                println!("  {}", purse(&engine, &bots, seat));
            }
        }
    }
    println!("RECORDED hash {:x}, {} bytes", engine.hash(), history.len());
    std::fs::write(setting("REPLAY_FILE"), history).expect("the recording is written");
}

#[test]
#[ignore]
fn replay_a_recorded_match() {
    let history = std::fs::read(setting("REPLAY_FILE")).expect("the recording is there");
    let mut engine = seated();
    let (mut at, mut ticks, mut began) = (0, 0u32, Instant::now());
    let whole = Instant::now();
    while let Some((_, orders, length)) = take_recorded(&history[at..]).expect("a whole recording") {
        at += length;
        let orders: Vec<Order> = orders.iter().map(order_of).collect();
        advance(&mut engine, &orders);
        engine.take_out();
        ticks += 1;
        if ticks % (TOLD_EVERY_MINUTES * TICKS_PER_MINUTE) == 0 {
            let each = began.elapsed().as_secs_f64() * 1000.0 / f64::from(TOLD_EVERY_MINUTES * TICKS_PER_MINUTE);
            println!("until minute {}: {each:.3} ms a tick, {} units", ticks / TICKS_PER_MINUTE, engine.world.n);
            began = Instant::now();
        }
    }
    println!("REPLAYED {ticks} ticks in {:.2} s, hash {:x}", whole.elapsed().as_secs_f64(), engine.hash());
}
