use std::time::Duration;

use bevy::prelude::*;
use jayzee_engine::adapter::load_native;
use jayzee_engine::bots::Bots;
use jayzee_world::lossy::{Profile, LOSSY, GOOD};

use super::chat_view::{ChatInbox, ChatOutbox};
use super::draft::drive_draft;
use super::lobby::{hero_at, Action, Lobby, OTHER_PACK};
use super::match_view::LocalSeat;
use super::plugin::*;
use super::seam::{Engine, EngineHandle, OutEvent, PlayerId, SeatKind, MAX_SEATS};
use crate::games::moba::live::MobaEngine;
use crate::games::moba::rules::Pack;
use crate::games::moba::witness;
use crate::net::foretold::Foretold;
use crate::net::frames::Frame;
use crate::net::transport::{room::Room, Net};

const HOST: u32 = 1;
const JOINER: u32 = 2;
const LATE: u32 = 3;
const STEP_MS: f64 = 62.5;
const SINGLE_DRAFT: u8 = 2;
const STEPS_MAX: u32 = 6000;

type Make = fn() -> Option<Box<dyn Engine>>;

fn engine_of(files: &witness::Pack) -> Option<Box<dyn Engine>> {
    Some(Box::new(MobaEngine::new(load_native(files.image, files.rules, 1024).ok()?)))
}

fn moba() -> Option<Box<dyn Engine>> {
    engine_of(&witness::MOBA)
}

fn bota() -> Option<Box<dyn Engine>> {
    engine_of(&witness::BOTA)
}

#[derive(Resource, Default)]
struct Playing(bool);

fn enter(lobby: Res<Lobby>, mut playing: ResMut<Playing>, mut engine: ResMut<EngineHandle>, mut terrain: ResMut<MatchTerrain>) {
    if lobby.started && !playing.0 {
        playing.0 = true;
        terrain.0 = engine.0.terrain();
        lobby.open_engine(engine.0.as_mut()).expect("the match opens");
    }
}

fn is_playing(playing: Res<Playing>) -> bool {
    playing.0
}

struct Page {
    world: World,
    schedule: Schedule,
}

impl Page {
    fn new(lobby: Lobby, room: &Room, peer: u32, make: Make) -> Page {
        let mut world = World::new();
        world.insert_resource(lobby);
        world.insert_resource(Net(Box::new(room.enter(peer))));
        world.insert_resource(Incarnation(u64::from(peer) * 1000));
        world.insert_resource(EngineHandle(make().expect("an engine")));
        world.insert_resource(EngineMaker(Box::new(make)));
        world.init_resource::<KnownHost>();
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
        world.init_resource::<Foretold>();
        world.init_resource::<NextState<AppState>>();
        world.init_resource::<Messages<GameOut>>();
        world.init_resource::<Time<Real>>();
        world.init_resource::<Time>();
        world.init_resource::<Playing>();
        let mut bind = Schedule::default();
        bind.add_systems(bind_pack);
        bind.run(&mut world);
        let mut schedule = Schedule::default();
        schedule.add_systems((net_in, lobby_net, drive_draft, super::bots_link::sync_bots, enter, match_tick.run_if(is_playing), net_out).chain());
        Page { world, schedule }
    }

    fn lobby(&self) -> &Lobby {
        self.world.resource::<Lobby>()
    }

    fn act(&mut self, action: Action) -> Result<(), &'static str> {
        self.world.resource_mut::<Lobby>().act(LOCAL_PEER, action)
    }

    fn engine(&self) -> &dyn Engine {
        self.world.resource::<EngineHandle>().0.as_ref()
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
}

struct Table {
    room: Room,
    now_ms: f64,
    pages: Vec<Page>,
}

impl Table {
    fn new(profile: Profile, host: Make) -> Table {
        let room = Room::new(21, profile);
        let mut lobby = Lobby::server();
        lobby.act(LOCAL_PEER, Action::Claim(0)).expect("the host takes the first seat");
        lobby.local_seat = Some(0);
        lobby.mark_world_ready();
        let pages = vec![Page::new(lobby, &room, HOST, host)];
        Table { room, now_ms: 0.0, pages }
    }

    fn join(&mut self, peer: u32, seat: Option<PlayerId>, make: Make) {
        let mut page = Page::new(Lobby::joiner(), &self.room, peer, make);
        if let Some(seat) = seat {
            page.act(Action::Claim(seat)).expect("the claim is kept");
        }
        self.pages.push(page);
    }

    fn step(&mut self) {
        self.now_ms += STEP_MS;
        self.room.at(self.now_ms);
        let step = Duration::from_secs_f64(STEP_MS / 1000.0);
        for page in &mut self.pages {
            page.world.resource_mut::<Time<Real>>().advance_by(step);
            page.world.resource_mut::<Time>().advance_by(step);
            page.schedule.run(&mut page.world);
        }
    }

    fn until(&mut self, what: &str, mut done: impl FnMut(&[Page]) -> bool) {
        for _ in 0..STEPS_MAX {
            if done(&self.pages) {
                return;
            }
            self.step();
        }
        let states: Vec<(u32, &HashCheck, &LobbyNet)> = self.pages.iter().map(|page| (page.engine().tick_number(), page.world.resource::<HashCheck>(), page.world.resource::<LobbyNet>())).collect();
        panic!("{what}: not reached after {STEPS_MAX} steps, pages {states:?}");
    }

    fn meet(&mut self) {
        self.pages[0].world.resource_mut::<SimPaused>().0 = true;
        self.until("every page reaches the host's tick", |pages| pages.iter().all(|page| page.engine().tick_number() == pages[0].engine().tick_number()));
        let hashes: Vec<u64> = self.pages.iter().map(|page| page.engine().hash()).collect();
        assert!(hashes.iter().all(|hash| *hash == hashes[0]), "hashes {hashes:x?}");
        assert!(self.pages.iter().all(|page| page.world.resource::<HashCheck>().mismatches == 0));
        self.pages[0].world.resource_mut::<SimPaused>().0 = false;
    }
}

#[test]
fn two_bota_pages_draft_start_and_play_and_a_late_page_replays_the_same_match() {
    let mut table = Table::new(LOSSY, bota);
    table.join(JOINER, Some(1), bota);
    assert!(table.pages.iter().all(|page| page.lobby().pack() == Pack::Bota), "each page takes the hero list of its engine");
    table.until("the joiner has its seat", |pages| pages[1].lobby().local_seat == Some(1));
    for action in [Action::FillBots, Action::Mode(SINGLE_DRAFT), Action::Start] {
        table.pages[0].act(action).expect("the lobby takes the action");
    }
    table.until("the joiner sees the draft", |pages| pages[1].lobby().drafting);
    for page in &mut table.pages {
        let seat = page.lobby().local_seat.expect("a seat");
        let offered = page.lobby().pickable(seat);
        assert!(!offered.is_empty() && offered.iter().all(|&hero| hero_at(Pack::Bota, hero + 1).is_some()), "{offered:?}");
        page.act(Action::Pick(offered[0])).expect("an offered hero");
    }
    table.until("the draft settles on both pages", |pages| pages.iter().all(|page| !page.lobby().drafting));
    table.pages[0].act(Action::Start).expect("the match starts");
    table.until("both pages play", |pages| pages.iter().all(|page| page.engine().tick_number() > 200));
    table.meet();
    table.join(LATE, None, bota);
    table.until("the late page plays along", |pages| pages[2].engine().tick_number() + 64 > pages[0].engine().tick_number());
    table.meet();
    let host = table.pages[0].lobby().assigned;
    for page in &table.pages {
        assert_eq!(page.lobby().assigned, host);
    }
    table.pages[0].engine().hud(0);
    for _ in 0..4 {
        table.step();
    }
    let rows = table.pages[0].engine().hud(0).scoreboard;
    assert_eq!(rows.len(), MAX_SEATS);
    for row in rows {
        assert_eq!(Some(row.hero.as_str()), hero_at(Pack::Bota, host[usize::from(row.seat)]), "seat {}", row.seat);
    }
}

#[test]
fn a_moba_page_is_refused_by_a_bota_room_and_says_so() {
    let mut table = Table::new(GOOD, bota);
    table.join(JOINER, Some(1), moba);
    table.until("the page refuses the room", |pages| pages[1].lobby().refused_host.is_some());
    for _ in 0..300 {
        table.step();
    }
    assert_eq!(table.pages[0].lobby().seats[1].kind, SeatKind::Empty, "the page takes no seat");
    assert_eq!(table.pages[1].world.resource::<LobbyNet>().last_error.as_deref(), Some(OTHER_PACK));
    let told = table.pages[1].told();
    assert_eq!(told.iter().filter(|text| text.contains("BOTA")).count(), 1, "{told:?}");
}

#[test]
fn an_action_that_means_another_hero_list_is_refused_by_the_host() {
    let mut table = Table::new(GOOD, bota);
    table.join(JOINER, Some(1), bota);
    table.until("the joiner has its seat", |pages| pages[1].lobby().local_seat == Some(1) && pages[1].lobby().pending_claim.is_none());
    let mut body = vec![LOBBY_ACTION_TAG, Pack::Moba.code()];
    body.extend(Action::Pick(5).encode());
    table.pages[1].world.resource_mut::<Net>().send_frame_to(HOST, &Frame::Lobby { body });
    for _ in 0..40 {
        table.step();
    }
    assert_eq!(table.pages[0].lobby().assigned[1], 0);
    assert_eq!(table.pages[0].world.resource::<LobbyNet>().refused, 1);
    table.pages[1].act(Action::Pick(5)).expect("the page sends its own pick");
    table.until("the pick arrives", |pages| pages[0].lobby().assigned[1] == 6);
}
