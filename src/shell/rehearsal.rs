use bevy::prelude::*;
use jayzee_engine::bots::Bots;

use super::lobby::{Action, Lobby};
use super::plugin::{orders_of_bots, AppState, BotRoutes, EngineMaker, LOCAL_PEER};
use super::seam::{Engine, Order, PlayerId, Terrain};
use crate::games::moba::rules::Pack;
use crate::net::follow::advance;

const TICKS: u32 = 16;
const PLAYER: PlayerId = 0;
const HERO: u8 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Open,
    Decide,
    Tick,
    Look,
}

struct Scratch {
    engine: Box<dyn Engine>,
    terrain: Terrain,
    seats: Vec<PlayerId>,
    bots: Bots,
    routes: BotRoutes,
    orders: Vec<Order>,
    next: Part,
}

impl Scratch {
    fn of(engine: Box<dyn Engine>) -> Box<Scratch> {
        Box::new(Scratch { engine, terrain: Terrain::default(), seats: Vec::new(), bots: Bots::default(), routes: BotRoutes::default(), orders: Vec::new(), next: Part::Open })
    }

    fn open(&mut self) {
        let mut lobby = Lobby::server().playing(Pack::of_roster(self.engine.roster()));
        for action in [Action::Claim(PLAYER), Action::Pick(HERO), Action::FillBots] {
            lobby.act(LOCAL_PEER, action).ok();
        }
        lobby.open_engine(self.engine.as_mut()).ok();
        self.seats = lobby.bot_seats();
        self.terrain = self.engine.terrain();
    }

    fn play_a_part(&mut self) -> bool {
        self.next = match self.next {
            Part::Open => {
                self.open();
                Part::Decide
            }
            Part::Decide => {
                let tick = self.engine.tick_number();
                self.orders.clear();
                orders_of_bots(self.engine.as_mut(), &self.terrain, &self.seats, &mut self.bots, &mut self.routes, tick, &mut self.orders);
                Part::Tick
            }
            Part::Tick => {
                advance(self.engine.as_mut(), &self.orders);
                Part::Look
            }
            Part::Look => {
                self.engine.hash();
                self.engine.take_out();
                self.engine.scene_units();
                self.engine.hud(PLAYER);
                Part::Decide
            }
        };
        self.next != Part::Decide || self.engine.tick_number() < TICKS
    }
}

#[derive(Resource, Default)]
enum Rehearsal {
    #[default]
    Waiting,
    Playing(Box<Scratch>),
    Over,
}

fn is_not_over(rehearsal: Res<Rehearsal>) -> bool {
    !matches!(*rehearsal, Rehearsal::Over)
}

fn rehearse(maker: Option<Res<EngineMaker>>, mut rehearsal: ResMut<Rehearsal>) {
    let next = match std::mem::take(&mut *rehearsal) {
        Rehearsal::Waiting => maker.and_then(|maker| (maker.0)()).map(Scratch::of),
        Rehearsal::Playing(mut scratch) => scratch.play_a_part().then_some(scratch),
        Rehearsal::Over => None,
    };
    *rehearsal = next.map_or(Rehearsal::Over, Rehearsal::Playing);
}

fn end_rehearsal(mut rehearsal: ResMut<Rehearsal>) {
    *rehearsal = Rehearsal::Over;
}

pub struct RehearsalPlugin;

impl Plugin for RehearsalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Rehearsal>()
            .add_systems(Update, rehearse.run_if(in_state(AppState::Lobby)).run_if(is_not_over))
            .add_systems(OnExit(AppState::Lobby), end_rehearsal);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::live::MobaEngine;
    use crate::games::moba::witness;
    use jayzee_engine::adapter::load_native;

    const MATCH_TICKS: u32 = 48;

    fn engine_of(pack: &witness::Pack) -> Box<dyn Engine> {
        Box::new(MobaEngine::new(load_native(pack.image, pack.rules, 1024).expect("the pack loads")))
    }

    fn moba() -> Option<Box<dyn Engine>> {
        Some(engine_of(&witness::MOBA))
    }

    fn bota() -> Option<Box<dyn Engine>> {
        Some(engine_of(&witness::BOTA))
    }

    fn hashes_of_a_match(engine: Box<dyn Engine>) -> Vec<u64> {
        let mut page = Scratch::of(engine);
        page.open();
        let mut hashes = Vec::new();
        for tick in 0..MATCH_TICKS {
            let mut orders = Vec::new();
            orders_of_bots(page.engine.as_mut(), &page.terrain, &page.seats, &mut page.bots, &mut page.routes, tick, &mut orders);
            assert_eq!(advance(page.engine.as_mut(), &orders), None);
            hashes.push(page.engine.hash());
        }
        hashes
    }

    #[test]
    fn a_rehearsal_plays_one_part_a_frame_and_leaves_the_match_as_it_was() {
        for make in [moba as fn() -> Option<Box<dyn Engine>>, bota] {
            let alone = hashes_of_a_match(make().expect("an engine"));
            let own = make().expect("an engine");
            let untouched = own.hash();
            let mut world = World::new();
            world.insert_resource(EngineMaker(Box::new(make)));
            world.init_resource::<Rehearsal>();
            let mut schedule = Schedule::default();
            schedule.add_systems(rehearse);
            let (mut frames, mut played, mut ordered, mut heroes) = (0, 0, 0, 0);
            loop {
                schedule.run(&mut world);
                frames += 1;
                let Rehearsal::Playing(scratch) = world.resource::<Rehearsal>() else { break };
                let tick = scratch.engine.tick_number();
                assert!(tick <= played + 1, "{} ticks in one frame", tick - played);
                played = tick;
                ordered += scratch.orders.len();
                heroes += usize::from(scratch.engine.hud(PLAYER).hero.is_some());
                assert!(frames < 200, "the rehearsal does not end");
            }
            assert_eq!((played, frames), (TICKS, 2 + 3 * TICKS));
            assert!(ordered > 0 && heroes > 0, "bots gave {ordered} orders and {heroes} views had a hero");
            assert_eq!((own.tick_number(), own.hash()), (0, untouched));
            assert_eq!(hashes_of_a_match(own), alone);
        }
    }
}
