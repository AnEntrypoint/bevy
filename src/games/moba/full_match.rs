use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::adapter::load_native;
use jayzee_engine::bots::{BotWorld, Bots};
use jayzee_engine::draft_data::Roster;
use jayzee_engine::grid::SOLID;
use jayzee_engine::world::ABILITY_SLOTS;

use super::action::{encode, ChatCommand, CourierOrder, RuleAction};
use super::live::MobaEngine;
use super::rules;
use super::witness::{Pack, BOTA, MOBA};
use crate::shell::lobby::{hero_at, Action, Lobby};
use crate::shell::plugin::{route_bot_orders, skip_carried_orders, BotRoutes};
use crate::shell::seam::{Engine, Order, ACT_CAST, ACT_CAST_POINT, MAX_SEATS};

const TILE: i32 = 65_536;
const TICKS_PER_MINUTE: u32 = 16 * 60;
const MATCH_MINUTES: u32 = 15;
const WAVE_MINUTES: u32 = 60;
const LONGEST_MATCH_MINUTES: u32 = 150;
const ANCIENT_BIT: u32 = 2048;
const HASH_EVERY: u32 = 64;
const STORY_EVERY: u32 = 30 * 16;
const CAST_TICKS: u32 = 40;
const ROOM: i32 = 3;
const DUEL_HEALTH: i32 = 20_000 * TILE;
const DUEL_MANA: i32 = 5_000 * TILE;
const LONGEST_DRAFT_TICKS: usize = 40 * 60 * 16;
const DRAFTER: u32 = 1;
const CAPTAINS_DRAFT: u8 = 5;

fn load(pack: &Pack) -> MobaEngine {
    MobaEngine::new(load_native(pack.image, pack.rules, 1024).expect("the pack loads"))
}

fn hero_of(engine: &MobaEngine, seat: u8) -> Option<usize> {
    let world = &engine.world;
    (0..world.n).find(|&unit| world.alive[unit] != 0 && world.is_hero(unit) && world.owner(unit) == seat)
}

fn heroes_in(pack: &Pack) -> Vec<String> {
    let engine = load(pack);
    let cat = &engine.world.cat;
    let mut known: BTreeSet<String> = Roster::of(cat).heroes.iter().map(|hero| (*hero).to_owned()).collect();
    let table: &[(&str, &str)] = if pack.name == BOTA.name { &super::hero_acronyms::BOTA } else { &super::hero_acronyms::MOBA };
    known.extend(table.iter().map(|(hero, _)| (*hero).to_owned()));
    known.retain(|hero| cat.unit_index(hero).is_some());
    known.into_iter().collect()
}

struct Peers {
    host: MobaEngine,
    joiner: MobaEngine,
    events: usize,
}

impl Peers {
    fn new(pack: &Pack) -> Peers {
        Peers { host: load(pack), joiner: load(pack), events: 0 }
    }

    fn both(&mut self, act: impl Fn(&mut MobaEngine)) {
        act(&mut self.host);
        act(&mut self.joiner);
    }

    fn tick(&mut self, orders: &[Order]) {
        self.host.tick(orders).expect("the host ticks");
        self.joiner.tick(orders).expect("the joiner ticks");
        self.events += self.host.take_out().len();
        self.joiner.take_out();
        let tick = self.host.tick_number();
        if tick % HASH_EVERY == 0 {
            assert_eq!(self.host.hash(), self.joiner.hash(), "the peers differ at tick {tick}");
        }
    }
}

fn seated_across_the_list(pack: &Pack) -> Peers {
    let mut peers = Peers::new(pack);
    let roster = heroes_in(pack);
    peers.both(|engine| {
        for at in 0..MAX_SEATS {
            assert!(engine.seat_hero(at as u8, &roster[at * roster.len() / MAX_SEATS]), "seat {at} gets its hero");
        }
    });
    peers
}

fn drafted_in_the_lobby(pack: &Pack, mode: u8) -> Peers {
    let mut peers = Peers::new(pack);
    let played = rules::Pack::of_roster(peers.host.roster());
    let mut host = Lobby::server().playing(played);
    let mut joiner = Lobby::joiner().playing(played);
    host.mark_world_ready();
    for action in [Action::Claim(0), Action::FillBots, Action::Mode(mode), Action::Start] {
        host.act(DRAFTER, action).expect("the lobby takes the action");
    }
    for _ in 0..LONGEST_DRAFT_TICKS {
        if !host.drafting {
            break;
        }
        host.tick();
        if let Some(&hero) = host.pickable(0).first() {
            let _ = host.act(DRAFTER, Action::Pick(hero));
        }
        joiner.adopt(&host.encode()).expect("the joiner follows the draft");
    }
    host.act(DRAFTER, Action::Start).expect("the match starts after the draft");
    joiner.adopt(&host.encode()).expect("the joiner hears the start");
    assert!(joiner.started && joiner.assigned == host.assigned);
    host.open_engine(&mut peers.host).expect("the host opens its engine");
    joiner.open_engine(&mut peers.joiner).expect("the joiner opens its engine");
    assert_eq!(peers.host.hash(), peers.joiner.hash(), "both lobbies seat the same match");
    peers.tick(&[]);
    let drafted: BTreeSet<&str> = host.assigned.iter().filter_map(|&code| hero_at(played, code)).collect();
    assert_eq!(drafted.len(), MAX_SEATS, "ten different heroes of {}: {drafted:?}", pack.name);
    for (seat, &code) in host.assigned.iter().enumerate() {
        let world = &peers.host.world;
        let hero = hero_of(&peers.host, seat as u8).expect("every seat has its hero");
        assert_eq!(world.cat.unit_index(hero_at(played, code).expect("a hero of the list")), usize::try_from(world.type_of[hero]).ok(), "seat {seat}");
    }
    peers
}

fn whereabouts(engine: &MobaEngine, last_orders: &BTreeMap<u8, (u32, Order)>) -> String {
    let world = &engine.world;
    let mut lines = String::new();
    for seat in 0..MAX_SEATS as u8 {
        let place = match hero_of(engine, seat) {
            Some(hero) => {
                let (x, y) = world.position(hero);
                format!("at cell ({}, {}) with {} of {} health", x / TILE, y / TILE, world.hp[hero] / TILE, world.hp_max[hero] / TILE)
            }
            None => "dead".to_owned(),
        };
        let ordered = match last_orders.get(&seat) {
            Some((tick, order)) => format!("last ordered at tick {tick}: kind {} to cell ({}, {}), aux {}", order.kind, order.x / TILE, order.y / TILE, order.aux),
            None => "never ordered".to_owned(),
        };
        lines.push_str(&format!("\nseat {seat} {place}, {ordered}"));
    }
    lines
}

fn nearest_creep(engine: &MobaEngine, hero: usize, own: bool) -> String {
    let world = &engine.world;
    let side = engine.team_of(world.player[hero]);
    let (hx, hy) = world.position(hero);
    let distance = |unit: usize| {
        let (x, y) = world.position(unit);
        (f64::from(x) - f64::from(hx)).hypot(f64::from(y) - f64::from(hy)) / f64::from(TILE)
    };
    (0..world.n)
        .filter(|&unit| world.alive[unit] != 0 && usize::from(world.player[unit]) < MAX_SEATS && !world.is_hero(unit))
        .filter(|&unit| !world.stands_still(unit) && world.strike_reach(unit).is_some() && (engine.team_of(world.player[unit]) == side) == own)
        .map(|unit| (distance(unit), unit))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or_else(|| "none".to_owned(), |(cells, unit)| format!("{cells:.1} away at ({}, {})", world.pos_x[unit] / TILE, world.pos_y[unit] / TILE))
}

fn moment(engine: &MobaEngine, bots: &Bots, seat: u8, tick: u32) -> String {
    let world = &engine.world;
    let clock = format!("{}:{:02}", tick / TICKS_PER_MINUTE, tick % TICKS_PER_MINUTE / 16);
    let decision = bots.seats.iter().find(|bot| bot.seat == seat).map_or_else(|| "no bot".to_owned(), |bot| format!("{:?}", bot.decision));
    let Some(hero) = hero_of(engine, seat) else { return format!("{clock} {decision}") };
    let (x, y) = world.position(hero);
    let level = world.xp_curve.iter().filter(|&&need| need <= world.xp_total[hero]).count();
    format!(
        "{clock} ({}, {}) level {level} health {}/{} {decision}, own creep {}, enemy creep {}",
        x / TILE,
        y / TILE,
        world.hp[hero] / TILE,
        world.hp_max[hero] / TILE,
        nearest_creep(engine, hero, true),
        nearest_creep(engine, hero, false)
    )
}

fn play_a_match(pack: &Pack, mut peers: Peers) {
    let seats: Vec<u8> = (0..MAX_SEATS as u8).collect();
    let mut bots = Bots::default();
    bots.sync(&seats);
    let structures = |engine: &MobaEngine| (0..engine.world.n as u32).filter(|&unit| engine.world.alive[unit as usize] != 0 && engine.is_structure(unit)).count();
    let standing = structures(&peers.host);
    let terrain = peers.host.terrain();
    let mut routes = BotRoutes::default();
    let mut last_orders = BTreeMap::new();
    let mut story: BTreeMap<u8, Vec<String>> = BTreeMap::new();
    for tick in 0..MATCH_MINUTES * TICKS_PER_MINUTE {
        let mut orders = peers.host.bot_orders(&mut bots, tick);
        if tick % STORY_EVERY == 0 {
            for &seat in &seats {
                story.entry(seat).or_default().push(moment(&peers.host, &bots, seat, tick));
            }
        }
        route_bot_orders(&peers.host, &terrain, &seats, &mut orders, &mut routes);
        skip_carried_orders(&peers.host, &seats, &mut orders, &mut routes, tick);
        last_orders.extend(orders.iter().map(|&order| (order.player, (tick, order))));
        if tick % 97 == 0 {
            let seat = seats[(tick / 97) as usize % seats.len()];
            if let Some(hero) = hero_of(&peers.host, seat) {
                let action = match (tick / 97) % 5 {
                    0 => RuleAction::Courier(CourierOrder::Transfer),
                    1 => RuleAction::Glyph,
                    2 => RuleAction::Buyback,
                    3 => RuleAction::Chat(ChatCommand::GameInfo),
                    _ => RuleAction::Ping { kind: 0, x: i64::from(peers.host.world.pos_x[hero]), y: i64::from(peers.host.world.pos_y[hero]) },
                };
                orders.push(encode(seat, hero as u32, &action));
            }
        }
        peers.tick(&orders);
    }
    peers.host.hud(0);
    peers.tick(&[]);
    let view = peers.host.hud(0);
    assert_eq!(view.scoreboard.len(), MAX_SEATS, "the scoreboard lists every seat");
    let told: String = view.scoreboard.iter().filter(|row| row.level <= 1).map(|row| format!("\nseat {}:\n  {}", row.seat, story[&row.seat].join("\n  "))).collect();
    assert!(view.scoreboard.iter().all(|row| row.level > 1), "{:?}{}{told}", view.scoreboard, whereabouts(&peers.host, &last_orders));
    assert!(view.scoreboard.iter().any(|row| !row.items.is_empty()), "nobody bought an item");
    assert!(view.scoreboard.iter().any(|row| row.last_hits > 0), "nobody took a last hit");
    assert!(peers.events > 0, "the match announced nothing");
    println!("{} {MATCH_MINUTES} minutes: kills {:?}, structures {standing} to {}, winner {:?}, {} events", pack.name, view.kills, structures(&peers.host), view.winner, peers.events);
}

fn play_to_a_winner(pack: &Pack) {
    let mut peers = seated_across_the_list(pack);
    let seats: Vec<u8> = (0..MAX_SEATS as u8).collect();
    let mut bots = Bots::default();
    bots.sync(&seats);
    let terrain = peers.host.terrain();
    let mut routes = BotRoutes::default();
    let ancients = |engine: &MobaEngine| (0..engine.world.n).filter(|&unit| engine.world.alive[unit] != 0 && engine.world.filter_bits(unit) & ANCIENT_BIT != 0).count();
    let structures = |engine: &MobaEngine| (0..engine.world.n as u32).filter(|&unit| engine.world.alive[unit as usize] != 0 && engine.is_structure(unit)).count();
    assert_eq!(ancients(&peers.host), 2, "each side of {} has its ancient", pack.name);
    for tick in 0..LONGEST_MATCH_MINUTES * TICKS_PER_MINUTE {
        let mut orders = peers.host.bot_orders(&mut bots, tick);
        route_bot_orders(&peers.host, &terrain, &seats, &mut orders, &mut routes);
        skip_carried_orders(&peers.host, &seats, &mut orders, &mut routes, tick);
        peers.tick(&orders);
        if tick % (10 * TICKS_PER_MINUTE) == 0 {
            println!("{} minute {}: {} structures", pack.name, tick / TICKS_PER_MINUTE, structures(&peers.host));
        }
        if let Some(winner) = peers.host.world.winner() {
            println!("{} won by {winner} after {} minutes, {} structures stand", pack.name, tick / TICKS_PER_MINUTE, structures(&peers.host));
            assert_eq!(ancients(&peers.host), 1, "one ancient fell");
            assert_eq!(peers.joiner.world.winner(), Some(winner), "both peers name the winner");
            peers.host.hud(0);
            peers.tick(&[]);
            let view = peers.host.hud(0);
            println!("{} kills {:?}", pack.name, view.kills);
            assert!(view.scoreboard.iter().any(|row| row.kills > 0), "nobody was killed in a whole match of {}", pack.name);
            return;
        }
    }
    panic!("nobody won {} in {LONGEST_MATCH_MINUTES} minutes: {} structures, {} ancients", pack.name, structures(&peers.host), ancients(&peers.host));
}

#[test]
#[ignore]
fn ten_bots_play_moba_to_a_winner() {
    play_to_a_winner(&MOBA);
}

#[test]
#[ignore]
fn ten_bots_play_bota_to_a_winner() {
    play_to_a_winner(&BOTA);
}

fn mend_structures(engine: &mut MobaEngine) {
    for unit in 0..engine.world.n {
        if engine.world.alive[unit] != 0 && engine.is_structure(unit as u32) {
            engine.world.hp[unit] = engine.world.hp_max[unit];
        }
    }
}

fn waves_come_for_an_hour(pack: &Pack) {
    let mut peers = seated_across_the_list(pack);
    let mut made = 0;
    for minute in 1..=WAVE_MINUTES {
        for _ in 0..TICKS_PER_MINUTE {
            peers.tick(&[]);
            peers.both(mend_structures);
        }
        let world = &peers.host.world;
        assert!(minute < 3 || world.units_made() > made, "no unit came in minute {minute} of {}", pack.name);
        made = world.units_made();
        assert_eq!(world.winner(), None, "the structures hold");
    }
    let world = &peers.host.world;
    assert!(made > world.cap && world.slots.reused > 0, "{made} units in {WAVE_MINUTES} minutes of {}", pack.name);
    println!("{} {WAVE_MINUTES} minutes: {made} units in {} slots, {} reused", pack.name, world.n, world.slots.reused);
}

#[test]
#[ignore]
fn waves_keep_coming_for_an_hour_of_moba() {
    waves_come_for_an_hour(&MOBA);
}

#[test]
#[ignore]
fn waves_keep_coming_for_an_hour_of_bota() {
    waves_come_for_an_hour(&BOTA);
}

#[test]
#[ignore]
fn ten_bots_play_moba_in_lockstep_on_two_peers() {
    play_a_match(&MOBA, seated_across_the_list(&MOBA));
}

#[test]
#[ignore]
fn ten_bots_play_bota_in_lockstep_on_two_peers() {
    play_a_match(&BOTA, drafted_in_the_lobby(&BOTA, CAPTAINS_DRAFT));
}

#[test]
fn every_draft_mode_seats_ten_bota_heroes_on_two_peers() {
    for mode in 1..=5 {
        drafted_in_the_lobby(&BOTA, mode);
    }
}

fn open_ground(engine: &MobaEngine, other: u8) -> (i32, i32) {
    let start = |seat: u8| engine.world.cat.starts.iter().find(|start| start.player == seat).map(|start| (start.x, start.y)).expect("a seat has a start");
    let ((ax, ay), (bx, by)) = (start(0), start(other));
    let (cx, cy) = ((ax / 2 + bx / 2) / TILE, (ay / 2 + by / 2) / TILE);
    let land = engine.terrain();
    let clear = |x: i32, y: i32| {
        (-ROOM..=ROOM).all(|dy| (-ROOM..=ROOM).all(|dx| {
            let (x, y) = (x + dx, y + dy);
            x >= 0 && y >= 0 && (x as usize) < land.w && (y as usize) < land.h && land.flags[y as usize * land.w + x as usize] & SOLID == 0
        }))
    };
    let (x, y) = (0..64)
        .flat_map(|ring: i32| [(ring, 0), (-ring, 0), (0, ring), (0, -ring), (ring, ring), (-ring, -ring), (ring, -ring), (-ring, ring)])
        .map(|(dx, dy)| (cx + dx, cy + dy))
        .find(|&(x, y)| clear(x, y))
        .expect("open ground between the bases");
    (x * TILE, y * TILE)
}

struct Duel {
    peers: Peers,
    other: u8,
    ground: (i32, i32),
}

impl Duel {
    fn new(pack: &Pack, hero: &str, foe: &str) -> Duel {
        let mut peers = Peers::new(pack);
        let other = (1..MAX_SEATS as u8).find(|&seat| peers.host.team_of(seat) != peers.host.team_of(0)).expect("a seat of the other team");
        peers.both(|engine| {
            assert!(engine.seat_hero(0, hero) && engine.seat_hero(other, foe), "{hero} and {foe} take their seats");
        });
        peers.tick(&[]);
        let ground = open_ground(&peers.host, other);
        Duel { peers, other, ground }
    }

    fn pair(&self) -> Option<(usize, usize)> {
        Some((hero_of(&self.peers.host, 0)?, hero_of(&self.peers.host, self.other)?))
    }

    fn face(&mut self, slot: usize) {
        let (caster, target) = self.pair().expect("both heroes stand");
        let (x, y) = self.ground;
        self.peers.both(|engine| {
            let world = &mut engine.world;
            world.set_position(caster, x, y);
            world.set_position(target, x + 2 * TILE, y);
            world.set_health(caster, DUEL_HEALTH, DUEL_HEALTH);
            world.set_health(target, DUEL_HEALTH, DUEL_HEALTH);
            world.energy[caster] = DUEL_MANA;
            world.set_skill_rank(caster, slot, 1);
            world.set_ability_cooldown(caster, slot, 0);
        });
    }

    fn cast(&mut self, order: Order) -> bool {
        let logged = self.peers.host.world.ability_cooldown_or_zero(order);
        self.peers.tick(&[order]);
        let mut cast = false;
        for _ in 0..CAST_TICKS {
            self.peers.tick(&[]);
            cast |= self.peers.host.world.ability_cooldown_or_zero(order) > logged;
        }
        cast
    }
}

trait CooldownOf {
    fn ability_cooldown_or_zero(&self, order: Order) -> i32;
}

impl CooldownOf for jayzee_engine::world::EngineWorld {
    fn ability_cooldown_or_zero(&self, order: Order) -> i32 {
        let slot = if order.kind == ACT_CAST { order.x } else { order.aux } as usize;
        self.abil_cd[order.unit as usize * ABILITY_SLOTS + slot]
    }
}

fn cast_everything(pack: &Pack) {
    let roster = heroes_in(pack);
    assert!(roster.len() > 20, "{} heroes in {}", roster.len(), pack.name);
    let (mut slots, mut casts, mut silent) = (0, 0, Vec::new());
    for (at, hero) in roster.iter().enumerate() {
        let foe = &roster[(at + 1) % roster.len()];
        let mut duel = Duel::new(pack, hero, foe);
        for slot in 0..ABILITY_SLOTS {
            if duel.pair().is_none() {
                duel = Duel::new(pack, hero, foe);
            }
            let (caster, target) = duel.pair().expect("both heroes stand");
            let Some(ability) = duel.peers.host.world.ability_in_slot(caster, slot) else { continue };
            slots += 1;
            duel.face(slot);
            let (x, y) = duel.peers.host.world.position(target);
            let on_unit = duel.cast(Order { player: 0, unit: caster as u32, kind: ACT_CAST, x: slot as i32, y: 0, aux: target as i32 });
            let on_point = duel.pair().is_some_and(|(caster, _)| {
                duel.cast(Order { player: 0, unit: caster as u32, kind: ACT_CAST_POINT, x, y, aux: slot as i32 })
            });
            if on_unit || on_point {
                casts += 1;
            } else {
                let world = &duel.peers.host.world;
                silent.push(world.cat.name(world.cat.abilities[ability].name).to_owned());
            }
        }
        assert_eq!(duel.peers.host.hash(), duel.peers.joiner.hash(), "the peers differ after {hero}'s abilities");
    }
    println!("{}: {} heroes, {slots} ability slots, {casts} started a cooldown, {} did not (passives among them): {}", pack.name, roster.len(), silent.len(), silent.join(" "));
    assert!(slots >= roster.len() * 4, "only {slots} slots for {} heroes", roster.len());
    assert!(casts * 2 >= slots, "only {casts} of {slots} abilities could be cast");
}

#[test]
#[ignore]
fn every_moba_hero_casts_every_ability_and_two_peers_agree() {
    cast_everything(&MOBA);
}

#[test]
#[ignore]
fn every_bota_hero_casts_every_ability_and_two_peers_agree() {
    cast_everything(&BOTA);
}
