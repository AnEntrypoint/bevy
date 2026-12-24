use std::time::Duration;

use bevy::prelude::*;
use jayzee_engine::bots::Bots;
use jayzee_world::hash;
use jayzee_world::lossy::{Profile, AWFUL, FLAP, GOOD, LOSSY, MEASURED};

use super::client::CatchingUp;
use super::frames::{encode, Frame, WireOrder, GAME_PROTOCOL, ROLE_HOST};
use super::host::{ABSENT_TICKS_MAX, STAYS_TICKS};
use super::transport::{room::Room, Net, Transport};
use crate::games::moba::action::{self, RuleAction};
use crate::games::moba::live::MobaEngine;
use crate::shell::chat_view::{ChatInbox, ChatOutbox};
use crate::shell::lobby::{Action, Lobby};
use crate::shell::match_view::LocalSeat;
use crate::shell::plugin::*;
use crate::shell::seam::{Engine, EngineHandle, HeroHud, HudView, Order, OutEvent, PlayerId, SeatKind, UnitView, ACT_BUY, ACT_CAST, ORDER_MOVE, ORDER_STOP};

const HOST: u32 = 1;
const STEP_MS: f64 = 62.5;

#[derive(Clone)]
struct Toy {
    ticks: u32,
    state: u64,
    left: [bool; 10],
}

impl Toy {
    fn mix(&mut self, words: &[i64]) {
        let bytes: Vec<u8> = self.state.to_le_bytes().into_iter().chain(words.iter().flat_map(|word| word.to_le_bytes())).collect();
        self.state = hash::of(&bytes);
    }
}

impl Engine for Toy {
    fn tick(&mut self, accepted: &[Order]) -> Result<(), String> {
        for order in accepted {
            match action::decode(order) {
                Some(RuleAction::PeerLeft { player }) => self.left[usize::from(player)] = true,
                Some(RuleAction::PeerBack { player }) => self.left[usize::from(player)] = false,
                _ => {}
            }
            self.mix(&[order.player.into(), order.unit.into(), order.kind.into(), order.x.into(), order.y.into(), order.aux.into()]);
        }
        self.ticks += 1;
        self.mix(&[self.ticks.into()]);
        Ok(())
    }
    fn tick_number(&self) -> u32 {
        self.ticks
    }
    fn hash(&self) -> u64 {
        self.state
    }
    fn owner_of(&self, unit: u32) -> Option<PlayerId> {
        (unit < 10).then_some(unit as PlayerId)
    }
    fn hud(&self, seat: PlayerId) -> HudView {
        HudView { hero: Some(HeroHud { unit: seat.into(), ..HeroHud::default() }), ..HudView::default() }
    }
    fn status(&self, seat: PlayerId) -> String {
        if self.left[usize::from(seat)] { "left".to_owned() } else { "here".to_owned() }
    }
    fn open_match(&mut self, _: &[&str], calls: i64, _: &[(PlayerId, i64)]) -> Result<(), &'static str> {
        self.mix(&[calls]);
        Ok(())
    }
    fn seat_hero(&mut self, seat: PlayerId, hero: &str) -> bool {
        self.mix(&[seat.into(), hero.len() as i64]);
        true
    }
    fn view(&self, _: PlayerId) -> Vec<UnitView> {
        Vec::new()
    }
    fn units_of(&self, seat: PlayerId) -> Vec<u32> {
        vec![seat.into()]
    }
    fn bot_orders(&mut self, _: &mut Bots, _: u32) -> Vec<Order> {
        (0..10).map(|seat| Order::new(seat, seat.into(), ORDER_STOP, 0, 0)).collect()
    }
}

fn toy() -> Option<Box<dyn Engine>> {
    Some(Box::new(Toy { ticks: 0, state: 7, left: [false; 10] }))
}

fn moba() -> Option<Box<dyn Engine>> {
    let image = include_bytes!("../../testdata/moba/moba.osdt");
    let rules = include_str!("../../testdata/moba/attr_rules.txt");
    Some(Box::new(MobaEngine::new(jayzee_engine::adapter::load_native(image, rules, 1024).ok()?)))
}

type Make = fn() -> Option<Box<dyn Engine>>;

#[derive(Resource, Default)]
struct Playing(bool);

fn enter(lobby: Res<Lobby>, mut playing: ResMut<Playing>, mut engine: ResMut<EngineHandle>) {
    if lobby.started && !playing.0 {
        playing.0 = true;
        lobby.open_engine(engine.0.as_mut()).expect("the match opens");
    }
}

fn is_playing(playing: Res<Playing>) -> bool {
    playing.0
}

const TICKS_PER_FRAME_MAX: u32 = 80;

struct Page {
    world: World,
    before: Schedule,
    tick: Schedule,
    after: Schedule,
    steps_per_frame: u32,
    waited: u32,
}

impl Page {
    fn new(lobby: Lobby, end: impl Transport, life: u64, make: Make) -> Page {
        let mut world = World::new();
        world.insert_resource(lobby);
        world.insert_resource(Net(Box::new(end)));
        world.insert_resource(Incarnation(life * 1000));
        world.init_resource::<KnownHost>();
        world.insert_resource(EngineHandle(make().expect("an engine")));
        world.insert_resource(EngineMaker(Box::new(make)));
        world.init_resource::<Outbox>();
        world.init_resource::<HashCheck>();
        world.init_resource::<LobbyNet>();
        world.init_resource::<Bots>();
        world.init_resource::<BotRoutes>();
        world.init_resource::<SimPaused>();
        world.init_resource::<Links>();
        world.init_resource::<MatchTerrain>();
        world.init_resource::<Replay>();
        world.init_resource::<ChatOutbox>();
        world.init_resource::<ChatInbox>();
        world.init_resource::<LocalSeat>();
        world.init_resource::<super::foretold::Foretold>();
        world.init_resource::<NextState<AppState>>();
        world.init_resource::<Messages<GameOut>>();
        world.init_resource::<Time<Real>>();
        world.init_resource::<Playing>();
        let [mut before, mut tick, mut after] = [(); 3].map(|()| Schedule::default());
        before.add_systems((net_in, lobby_net, enter).chain());
        tick.add_systems(match_tick.run_if(is_playing));
        after.add_systems(net_out);
        Page { world, before, tick, after, steps_per_frame: 1, waited: 0 }
    }

    fn host(room: &Room, peer: u32, make: Make) -> Page {
        let mut lobby = Lobby::server();
        lobby.act(LOCAL_PEER, Action::Claim(0)).expect("the host takes the first seat");
        lobby.mark_world_ready();
        Page::new(lobby, room.enter(peer), u64::from(peer), make)
    }

    fn joiner(room: &Room, peer: u32, life: u64, make: Make) -> Page {
        Page::new(Lobby::joiner(), room.enter(peer), life, make)
    }

    fn drawing_every(mut self, steps: u32) -> Page {
        self.steps_per_frame = steps;
        self
    }

    fn step(&mut self) {
        self.waited += 1;
        if self.waited < self.steps_per_frame {
            return;
        }
        let steps = std::mem::take(&mut self.waited);
        self.world.resource_mut::<Time<Real>>().advance_by(Duration::from_secs_f64(f64::from(steps) * STEP_MS / 1000.0));
        self.before.run(&mut self.world);
        for _ in 0..steps.min(TICKS_PER_FRAME_MAX) {
            self.tick.run(&mut self.world);
        }
        self.after.run(&mut self.world);
    }

    fn act(&mut self, action: Action) {
        self.world.resource_mut::<Lobby>().act(LOCAL_PEER, action).expect("the lobby takes the action");
    }

    fn engine(&self) -> &dyn Engine {
        self.world.resource::<EngineHandle>().0.as_ref()
    }

    fn check(&self) -> &HashCheck {
        self.world.resource::<HashCheck>()
    }

    fn seat(&self) -> Option<PlayerId> {
        self.world.resource::<Lobby>().local_seat
    }

    fn order(&mut self, seat: PlayerId, x: i32) {
        self.ask(seat, ORDER_MOVE, x);
    }

    fn ask(&mut self, seat: PlayerId, cmd: u8, x: i32) {
        let order = WireOrder { player: seat, cmd, unit: seat.into(), x, y: x ^ 5, aux: 0 };
        self.world.resource_mut::<Outbox>().0.push(order);
    }

    fn known_host(&self) -> Option<u32> {
        self.world.resource::<KnownHost>().0
    }

    fn told(&mut self) -> Vec<String> {
        let mut messages = self.world.resource_mut::<Messages<GameOut>>();
        messages
            .drain()
            .filter_map(|GameOut(event)| match event {
                OutEvent::Message { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    fn recorded(&self, seat: PlayerId, from: u32) -> Vec<(u8, i32)> {
        self.recorded_kinds(seat, from, &[ORDER_MOVE, ACT_CAST, ACT_BUY])
    }

    fn recorded_kinds(&self, seat: PlayerId, from: u32, kinds: &[u8]) -> Vec<(u8, i32)> {
        let bytes = &self.world.resource::<Replay>().0;
        let (mut at, mut found) = (0, Vec::new());
        while let Some((tick, orders, length)) = super::past::take_recorded(&bytes[at..]).expect("a whole recording") {
            let own = orders.iter().filter(|order| order.player == seat && kinds.contains(&order.cmd));
            found.extend(own.filter(|_| tick >= u64::from(from)).map(|order| (order.cmd, order.x)));
            at += length;
        }
        found
    }
}

struct Table {
    room: Room,
    now_ms: f64,
    pages: Vec<Page>,
}

impl Table {
    fn new(seed: u64, profile: Profile, joiners: u8, make: Make) -> Table {
        let room = Room::new(seed, profile);
        let mut pages = vec![Page::host(&room, HOST, make)];
        for seat in 1..=joiners {
            let mut page = Page::joiner(&room, HOST + u32::from(seat), 10 + u64::from(seat), make);
            page.act(Action::Claim(seat));
            pages.push(page);
        }
        let mut table = Table { room, now_ms: 0.0, pages };
        table.until("every claim is settled", |pages| pages[1..].iter().all(|page| page.seat().is_some()));
        table
    }

    fn started(seed: u64, profile: Profile, joiners: u8, make: Make) -> Table {
        let mut table = Table::new(seed, profile, joiners, make);
        table.pages[0].act(Action::Start);
        table
    }

    fn step(&mut self) {
        self.now_ms += STEP_MS;
        self.room.at(self.now_ms);
        for page in &mut self.pages {
            page.step();
        }
    }

    fn play(&mut self, steps: u32) {
        for step in 0..steps {
            if step % 5 == 0 {
                for seat in 0..self.pages.len() {
                    self.pages[seat].order(seat as PlayerId, (step as i32) << 12);
                }
            }
            self.step();
        }
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&[Page]) -> bool) {
        for _ in 0..6000 {
            if done(&self.pages) {
                return;
            }
            self.step();
        }
        let states: Vec<(u32, &HashCheck)> = self.pages.iter().map(|page| (page.engine().tick_number(), page.check())).collect();
        panic!("{what}: not reached after 6000 steps, pages {states:?}");
    }

    fn meet(&mut self) {
        self.pages[0].world.resource_mut::<SimPaused>().0 = true;
        self.until("every page reaches the host's tick", |pages| pages.iter().all(|page| page.engine().tick_number() == pages[0].engine().tick_number()));
        let hashes: Vec<u64> = self.pages.iter().map(|page| page.engine().hash()).collect();
        assert!(hashes.iter().all(|hash| *hash == hashes[0]), "hashes {hashes:x?}");
        let replays: Vec<&Vec<u8>> = self.pages.iter().map(|page| &page.world.resource::<Replay>().0).collect();
        assert!(replays.iter().all(|replay| *replay == replays[0]), "every page keeps the same recording");
        self.pages[0].world.resource_mut::<SimPaused>().0 = false;
    }
}

#[test]
fn pages_on_bad_links_play_the_same_match() {
    for (seed, profile) in [(1, GOOD), (2, LOSSY), (3, MEASURED), (4, AWFUL)] {
        let mut table = Table::started(seed, profile, 2, toy);
        table.play(600);
        table.meet();
        for page in &table.pages {
            assert_eq!(page.check().mismatches, 0);
            assert_eq!(page.check().refused, 0);
        }
        assert!(table.pages[1].check().checked >= 500);
        let recorded = &table.pages[0].world.resource::<Replay>().0;
        let (mut at, mut asked) = (0, [0; 3]);
        while let Some((_, orders, length)) = super::past::take_recorded(&recorded[at..]).expect("a whole recording") {
            for order in orders.iter().filter(|order| order.cmd == ORDER_MOVE) {
                asked[usize::from(order.player)] += 1;
            }
            at += length;
        }
        assert_eq!(asked[0], 120);
        assert!(asked[1] > 40 && asked[1] <= 120 && asked[2] <= 120, "each order counts once: {asked:?}");
    }
}

#[test]
fn the_real_rules_agree_across_a_lossy_link() {
    let mut table = Table::started(5, LOSSY, 1, moba);
    table.play(160);
    table.meet();
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn another_player_cannot_speak_for_the_host_or_report_someone_gone() {
    let mut table = Table::started(6, GOOD, 2, toy);
    table.play(100);
    let forged = [
        Frame::Hello { role: ROLE_HOST, seed: 99, protocol: GAME_PROTOCOL },
        Frame::Orders { tick: 101, orders: vec![WireOrder { player: 1, cmd: ORDER_MOVE, unit: 1, x: 666, y: 666, aux: 0 }] },
        Frame::Hash { tick: 101, hash: 1 },
        Frame::Lobby { body: vec![LOBBY_STATE_TAG, 0] },
    ];
    let mut net = table.pages[2].world.resource_mut::<Net>();
    for frame in &forged {
        net.0.send_to(HOST + 1, &encode(frame));
    }
    net.0.send_to(HOST, &encode(&Frame::Lobby { body: vec![0xE0] }));
    table.play(100);
    assert_eq!(table.pages[1].check().refused, 3);
    assert_eq!(table.pages[0].world.resource::<LobbyNet>().refused, 1);
    assert_eq!(table.pages[0].engine().status(2), "here");
    table.meet();
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn a_page_that_joins_at_tick_2000_reaches_the_hosts_hash() {
    let mut table = Table::started(7, MEASURED, 1, toy);
    table.play(2000);
    let late = Page::joiner(&table.room, 9, 40, toy);
    table.pages.push(late);
    table.until("the late page plays along", |pages| pages[2].engine().tick_number() + 64 > pages[0].engine().tick_number());
    table.meet();
    let check = table.pages[2].check();
    assert_eq!(check.mismatches, 0);
    assert!(check.checked >= 2000);
}

#[test]
fn a_page_with_very_long_frames_gains_on_a_host_that_draws_seldom_too() {
    for (joins_every, host_draws_every) in [(40, 16), (192, 16), (192, 240), (480, 80)] {
        let mut table = Table::started(27, GOOD, 1, toy);
        table.play(2000);
        table.pages[0].steps_per_frame = host_draws_every;
        let late = Page::joiner(&table.room, 9, 40, toy).drawing_every(joins_every);
        table.pages.push(late);
        table.until("the slow page plays along", |pages| pages[2].engine().tick_number() > 2000 && pages[2].engine().tick_number() + 2 * joins_every + 160 > pages[0].engine().tick_number());
        table.meet();
        assert_eq!(table.pages[2].check().mismatches, 0, "a frame every {joins_every} steps, the host's every {host_draws_every}");
    }
}

#[test]
fn a_page_whose_frames_become_very_long_still_follows_a_busy_match() {
    const LONG: u32 = 64;
    const ORDERS_PER_TICK: i32 = 3;
    let mut table = Table::started(8, GOOD, 1, toy);
    let mut behind = Vec::new();
    for step in 0..6000 {
        if step == 1600 {
            table.pages[1].steps_per_frame = LONG;
        }
        for order in 0..ORDERS_PER_TICK {
            table.pages[0].order(0, step * ORDERS_PER_TICK + order);
        }
        table.step();
        if step > 4000 {
            behind.push(table.pages[0].engine().tick_number() - table.pages[1].engine().tick_number());
        }
    }
    let most = behind.iter().max().expect("the match went on");
    assert!(*most < 6 * LONG, "{most} ticks behind");
    table.meet();
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn a_page_knows_how_far_it_is_from_the_first_part_of_the_history_on() {
    let mut table = Table::started(28, GOOD, 1, toy);
    table.play(2000);
    let mut late = Page::joiner(&table.room, 9, 40, toy);
    late.world.resource_mut::<SimPaused>().0 = true;
    table.pages.push(late);
    let far = |page: &Page| page.world.resource::<Links>().catching_up();
    table.until("the first part", |pages| matches!(far(&pages[2]), Some(CatchingUp::Behind { .. })));
    let Some(CatchingUp::Behind { at, until }) = far(&table.pages[2]) else { panic!("behind") };
    assert!(at == 0 && until >= 2000, "{at} of {until}");
    table.pages[2].world.resource_mut::<SimPaused>().0 = false;
    table.until("the late page plays along", |pages| far(&pages[2]).is_none());
    table.meet();
}

#[test]
fn a_reloaded_page_gets_its_seat_and_the_match_back() {
    let mut table = Table::started(8, LOSSY, 2, toy);
    table.play(300);
    let left = table.pages[0].engine().tick_number();
    table.room.leave(HOST + 1);
    table.pages.remove(1);
    table.until("the host tells everyone", |pages| pages[0].engine().status(1) == "left");
    for _ in 0..200 {
        table.step();
    }
    let back = Page::joiner(&table.room, HOST + 1, 50, toy);
    table.pages.insert(1, back);
    table.until("the seat is taken up again", |pages| pages[1].seat() == Some(1) && pages[0].engine().status(1) == "here");
    let resumed = table.pages[0].engine().tick_number();
    table.play(200);
    table.meet();
    let by_the_bot = |seat: PlayerId, from: u32| table.pages[0].recorded_kinds(seat, from, &[ORDER_STOP]).len();
    assert!(by_the_bot(1, left) > 100, "a bot plays the seat while its player is gone");
    assert_eq!((by_the_bot(1, 0), by_the_bot(1, resumed), by_the_bot(2, 0)), (by_the_bot(1, left), 0, 0), "and only then");
    assert_eq!(table.pages[1].engine().status(1), "here");
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn a_page_that_is_still_loading_has_returned_and_a_bot_plays_its_seat_until_it_is_ready() {
    let mut table = Table::started(21, LOSSY, 2, toy);
    table.play(300);
    table.room.leave(HOST + 1);
    table.pages.remove(1);
    table.until("the host tells everyone", |pages| pages[0].engine().status(1) == "left");
    let end = table.room.enter(HOST + 1);
    table.until("the open link counts as a return", |pages| pages[0].engine().status(1) == "here");
    let linked = table.pages[0].engine().tick_number();
    for _ in 0..400 {
        table.step();
    }
    assert_eq!(table.pages[0].engine().status(1), "here");
    table.pages.insert(1, Page::new(Lobby::joiner(), end, 50, toy));
    table.until("the seat is taken up again", |pages| pages[1].seat() == Some(1));
    let resumed = table.pages[0].engine().tick_number();
    table.play(200);
    table.meet();
    let by_the_bot = |from: u32| table.pages[0].recorded_kinds(1, from, &[ORDER_STOP]).len();
    assert!(by_the_bot(linked) > 100, "a bot plays the seat while the page loads");
    assert_eq!(by_the_bot(resumed), 0, "and only until the page is ready");
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn a_page_that_never_finishes_loading_is_told_as_gone_until_it_is_ready() {
    let mut table = Table::started(24, LOSSY, 2, toy);
    table.play(300);
    table.room.leave(HOST + 1);
    table.pages.remove(1);
    table.until("the host tells everyone", |pages| pages[0].engine().status(1) == "left");
    let left = table.pages[0].engine().tick_number();
    let end = table.room.enter(HOST + 1);
    table.until("the open link counts as a return", |pages| pages[0].engine().status(1) == "here");
    while table.pages[0].engine().tick_number() < left + ABSENT_TICKS_MAX - 64 {
        table.step();
    }
    assert_eq!(table.pages[0].engine().status(1), "here", "a slow page has its time");
    table.until("the time to load is over", |pages| pages.iter().all(|page| page.engine().status(1) == "left"));
    let ended = table.pages[0].engine().tick_number();
    assert!(ended <= left + ABSENT_TICKS_MAX + 64, "{ended} is late after {left}");
    table.meet();
    table.pages.insert(1, Page::new(Lobby::joiner(), end, 50, toy));
    table.until("a ready page is back", |pages| pages.iter().all(|page| page.engine().status(1) == "here"));
    table.meet();
    assert!(table.pages.iter().all(|page| page.check().mismatches == 0));
}

#[test]
fn a_page_that_reloads_over_and_over_does_not_start_its_time_to_load_again() {
    let mut table = Table::started(25, LOSSY, 2, toy);
    table.play(300);
    table.room.leave(HOST + 1);
    table.pages.remove(1);
    let left = table.pages[0].engine().tick_number();
    let mut ends = Vec::new();
    while table.pages[0].engine().tick_number() < left + ABSENT_TICKS_MAX + 64 {
        ends.push(table.room.enter(HOST + 1));
        for _ in 0..200 {
            table.step();
        }
        table.room.leave(HOST + 1);
        for _ in 0..40 {
            table.step();
        }
    }
    let _end = table.room.enter(HOST + 1);
    for _ in 0..400 {
        table.step();
        assert_eq!(table.pages[0].engine().status(1), "left", "an open link is no return any more");
    }
    table.meet();
    assert!(table.pages.iter().all(|page| page.engine().status(1) == "left" && page.check().mismatches == 0));
}

#[test]
fn only_a_stay_gives_a_player_the_time_to_load_back() {
    for (stay, status) in [(STAYS_TICKS / 2, "left"), (STAYS_TICKS + 64, "here")] {
        let mut table = Table::started(26, GOOD, 1, toy);
        table.play(300);
        table.room.leave(HOST + 1);
        table.pages.truncate(1);
        for _ in 0..ABSENT_TICKS_MAX + 64 {
            table.step();
        }
        let back = Page::joiner(&table.room, HOST + 1, 50, toy);
        table.pages.push(back);
        table.until("the ready page is back", |pages| pages[0].engine().status(1) == "here");
        for _ in 0..stay {
            table.step();
        }
        table.meet();
        table.room.leave(HOST + 1);
        table.pages.truncate(1);
        table.until("the host tells everyone", |pages| pages[0].engine().status(1) == "left");
        let _end = table.room.enter(HOST + 1);
        for _ in 0..200 {
            table.step();
        }
        assert_eq!(table.pages[0].engine().status(1), status, "after a stay of {stay} ticks");
    }
}

#[test]
fn a_guest_that_asks_for_the_match_before_the_host_opened_it_is_not_refused() {
    let mut table = Table::new(23, GOOD, 1, toy);
    for _ in 0..60 {
        table.step();
    }
    table.pages[1].world.resource_mut::<Net>().0.send_to(HOST, &encode(&Frame::Want { from: 0, id: 900, fresh: true }));
    for _ in 0..60 {
        table.step();
    }
    let told = table.pages[0].world.resource::<LobbyNet>();
    assert_eq!((told.refused, told.last_error.as_deref()), (0, None));
}

#[test]
fn a_player_who_leaves_the_lobby_frees_the_seat_and_a_reloaded_page_gets_it_back() {
    let mut table = Table::new(31, LOSSY, 2, toy);
    let host_seat = |pages: &[Page], seat: usize| pages[0].world.resource::<Lobby>().seats[seat].kind;
    table.room.leave(HOST + 1);
    table.pages.remove(1);
    table.until("the host frees the seat", |pages| host_seat(pages, 1) == SeatKind::Empty);
    assert_eq!(host_seat(&table.pages, 2), SeatKind::Human);
    table.pages[0].act(Action::FillBots);
    let back = Page::joiner(&table.room, HOST + 1, 50, toy);
    table.pages.insert(1, back);
    table.until("the same player has the seat again", |pages| pages[1].seat() == Some(1));
    assert_eq!(host_seat(&table.pages, 1), SeatKind::Human);
    table.pages[1].act(Action::Leave);
    table.until("a player can leave the seat", |pages| pages[1].seat().is_none() && host_seat(pages, 1) == SeatKind::Empty);
    table.pages[1].act(Action::Claim(3));
    table.until("and take the place of a bot", |pages| pages[1].seat() == Some(3) && host_seat(pages, 3) == SeatKind::Human);
    table.pages[0].act(Action::Start);
    table.until("the match runs", |pages| pages.iter().all(|page| page.engine().tick_number() > 50));
    table.meet();
}

#[test]
fn a_link_that_breaks_and_heals_continues_without_a_lost_tick() {
    let mut table = Table::started(9, LOSSY, 1, toy);
    table.play(200);
    table.room.cut(HOST, HOST + 1);
    let stopped = table.pages[1].engine().tick_number();
    for _ in 0..1500 {
        table.step();
    }
    assert!(table.pages[1].engine().tick_number() < stopped + 64, "missing ticks are waited for, not played as empty ones");
    table.room.mend(HOST, HOST + 1);
    table.play(100);
    table.meet();
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn a_welcome_of_the_replaced_link_does_not_silence_a_page_that_draws_seldom() {
    let mut table = Table::started(29, GOOD, 1, toy);
    table.play(200);
    table.pages[1].steps_per_frame = 40;
    table.pages[1].waited = 0;
    table.room.cut(HOST, HOST + 1);
    table.room.mend(HOST, HOST + 1);
    table.pages[0].world.resource_mut::<Net>().send_frame_to(HOST + 1, &Frame::Welcome { peer: HOST + 1, session: u64::from(HOST) * 1000, live: true });
    let cut = table.pages[0].engine().tick_number();
    table.until("the page plays on", |pages| pages[1].engine().tick_number() > cut + 200);
    table.pages[1].steps_per_frame = 1;
    table.meet();
    assert_eq!(table.pages[1].check().mismatches, 0);
}

#[test]
fn a_page_that_computed_a_different_match_replays_the_hosts() {
    let mut table = Table::started(10, LOSSY, 1, toy);
    table.play(300);
    let ticks = table.pages[1].engine().tick_number();
    table.pages[1].world.resource_mut::<EngineHandle>().0 = Box::new(Toy { ticks, state: 1, left: [false; 10] });
    table.play(400);
    table.meet();
    assert_eq!(table.pages[1].check().mismatches, 1, "one divergence counts once");
}

#[test]
fn a_room_keeps_its_known_host_and_a_change_is_told() {
    let room = Room::new(11, GOOD);
    let impostor = Page::host(&room, 5, toy);
    let mut joiner = Page::joiner(&room, 2, 20, toy);
    joiner.world.resource_mut::<KnownHost>().0 = Some(HOST);
    joiner.act(Action::Claim(1));
    let mut table = Table { room, now_ms: 0.0, pages: vec![joiner, impostor] };
    for _ in 0..100 {
        table.step();
    }
    assert_eq!(table.pages[0].known_host(), Some(HOST));
    assert_eq!(table.pages[0].seat(), None, "nothing the other page says is taken");
    let told = table.pages[0].told();
    assert_eq!(told.len(), 1, "the claim is told once: {told:?}");

    let host = Page::host(&table.room, HOST, toy);
    table.pages.push(host);
    table.until("the known host seats the player", |pages| pages[0].seat() == Some(1));
    assert_eq!(table.pages[0].known_host(), Some(HOST));
    assert!(table.pages[0].told().is_empty());

    table.room.leave(HOST);
    table.pages.pop();
    for _ in 0..400 {
        table.step();
    }
    assert_eq!(table.pages[0].known_host(), Some(HOST), "the known host has time to come back");
    table.pages[0].told();
    table.until("the other host is taken after the grace time", |pages| pages[0].known_host() == Some(5));
    assert!(table.pages[0].told().iter().any(|text| text.contains("Another player hosts it now")));
}

#[test]
fn a_running_match_is_never_handed_to_another_host() {
    let mut table = Table::started(12, GOOD, 1, toy);
    table.play(100);
    let impostor = Page::host(&table.room, 5, toy);
    table.pages.push(impostor);
    for _ in 0..100 {
        table.step();
    }
    assert!(table.pages[1].told().is_empty(), "a claim beside a connected host is ignored");
    table.room.leave(HOST);
    table.pages.remove(0);
    for _ in 0..700 {
        table.step();
    }
    assert_eq!(table.pages[0].known_host(), Some(HOST));
    assert!(table.pages[0].told().iter().any(|text| text.contains("reload the page")));
}

#[test]
fn orders_given_during_a_cut_do_not_fire_late() {
    let mut table = Table::started(13, GOOD, 1, toy);
    table.play(100);
    table.pages[1].told();
    let from = table.pages[0].engine().tick_number();
    table.room.cut(HOST, HOST + 1);
    for step in 0..160 {
        table.pages[1].order(1, step);
        if step == 10 {
            table.pages[1].ask(1, ACT_CAST, 3);
            table.pages[1].ask(1, ACT_BUY, 4);
        }
        table.step();
    }
    table.room.mend(HOST, HOST + 1);
    for _ in 0..100 {
        table.step();
    }
    table.meet();
    assert_eq!(table.pages[0].recorded(1, from), vec![(ACT_BUY, 4), (ORDER_MOVE, 159)]);
    assert!(table.pages[1].told().iter().any(|text| text.contains("dropped")));
}

#[test]
fn orders_lost_in_a_silent_cut_do_not_fire_late() {
    let mut table = Table::started(14, FLAP, 1, toy);
    while table.now_ms < 50_500.0 {
        table.step();
    }
    let from = table.pages[0].engine().tick_number();
    for step in 0..140 {
        table.pages[1].order(1, step);
        if step == 5 {
            table.pages[1].ask(1, ACT_CAST, 3);
        }
        table.step();
    }
    for _ in 0..400 {
        table.step();
    }
    table.meet();
    let recorded = table.pages[0].recorded(1, from);
    assert_eq!(recorded.last(), Some(&(ORDER_MOVE, 139)));
    assert!(recorded.iter().all(|&(cmd, x)| cmd == ORDER_MOVE && x >= 100), "late orders ran: {recorded:?}");
}

#[test]
fn a_slow_but_steady_link_keeps_its_casts() {
    let slow = Profile { delay_ms: 2500.0, jitter_ms: 50.0, ..GOOD };
    let mut table = Table::started(15, slow, 1, toy);
    for step in 0..600 {
        if step >= 200 && step % 40 == 0 {
            table.pages[1].ask(1, ACT_CAST, step);
        }
        table.step();
    }
    for _ in 0..300 {
        table.step();
    }
    table.meet();
    let casts = table.pages[0].recorded(1, 0);
    assert_eq!(casts, (200..600).step_by(40).map(|step| (ACT_CAST, step)).collect::<Vec<_>>());
}
