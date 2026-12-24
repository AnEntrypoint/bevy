use std::collections::BTreeSet;
use std::time::Duration;

use bevy::platform::time::Instant;
use bevy::prelude::*;

use super::chat_view::{ChatInbox, ChatLine, ChatOutbox};
use super::controls::Selection;
use super::lobby::{Action, Lobby, OTHER_PACK};
use super::panels::PageRequest;
use super::rules;
use super::seam::{Engine, EngineHandle, Order, OutEvent, PlayerId, Seat, SeatKind, Terrain};
use crate::net::client::{CatchingUp, ClientHeard, ClientLink};
use crate::net::follow::{advance, wire_of, BULK_TICKS};
use crate::net::foretold::Foretold;
use crate::net::frames::{Frame, WireOrder};
use crate::net::host::{HostHeard, HostLink};
use crate::net::past::record;
use crate::games::moba::rules::Pack;
use crate::net::transport::{Net, PeerChange};

pub const LOCAL_PEER: u32 = u32::MAX;

#[derive(States, Default, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AppState {
    #[default]
    Lobby,
    Match,
    Over,
}

#[derive(Resource, Default)]
pub struct Outbox(pub Vec<WireOrder>);

#[derive(Resource, Default, Debug)]
pub struct SimPaused(pub bool);

pub const LOBBY_ACTION_TAG: u8 = 0xA0;
pub const LOBBY_STATE_TAG: u8 = 0xF0;
pub const TICKS_PER_SECOND: f64 = 16.0;
const LOBBY_STATE_EVERY: u32 = 10;
const NET_NOTICE_SECONDS: f64 = 8.0;
const LOBBY_REPEAT_EVERY: u32 = 120;
const CLAIM_RESEND_EVERY: u32 = 30;
const FOLLOW_BUDGET: Duration = Duration::from_millis(8);
const CATCH_UP_BUDGET: Duration = Duration::from_millis(40);
const RESTING_CATCH_UP_BUDGET: Duration = Duration::from_millis(54);

#[derive(Resource, Clone, Copy, Debug)]
pub struct Incarnation(pub u64);

impl Default for Incarnation {
    fn default() -> Self {
        Incarnation(1000)
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KnownHost(pub Option<u32>);

#[derive(Resource)]
pub struct EngineMaker(pub Box<dyn Fn() -> Option<Box<dyn Engine>> + Send + Sync>);

#[derive(Resource, Default)]
pub struct Links {
    host: Option<HostLink>,
    client: Option<ClientLink>,
    chats: Vec<(u32, Vec<u8>)>,
    told_away: BTreeSet<u32>,
    lobby_due: Vec<u32>,
    lobby_told: Vec<u8>,
    frames: u32,
}

impl Links {
    pub fn catching_up(&self) -> Option<CatchingUp> {
        self.client.as_ref().and_then(ClientLink::catching_up)
    }
}

#[derive(Resource, Default, Debug)]
pub struct LobbyNet {
    pub frames: u32,
    pub refused: u32,
    pub last_error: Option<String>,
}

#[derive(Resource, Default)]
pub struct BotRoutes {
    pub paths: std::collections::BTreeMap<u32, Vec<(i32, i32)>>,
    pub targets: std::collections::BTreeMap<u32, (i32, i32)>,
    pub given: std::collections::BTreeMap<u32, (u32, Order)>,
    pub learnt: std::collections::BTreeMap<u32, (u32, i32)>,
}

#[derive(Message)]
pub struct GameOut(pub OutEvent);

#[derive(Resource, Default)]
pub struct MatchTerrain(pub Terrain);

#[derive(Resource, Default)]
pub struct Replay(pub Vec<u8>);

pub fn playing(state: Res<State<AppState>>) -> bool {
    *state.get() != AppState::Lobby
}

fn keys_are_free(panels: Option<Res<super::panels::PanelState>>) -> bool {
    panels.is_none_or(|panels| !panels.typing())
}

pub fn keep_match_terrain(engine: Res<EngineHandle>, mut terrain: ResMut<MatchTerrain>, mut replay: ResMut<Replay>) {
    terrain.0 = engine.0.terrain();
    replay.0.clear();
}

#[derive(Resource, Default, PartialEq)]
pub struct FirstFrame(bool);

fn begin_first_frame(mut first: ResMut<FirstFrame>) {
    first.0 = true;
}

fn end_first_frame(mut first: ResMut<FirstFrame>) {
    first.set_if_neq(FirstFrame(false));
}

pub fn past_the_first_frame(first: Res<FirstFrame>) -> bool {
    !first.0
}

fn ends_a_walk(kind: u8) -> bool {
    use super::seam::{ACT_ATTACK, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_STOP};
    matches!(kind, ORDER_STOP | ORDER_ATTACK_MOVE | ORDER_HOLD | ACT_ATTACK | ACT_CAST | ACT_CAST_POINT | ACT_ITEM | ACT_ITEM_POINT)
}

fn path_between(terrain: &Terrain, from: (i32, i32), target: (i32, i32)) -> Option<Vec<(i32, i32)>> {
    use super::match_view::{nearest_reachable, open_path, walkable_near};
    let start = walkable_near(terrain, from.0, from.1)?;
    let goal = walkable_near(terrain, target.0, target.1).or_else(|| nearest_reachable(terrain, start, target))?;
    let mut path = open_path(terrain, start, goal)?;
    if start != from {
        path.insert(0, start);
    }
    Some(path)
}

pub fn route_bot_orders(engine: &dyn super::seam::Engine, terrain: &Terrain, bots: &[PlayerId], orders: &mut Vec<Order>, routes: &mut BotRoutes) {
    use super::match_view::{around_structures, cell_centre_fixed};
    use super::seam::{Order as SeamOrder, ORDER_MOVE};
    if routes.paths.is_empty() && routes.targets.is_empty() && !orders.iter().any(|o| o.kind == ORDER_MOVE && bots.contains(&o.player)) {
        return;
    }
    let at: std::collections::BTreeMap<u32, (i32, i32, PlayerId)> = engine.scene_units().iter().map(|u| (u.id, (u.x.floor() as i32, u.y.floor() as i32, u.owner))).collect();
    let played = |unit: &u32| at.get(unit).is_some_and(|(_, _, owner)| bots.contains(owner));
    routes.targets.retain(|unit, _| played(unit));
    routes.paths.retain(|unit, _| played(unit));
    let mut ground: Option<Terrain> = None;
    for order in orders.iter_mut() {
        if !bots.contains(&order.player) {
            continue;
        }
        if ends_a_walk(order.kind) {
            routes.paths.remove(&order.unit);
            routes.targets.remove(&order.unit);
        }
        if order.kind != ORDER_MOVE {
            continue;
        }
        let Some(&(x, y, _)) = at.get(&order.unit) else { continue };
        let target = (order.x >> 16, order.y >> 16);
        if routes.targets.get(&order.unit) == Some(&target) {
            if let Some(next) = routes.paths.get(&order.unit).and_then(|p| p.first().copied()) {
                let (fx, fy) = cell_centre_fixed(next);
                order.x = fx;
                order.y = fy;
            }
            continue;
        }
        routes.targets.insert(order.unit, target);
        let ground = ground.get_or_insert_with(|| around_structures(engine, terrain));
        match path_between(ground, (x, y), target).or_else(|| path_between(terrain, (x, y), target)) {
            Some(path) if path.len() > 1 => {
                let (fx, fy) = cell_centre_fixed(path[0]);
                order.x = fx;
                order.y = fy;
                routes.paths.insert(order.unit, path);
            }
            _ => {
                routes.paths.remove(&order.unit);
            }
        }
    }
    let ordered: std::collections::BTreeSet<u32> = orders.iter().filter(|o| o.kind == ORDER_MOVE || ends_a_walk(o.kind)).map(|o| o.unit).collect();
    let mut steps: Vec<SeamOrder> = Vec::new();
    routes.paths.retain(|unit, path| {
        let Some(&(x, y, owner)) = at.get(unit) else { return false };
        while path.first().is_some_and(|&c| c == (x, y)) {
            path.remove(0);
        }
        match path.first() {
            Some(&next) => {
                if !ordered.contains(unit) {
                    let (fx, fy) = cell_centre_fixed(next);
                    steps.push(SeamOrder::new(owner, *unit, ORDER_MOVE, fx, fy));
                }
                true
            }
            None => false,
        }
    });
    orders.extend(steps);
}

const WALK_AGAIN_TICKS: u32 = 64;
const ATTACK_AGAIN_TICKS: u32 = 16;
const LEARN_AGAIN_TICKS: u32 = 320;

fn still_carries(engine: &dyn Engine, order: &Order) -> bool {
    use super::seam::{ACT_ATTACK, ORDER_HOLD, ORDER_MOVE, ORDER_STOP};
    let Some(state) = engine.order_of(order.unit) else { return false };
    let aims_there = (state.tx, state.ty) == (order.x >> 16, order.y >> 16);
    match order.kind {
        ORDER_MOVE => aims_there && !state.attacking && (state.kind == ORDER_STOP || (state.kind == ORDER_MOVE && !state.blocked)),
        ACT_ATTACK => state.attacking && !matches!(state.kind, ORDER_STOP | ORDER_HOLD),
        _ => false,
    }
}

pub fn skip_carried_orders(engine: &dyn Engine, bots: &[PlayerId], orders: &mut Vec<Order>, routes: &mut BotRoutes, tick: u32) {
    use super::seam::{ACT_ATTACK, ACT_SKILL, ORDER_MOVE};
    let BotRoutes { given, learnt, .. } = routes;
    orders.retain(|order| {
        if !bots.contains(&order.player) {
            return true;
        }
        if order.kind == ACT_SKILL {
            let grown = engine.hp_max(order.unit);
            let waits = learnt.get(&order.unit).is_some_and(|&(at, most)| at != tick && most == grown && tick.wrapping_sub(at) < LEARN_AGAIN_TICKS);
            if !waits {
                learnt.insert(order.unit, (tick, grown));
            }
            return !waits;
        }
        if order.kind != ORDER_MOVE && !ends_a_walk(order.kind) {
            return true;
        }
        let again = if order.kind == ACT_ATTACK { ATTACK_AGAIN_TICKS } else { WALK_AGAIN_TICKS };
        let known = given.get(&order.unit).is_some_and(|(at, last)| last == order && tick.wrapping_sub(*at) < again);
        if known && still_carries(engine, order) {
            return false;
        }
        given.insert(order.unit, (tick, *order));
        true
    });
}

pub fn orders_of_bots(engine: &mut dyn Engine, terrain: &Terrain, seats: &[PlayerId], bots: &mut jayzee_engine::bots::Bots, routes: &mut BotRoutes, tick: u32, accepted: &mut Vec<Order>) {
    bots.sync(seats);
    accepted.extend(rules::host_bot_orders(seats, engine, bots, tick));
    route_bot_orders(engine, terrain, seats, accepted, routes);
    skip_carried_orders(engine, seats, accepted, routes, tick);
}

#[derive(Resource, Default, Debug)]
pub struct HashCheck {
    pub checked: u32,
    pub mismatches: u32,
    pub refused: u32,
    pub last_hash: u64,
    pub last_error: Option<String>,
}

const LONGEST_CATCH_UP: Duration = Duration::from_secs(5);

fn keep_real_time_between_slow_frames(time: Option<ResMut<Time<Virtual>>>) {
    if let Some(mut time) = time {
        time.set_max_delta(LONGEST_CATCH_UP);
    }
}

fn catch_up_budget(frame: Duration, picture_rests: bool) -> Duration {
    let budget = if picture_rests { RESTING_CATCH_UP_BUDGET } else { CATCH_UP_BUDGET };
    budget.mul_f64(frame.div_duration_f64(LONGEST_CATCH_UP).max(1.0))
}

pub struct ShellPlugin;

impl Plugin for ShellPlugin {
    fn build(&self, app: &mut App) {
        app.init_state::<AppState>()
            .insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND))
            .init_resource::<Outbox>()
            .init_resource::<super::editor_view::Editor>()
            .init_resource::<HashCheck>()
            .init_resource::<Selection>()
            .init_resource::<SimPaused>()
            .init_resource::<BotRoutes>()
            .init_resource::<jayzee_engine::bots::Bots>()
            .init_resource::<Incarnation>()
            .init_resource::<KnownHost>()
            .init_resource::<Links>()
            .init_resource::<Foretold>()
            .init_resource::<LobbyNet>()
            .init_resource::<MatchTerrain>()
            .init_resource::<FirstFrame>()
            .init_resource::<super::match_view::LocalSeat>()
            .init_resource::<Replay>()
            .init_resource::<ChatInbox>()
            .init_resource::<ChatOutbox>()
            .add_message::<GameOut>()
            .add_plugins(super::rehearsal::RehearsalPlugin)
            .add_systems(Startup, (bind_pack, keep_real_time_between_slow_frames))
            .add_systems(OnEnter(AppState::Match), (keep_match_terrain, begin_first_frame))
            .add_systems(Last, end_first_frame)
            .add_systems(PreUpdate, net_in)
            .add_systems(PostUpdate, net_out)
            .add_systems(Update, lobby_net.run_if(in_state(AppState::Lobby)))
            .add_systems(Update, super::draft::drive_draft.after(lobby_net))
            .add_systems(Update, (super::editor_view::editor_toggle, super::editor_view::editor_input).run_if(in_state(AppState::Lobby)).run_if(keys_are_free))
            .add_systems(FixedUpdate, match_tick.run_if(playing).run_if(past_the_first_frame));
    }
}

pub(crate) fn bind_pack(engine: Option<Res<EngineHandle>>, mut lobby: ResMut<Lobby>) {
    let Some(engine) = engine else { return };
    let pack = Pack::of_roster(engine.0.roster());
    if lobby.pack() != pack {
        lobby.play_pack(pack);
    }
}

pub(crate) fn net_in(
    mut lobby: ResMut<Lobby>,
    mut links: ResMut<Links>,
    mut net: ResMut<Net>,
    mut stats: ResMut<LobbyNet>,
    mut check: ResMut<HashCheck>,
    mut inbox: ResMut<ChatInbox>,
    replay: Res<Replay>,
    incarnation: Res<Incarnation>,
    page: Option<ResMut<PageRequest>>,
    time: Res<Time<Real>>,
    mut known: ResMut<KnownHost>,
    mut out: MessageWriter<GameOut>,
    engine: Option<Res<EngineHandle>>,
) {
    let now_ms = time.elapsed_secs_f64() * 1000.0;
    let changes = net.0.changes();
    let frames = net.drain_frames();
    if lobby.is_server() {
        host_in(&mut lobby, &mut links, &mut net, &mut stats, &mut check, &replay.0, engine.as_deref(), incarnation.0, now_ms, changes, frames);
        return;
    }
    let link = links.client.get_or_insert_with(|| ClientLink::new(incarnation.0).remember(known.0));
    let mut heard = ClientHeard::default();
    for change in changes {
        link.change(change, now_ms);
    }
    for (peer, frame) in frames {
        link.receive(peer, frame, now_ms, &mut heard);
    }
    if link.host().is_some() && link.host() != known.0 {
        known.0 = link.host();
    }
    out.write_batch(heard.notices.into_iter().map(|text| GameOut(OutEvent::Message { to: None, text, seconds: NET_NOTICE_SECONDS })));
    check.refused += heard.refused;
    if heard.error.is_some() {
        check.last_error = heard.error;
    }
    if let Some(peer) = heard.welcomed {
        lobby.set_own_peer(peer);
    }
    if let Some(engine) = engine.filter(|_| heard.live) {
        link.begin(u64::from(engine.0.tick_number()));
    }
    if heard.host_restarted {
        if link.follow().is_some() {
            if let Some(mut page) = page {
                page.play_again = true;
            }
        } else if let (Some(seat), None) = (lobby.local_seat, lobby.pending_claim) {
            stats.last_error = lobby.act(LOCAL_PEER, Action::Claim(seat)).err().map(str::to_owned);
        }
    }
    for body in heard.lobby {
        let adopted = match body.split_first() {
            Some((&LOBBY_STATE_TAG, state)) => lobby.adopt(state),
            _ => Err("a lobby frame that is not the lobby state"),
        };
        if let Err(why) = adopted {
            stats.last_error = Some(why.to_owned());
        }
    }
    for body in heard.chats {
        match ChatLine::decode(&body) {
            Ok(line) => inbox.0.push(line),
            Err(why) => check.last_error = Some(why.to_owned()),
        }
    }
}

fn host_in(
    lobby: &mut ResMut<Lobby>,
    links: &mut Links,
    net: &mut Net,
    stats: &mut LobbyNet,
    check: &mut HashCheck,
    replay: &[u8],
    engine: Option<&EngineHandle>,
    session: u64,
    now_ms: f64,
    changes: Vec<PeerChange>,
    frames: Vec<(u32, Result<Frame, String>)>,
) {
    let link = links.host.get_or_insert_with(|| HostLink::new(session));
    let mut heard = HostHeard::default();
    let mut closed = BTreeSet::new();
    for change in changes {
        match change {
            PeerChange::Open(peer) => closed.remove(&peer),
            PeerChange::Closed(peer) => closed.insert(peer),
        };
        link.change(change);
    }
    for peer in closed {
        lobby.peer_gone(peer);
    }
    for (peer, frame) in frames {
        if let Some(engine) = engine.filter(|_| link.lacks_hash_for(&frame)) {
            link.hashed(engine.0.hash());
        }
        link.receive(peer, frame, replay, now_ms, net, &mut heard);
    }
    stats.refused += heard.refused;
    if heard.error.is_some() {
        stats.last_error = heard.error;
    }
    for &peer in &heard.greeted {
        lobby.peer_back(peer);
    }
    links.lobby_due.extend(heard.greeted);
    if link.is_live() {
        check.refused += link.hold(heard.orders);
        links.chats.extend(heard.chats);
    }
    for (peer, body) in heard.actions {
        let done = match body.split_first() {
            Some((&LOBBY_ACTION_TAG, [pack, action @ ..])) if *pack == lobby.pack().code() => lobby.receive(peer, action),
            Some((&LOBBY_ACTION_TAG, [_, ..])) => Err(OTHER_PACK),
            _ => Err("a lobby frame that is not a player's action"),
        };
        if let Err(why) = done {
            stats.refused += 1;
            stats.last_error = Some(why.to_owned());
        }
    }
}

pub(crate) fn lobby_net(mut lobby: ResMut<Lobby>, mut stats: ResMut<LobbyNet>, mut next: ResMut<NextState<AppState>>) {
    stats.frames += 1;
    if stats.frames.is_multiple_of(CLAIM_RESEND_EVERY) {
        lobby.resend_claim();
    }
    if lobby.started {
        next.set(AppState::Match);
    }
}

fn share_lobby(lobby: &Lobby, links: &mut Links, net: &mut Net) {
    let Some(link) = &links.host else { return };
    links.frames = links.frames.wrapping_add(1);
    let starts = lobby.started && !link.is_live();
    let looks = starts || links.frames.is_multiple_of(LOBBY_STATE_EVERY);
    if !looks && links.lobby_due.is_empty() {
        return;
    }
    let mut body = vec![LOBBY_STATE_TAG];
    body.extend(lobby.encode());
    let repeats = !lobby.started && links.frames.is_multiple_of(LOBBY_REPEAT_EVERY);
    let to_all = looks && (repeats || body != links.lobby_told);
    let due = std::mem::take(&mut links.lobby_due);
    let peers: Vec<u32> = link.here().filter(|peer| to_all || due.contains(peer)).collect();
    if to_all {
        links.lobby_told.clone_from(&body);
    }
    let frame = Frame::Lobby { body };
    for peer in peers {
        net.send_frame_to(peer, &frame);
    }
}

pub(crate) fn net_out(
    time: Res<Time<Real>>,
    mut lobby: ResMut<Lobby>,
    mut links: ResMut<Links>,
    mut net: ResMut<Net>,
    mut outbox: ResMut<Outbox>,
    mut said: ResMut<ChatOutbox>,
    mut check: ResMut<HashCheck>,
    mut foretold: ResMut<Foretold>,
) {
    let now_ms = time.elapsed_secs_f64() * 1000.0;
    if lobby.is_server() {
        share_lobby(&lobby, &mut links, &mut net);
        if let Some(link) = &mut links.host {
            link.turn(now_ms, &mut net);
        }
        return;
    }
    let Some(link) = &mut links.client else { return };
    if let Some(host) = link.host() {
        if !lobby.outbox.is_empty() {
            let pack = lobby.pack().code();
            for action in lobby.take_outbox() {
                let mut body = vec![LOBBY_ACTION_TAG, pack];
                body.extend(action.encode());
                net.send_frame_to(host, &Frame::Lobby { body });
            }
        }
        if !said.0.is_empty() {
            for line in said.0.drain(..) {
                net.send_frame_to(host, &Frame::Chat { body: line.encode() });
            }
        }
    }
    if !foretold.is_empty() {
        foretold.expire(now_ms);
    }
    if link.follow().is_some() && !outbox.0.is_empty() {
        let orders = std::mem::take(&mut outbox.0);
        foretold.asked(&orders, now_ms);
        if !link.ask(&orders, now_ms) {
            check.last_error = Some("too many orders wait for the host and the oldest were dropped".to_owned());
        }
    }
    link.turn(now_ms, &mut net);
}

fn presence_orders(lobby: &Lobby, link: &HostLink, engine: &dyn Engine, told_away: &mut BTreeSet<u32>) -> Vec<Order> {
    let mut orders = Vec::new();
    for seat in lobby.seats.iter().filter(|seat| seat.kind == SeatKind::Human && seat.peer != LOCAL_PEER) {
        let away = !link.has_returned(seat.peer);
        if told_away.contains(&seat.peer) == away {
            continue;
        }
        let Some(order) = rules::presence_order(seat.peer, away, lobby, engine) else { continue };
        orders.push(order);
        if away {
            told_away.insert(seat.peer);
        } else {
            told_away.remove(&seat.peer);
        }
    }
    orders
}

fn seats_played_by_bots(lobby: &Lobby, link: &HostLink) -> Vec<PlayerId> {
    let by_a_bot = |seat: &Seat| seat.kind == SeatKind::Bot || (seat.kind == SeatKind::Human && seat.peer != LOCAL_PEER && !link.is_here(seat.peer));
    lobby.seats.iter().zip(0..).filter(|&(seat, _)| by_a_bot(seat)).map(|(_, player)| player).collect()
}

pub(crate) fn match_tick(
    lobby: Res<Lobby>,
    mut engine: ResMut<EngineHandle>,
    mut net: ResMut<Net>,
    mut outbox: ResMut<Outbox>,
    mut check: ResMut<HashCheck>,
    mut bots: ResMut<jayzee_engine::bots::Bots>,
    mut bot_routes: ResMut<BotRoutes>,
    paused: Res<SimPaused>,
    mut links: ResMut<Links>,
    terrain: Res<MatchTerrain>,
    mut replay: ResMut<Replay>,
    mut said: ResMut<ChatOutbox>,
    mut heard: ResMut<ChatInbox>,
    mut out: MessageWriter<GameOut>,
    seat: Res<super::match_view::LocalSeat>,
    (maker, mut foretold, incarnation, known, time): (Option<Res<EngineMaker>>, ResMut<Foretold>, Res<Incarnation>, Res<KnownHost>, Res<Time<Real>>),
) {
    if paused.0 {
        return;
    }
    if !lobby.is_server() {
        let link = links.client.get_or_insert_with(|| ClientLink::new(incarnation.0).remember(known.0));
        link.begin(u64::from(engine.0.tick_number()));
        let Some(follow) = link.follow() else { return };
        let began = Instant::now();
        let budget = if follow.behind() > BULK_TICKS || follow.is_mending() { catch_up_budget(time.delta(), super::catch_up::is_far(follow.behind())) } else { FOLLOW_BUDGET };
        let mut remake = || {
            let mut fresh = (maker.as_ref()?.0)()?;
            lobby.open_engine(fresh.as_mut()).ok();
            Some(fresh)
        };
        let ran = follow.step(&mut engine.0, &mut remake, &mut || began.elapsed() < budget);
        check.checked += ran.ticks.len() as u32;
        check.mismatches += ran.mismatches;
        if ran.error.is_some() {
            check.last_error = ran.error;
        }
        for (tick, orders) in ran.ticks {
            if !orders.is_empty() {
                foretold.answered(&orders);
                record(&mut replay.0, tick, orders);
            }
        }
        out.write_batch(ran.out.into_iter().map(GameOut));
        return;
    }

    let Links { host, chats: asked, told_away, .. } = &mut *links;
    let link = host.get_or_insert_with(|| HostLink::new(incarnation.0));
    let tick = engine.0.tick_number();
    if !link.is_live() {
        link.go_live(u64::from(tick), engine.0.hash());
    }
    let mut incoming: Vec<(u32, WireOrder)> = outbox.0.drain(..).map(|w| (LOCAL_PEER, w)).collect();
    incoming.extend(link.take_orders(time.elapsed_secs_f64() * 1000.0, &mut net));
    let mut chats: Vec<(u32, Vec<u8>)> = said.0.drain(..).map(|line| (LOCAL_PEER, line.encode())).collect();
    chats.append(asked);
    for (peer, body) in chats {
        match rules::host_chat(peer, &body, &lobby) {
            Ok(line) => {
                let frame = Frame::Chat { body: line.encode() };
                for listener in rules::remote_listeners(&line, &lobby, engine.0.as_ref()) {
                    if link.is_here(listener) {
                        net.send_frame_to(listener, &frame);
                    }
                }
                if rules::hears(&line, seat.0, engine.0.as_ref()) {
                    heard.0.push(line);
                }
            }
            Err(e) => {
                check.refused += 1;
                check.last_error = Some(e.to_owned());
            }
        }
    }
    let (mut accepted, refused) = rules::host_accept(&incoming, &lobby, engine.0.as_ref());
    check.refused += refused.len() as u32;
    link.count_tick();
    accepted.extend(presence_orders(&lobby, link, engine.0.as_ref(), told_away));
    let bot_seats = seats_played_by_bots(&lobby, link);
    orders_of_bots(engine.0.as_mut(), &terrain.0, &bot_seats, &mut bots, &mut bot_routes, tick, &mut accepted);
    if let Some(why) = advance(engine.0.as_mut(), &accepted) {
        check.last_error = Some(why);
    }
    if engine.0.tick_number() == tick {
        return;
    }
    let hash = HostLink::tells_hash_of(u64::from(tick)).then(|| engine.0.hash());
    check.last_hash = hash.unwrap_or(check.last_hash);
    if !link.push(u64::from(tick), accepted.iter().map(wire_of).collect(), hash, &mut replay.0) {
        check.last_error = Some(format!("tick {tick} was not sent"));
    }
    out.write_batch(engine.0.take_out().into_iter().map(GameOut));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::live::MobaEngine;
    use crate::shell::seam::ORDER_MOVE;

    fn world() -> MobaEngine {
        let image = include_bytes!("../../testdata/moba/moba.osdt");
        let rules = include_str!("../../testdata/moba/attr_rules.txt");
        MobaEngine::new(jayzee_engine::adapter::load_native(image, rules, 1024).expect("moba loads"))
    }

    #[test]
    fn a_page_that_draws_every_three_seconds_still_runs_every_tick() {
        #[derive(Resource, Default)]
        struct Ticks(u32);
        let mut app = App::new();
        app.add_plugins(bevy::time::TimePlugin)
            .insert_resource(Time::<Fixed>::from_hz(TICKS_PER_SECOND))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_secs(3)))
            .init_resource::<Ticks>()
            .add_systems(Startup, keep_real_time_between_slow_frames)
            .add_systems(FixedUpdate, |mut ticks: ResMut<Ticks>| ticks.0 += 1);
        for _ in 0..5 {
            app.update();
        }
        let ran = app.world().resource::<Ticks>().0;
        assert!(ran >= 3 * 3 * TICKS_PER_SECOND as u32, "{ran} ticks in five frames");
    }

    #[test]
    fn a_page_keeps_the_same_share_of_its_time_for_the_past_however_long_its_frames_are() {
        for seconds in [0.02, 1.0, 5.0, 12.0, 90.0] {
            let ticks = f64::min(seconds, LONGEST_CATCH_UP.as_secs_f64()) * TICKS_PER_SECOND;
            for (picture_rests, wanted) in [(false, 0.64), (true, 0.864)] {
                let share = catch_up_budget(Duration::from_secs_f64(seconds), picture_rests).as_secs_f64() * ticks / seconds;
                assert!((share - wanted).abs() < 0.001, "{share} of a frame of {seconds} s");
            }
        }
    }

    #[test]
    fn the_frame_that_opens_a_match_runs_no_tick() {
        const TICKS_PER_FRAME: u32 = 4;
        let mut lobby = Lobby::server();
        lobby.act(LOCAL_PEER, Action::Claim(0)).expect("a free seat");
        lobby.act(LOCAL_PEER, Action::FillBots).expect("bots");
        let mut app = App::new();
        app.add_plugins((bevy::time::TimePlugin, bevy::state::app::StatesPlugin, bevy::input::InputPlugin))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(f64::from(TICKS_PER_FRAME) / TICKS_PER_SECOND)))
            .init_resource::<Assets<Image>>()
            .insert_resource(lobby)
            .insert_resource(Net(Box::new(crate::net::transport::Loopback::default())))
            .insert_resource(EngineHandle(Box::new(world())))
            .add_plugins(ShellPlugin);
        let tick = |app: &App| app.world().resource::<EngineHandle>().0.tick_number();
        app.update();
        app.update();
        app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Match);
        app.update();
        assert_eq!((*app.world().resource::<State<AppState>>().get(), tick(&app)), (AppState::Match, 0));
        app.update();
        assert_eq!(tick(&app), TICKS_PER_FRAME);
        app.update();
        assert_eq!(tick(&app), 2 * TICKS_PER_FRAME);
    }

    #[test]
    fn a_bot_move_is_led_along_open_cells_and_other_orders_pass_unchanged() {
        let mut engine = world();
        engine.draft_heroes(&[0, 5]);
        let terrain = engine.terrain();
        let hero = engine.scene_units().iter().find(|u| u.owner == 5 && engine.is_mobile(u.id)).map(|u| (u.id, u.x.floor() as i32, u.y.floor() as i32)).expect("the bot has a unit");
        let far = super::super::match_view::nearest_reachable(&terrain, (hero.1, hero.2), (terrain.w as i32 / 2, terrain.h as i32 / 2)).expect("a reachable cell");
        let (x, y) = super::super::match_view::cell_centre_fixed(far);
        let mut orders = vec![Order::new(5, hero.0, ORDER_MOVE, x, y), Order::new(0, 0, ORDER_MOVE, x, y)];
        let mut routes = BotRoutes::default();
        route_bot_orders(&engine, &terrain, &[5], &mut orders, &mut routes);
        let step = (orders[0].x >> 16, orders[0].y >> 16);
        assert_eq!((step.0 - hero.1).abs() + (step.1 - hero.2).abs(), 1, "the first step is a neighbouring cell");
        assert_eq!((orders[1].x, orders[1].y), (x, y), "a player's order is not rerouted");
    }

    #[test]
    fn a_bot_walks_past_the_tower_that_stands_on_its_lane() {
        const TILE: i32 = 65_536;
        const WALK_TICKS: u32 = 480;
        let mut engine = world();
        engine.draft_heroes(&[0]);
        let terrain = engine.terrain();
        let hero = engine.scene_units().iter().find(|u| u.owner == 0 && engine.world.is_attributed(u.id as usize)).map(|u| u.id).expect("the bot has a hero");
        let tower = engine
            .scene_units()
            .iter()
            .filter(|u| u.owner == 0 && engine.is_structure(u.id) && (u.x - 67.5).abs() < 1.0 && (u.y - 181.5).abs() < 1.0)
            .map(|u| (u.x.floor() as i32, u.y.floor() as i32))
            .next()
            .expect("the second tower of the top lane");
        assert!(engine.world.set_position(hero as usize, tower.0 * TILE + TILE / 2, (tower.1 + 10) * TILE));
        let goal = (tower.0 * TILE + TILE / 2, (tower.1 - 10) * TILE);
        let mut routes = BotRoutes::default();
        let passed = (0..WALK_TICKS).any(|_| {
            let mut orders = vec![Order::new(0, hero, ORDER_MOVE, goal.0, goal.1)];
            route_bot_orders(&engine, &terrain, &[0], &mut orders, &mut routes);
            engine.tick(&orders).expect("tick");
            engine.world.pos_y[hero as usize] < (tower.1 - 5) * TILE
        });
        assert!(passed, "the hero stands at {:?}, the tower at {tower:?}", (engine.world.pos_x[hero as usize], engine.world.pos_y[hero as usize]));
    }

    #[test]
    fn a_bots_attack_cast_stop_or_hold_ends_its_walk_and_a_skill_or_a_purchase_does_not() {
        use crate::shell::seam::{ACT_ATTACK, ACT_BUY, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT, ACT_SKILL, ORDER_ATTACK_MOVE, ORDER_HOLD, ORDER_STOP};
        let mut engine = world();
        engine.draft_heroes(&[0, 5]);
        let terrain = engine.terrain();
        let hero = engine.scene_units().iter().find(|u| u.owner == 5 && engine.is_mobile(u.id)).map(|u| (u.id, u.x.floor() as i32, u.y.floor() as i32)).expect("the bot has a unit");
        let far = super::super::match_view::nearest_reachable(&terrain, (hero.1, hero.2), (terrain.w as i32 / 2, terrain.h as i32 / 2)).expect("a reachable cell");
        let (x, y) = super::super::match_view::cell_centre_fixed(far);
        let route = |orders: &mut Vec<Order>, routes: &mut BotRoutes| route_bot_orders(&engine, &terrain, &[5], orders, routes);
        let walking = || {
            let mut routes = BotRoutes::default();
            route(&mut vec![Order::new(5, hero.0, ORDER_MOVE, x, y)], &mut routes);
            assert!(routes.paths.contains_key(&hero.0) && routes.targets.contains_key(&hero.0));
            routes
        };
        for kind in [ORDER_STOP, ORDER_ATTACK_MOVE, ORDER_HOLD, ACT_ATTACK, ACT_CAST, ACT_CAST_POINT, ACT_ITEM, ACT_ITEM_POINT] {
            let mut routes = walking();
            let given = vec![Order::new(5, hero.0, kind, 0, 0)];
            let mut orders = given.clone();
            route(&mut orders, &mut routes);
            assert_eq!(orders, given, "kind {kind} goes out alone");
            assert!(routes.paths.is_empty() && routes.targets.is_empty(), "kind {kind} leaves a path behind");
            let mut quiet = Vec::new();
            route(&mut quiet, &mut routes);
            assert!(quiet.is_empty(), "a step after kind {kind} would cancel it: {quiet:?}");
            let mut again = vec![Order::new(5, hero.0, ORDER_MOVE, x, y)];
            route(&mut again, &mut routes);
            assert!(routes.paths.contains_key(&hero.0), "the same target is routed afresh after kind {kind}");
        }
        for kind in [ACT_SKILL, ACT_BUY] {
            let mut routes = walking();
            let mut orders = vec![Order::new(5, hero.0, kind, 0, 0)];
            route(&mut orders, &mut routes);
            assert_eq!(orders.iter().map(|o| o.kind).collect::<Vec<_>>(), vec![kind, ORDER_MOVE], "the walk goes on beside kind {kind}");
        }
        let mut routes = walking();
        let mut both = vec![Order::new(5, hero.0, ACT_ATTACK, 0, 0), Order::new(5, hero.0, ORDER_MOVE, x, y)];
        route(&mut both, &mut routes);
        assert_eq!(both.len(), 2);
        assert!(routes.paths.contains_key(&hero.0), "a move after an attack in the same tick is the last word");
    }

    struct Walker {
        states: std::collections::BTreeMap<u32, crate::shell::seam::OrderState>,
        hp_max: i32,
    }

    impl Engine for Walker {
        fn order_of(&self, unit: u32) -> Option<crate::shell::seam::OrderState> {
            self.states.get(&unit).copied()
        }
        fn hp_max(&self, _: u32) -> i32 {
            self.hp_max
        }
        fn tick(&mut self, _: &[Order]) -> Result<(), String> {
            Ok(())
        }
        fn tick_number(&self) -> u32 {
            0
        }
        fn hash(&self) -> u64 {
            0
        }
        fn owner_of(&self, _: u32) -> Option<PlayerId> {
            None
        }
        fn view(&self, _: PlayerId) -> Vec<crate::shell::seam::UnitView> {
            Vec::new()
        }
        fn units_of(&self, _: PlayerId) -> Vec<u32> {
            Vec::new()
        }
        fn bot_orders(&mut self, _: &mut jayzee_engine::bots::Bots, _: u32) -> Vec<Order> {
            Vec::new()
        }
    }

    fn aimed(kind: u8, tx: i32, ty: i32) -> crate::shell::seam::OrderState {
        crate::shell::seam::OrderState { kind, tx, ty, routed: false, attacking: false, blocked: false }
    }

    fn passes(engine: &Walker, routes: &mut BotRoutes, order: Order, tick: u32) -> bool {
        let mut orders = vec![order];
        skip_carried_orders(engine, &[5], &mut orders, routes, tick);
        !orders.is_empty()
    }

    fn sent_bytes(orders: &[Order], tick: u32) -> usize {
        let hash = ((tick + 1) % 8 == 0).then_some(0);
        crate::net::past::Tick { orders: orders.iter().map(wire_of).collect(), hash }.encode().len()
    }

    #[test]
    fn a_bots_repeated_order_goes_out_again_as_soon_as_the_unit_no_longer_carries_it() {
        use crate::shell::seam::{ACT_ATTACK, ACT_BUY, ACT_CAST, ORDER_ATTACK_MOVE, ORDER_STOP};
        let walk = Order::new(5, 3, ORDER_MOVE, 9 << 16, 4 << 16);
        let mut engine = Walker { states: [(3, aimed(ORDER_STOP, 1, 1))].into(), hp_max: 100 };
        let mut routes = BotRoutes::default();
        assert!(passes(&engine, &mut routes, walk, 10));
        engine.states.insert(3, aimed(ORDER_MOVE, 9, 4));
        assert!(!passes(&engine, &mut routes, walk, 11), "the unit walks there already");
        assert!(passes(&engine, &mut routes, Order { player: 0, ..walk }, 11), "a player's order is never skipped");
        assert!(passes(&engine, &mut routes, Order { x: 8 << 16, ..walk }, 12), "another target passes");
        assert!(passes(&engine, &mut routes, walk, 13));
        for lost in [aimed(ORDER_MOVE, 2, 2), aimed(ORDER_STOP, 2, 2), aimed(ORDER_ATTACK_MOVE, 9, 4), crate::shell::seam::OrderState { blocked: true, ..aimed(ORDER_MOVE, 9, 4) }] {
            engine.states.insert(3, lost);
            assert!(passes(&engine, &mut routes, walk, 14), "{lost:?} lost the order");
        }
        engine.states.insert(3, aimed(ORDER_STOP, 9, 4));
        assert!(!passes(&engine, &mut routes, walk, 15), "it stands on its goal");
        assert!(passes(&engine, &mut routes, walk, 14 + WALK_AGAIN_TICKS));
        let strike = Order { aux: 7, ..Order::new(5, 3, ACT_ATTACK, 0, 0) };
        assert!(passes(&engine, &mut routes, strike, 100));
        engine.states.insert(3, crate::shell::seam::OrderState { attacking: true, ..aimed(ORDER_MOVE, 1, 1) });
        assert!(!passes(&engine, &mut routes, strike, 101));
        assert!(passes(&engine, &mut routes, Order::new(5, 3, ACT_CAST, 0, 0), 102));
        assert!(passes(&engine, &mut routes, strike, 102), "a cast in between ends the attack");
        assert!(passes(&engine, &mut routes, strike, 102 + ATTACK_AGAIN_TICKS));
        for tick in 103..106 {
            assert!(passes(&engine, &mut routes, Order::new(5, 3, ACT_BUY, 0, 0), tick), "purchases always pass");
        }
    }

    #[test]
    fn ten_bots_standing_still_send_almost_nothing_and_learn_when_they_grow() {
        use crate::shell::seam::{ACT_SKILL, ORDER_STOP};
        let bots: Vec<PlayerId> = (0..10).collect();
        let mut engine = Walker { states: (0..10).map(|unit| (unit, aimed(ORDER_STOP, unit as i32, 4))).collect(), hp_max: 100 };
        let mut routes = BotRoutes::default();
        let asked: Vec<Order> = bots
            .iter()
            .flat_map(|&seat| {
                let unit = u32::from(seat);
                (0..5).map(move |slot| Order::new(seat, unit, ACT_SKILL, slot, 0)).chain([Order::new(seat, unit, ORDER_MOVE, i32::from(seat) << 16, 4 << 16)])
            })
            .collect();
        let (mut before, mut after) = (0, 0);
        for tick in 0..1920 {
            let mut orders = if tick % 2 == 0 { asked.clone() } else { Vec::new() };
            before += sent_bytes(&orders, tick);
            skip_carried_orders(&engine, &bots, &mut orders, &mut routes, tick);
            after += sent_bytes(&orders, tick);
        }
        assert!(before / 120 > 8_000 && after / 120 < 150, "{} to {} bytes a second", before / 120, after / 120);
        engine.hp_max = 120;
        let mut orders = asked.clone();
        skip_carried_orders(&engine, &bots, &mut orders, &mut routes, 1921);
        assert_eq!(orders.iter().filter(|order| order.kind == ACT_SKILL).count(), 50, "a grown hero asks for its skills at once");
    }

    #[test]
    fn ten_playing_bots_send_a_fraction_of_their_orders_and_still_walk() {
        let mut engine = world();
        let seats: Vec<PlayerId> = (0..10).collect();
        engine.draft_heroes(&seats);
        engine.tick(&[]).expect("tick");
        let terrain = engine.terrain();
        let mut bots = jayzee_engine::bots::Bots::default();
        bots.sync(&seats);
        let mut routes = BotRoutes::default();
        let places = |engine: &MobaEngine| -> Vec<(i32, i32)> { (0..engine.world.n).filter(|&unit| engine.world.is_attributed(unit)).map(|unit| (engine.world.pos_x[unit] >> 16, engine.world.pos_y[unit] >> 16)).collect() };
        let start = places(&engine);
        let (mut before, mut after) = (0, 0);
        const SECONDS: usize = 40;
        for tick in 0..SECONDS as u32 * 16 {
            let mut orders = engine.bot_orders(&mut bots, tick);
            route_bot_orders(&engine, &terrain, &seats, &mut orders, &mut routes);
            before += sent_bytes(&orders, tick);
            skip_carried_orders(&engine, &seats, &mut orders, &mut routes, tick);
            after += sent_bytes(&orders, tick);
            engine.tick(&orders).expect("tick");
        }
        println!("ten bots: {} to {} bytes a second", before / SECONDS, after / SECONDS);
        assert!(after * 3 < before, "{before} to {after} bytes");
        let walked = start.iter().zip(places(&engine)).filter(|((x, y), (to_x, to_y))| (x - to_x).abs().max((y - to_y).abs()) > 8).count();
        assert!(walked >= 6, "{walked} of ten bots left their start");
    }

    #[test]
    fn the_replay_keeps_each_ticks_orders_as_length_prefixed_frames() {
        let mut replay = Replay::default();
        let orders = vec![WireOrder { player: 0, cmd: 0, unit: 1, x: 2, y: 3, aux: 4 }];
        let frame = Frame::Orders { tick: 9, orders: orders.clone() };
        record(&mut replay.0, 9, orders.clone());
        record(&mut replay.0, 9, orders);
        let len = u32::from_le_bytes([replay.0[0], replay.0[1], replay.0[2], replay.0[3]]) as usize;
        assert_eq!(replay.0.len(), 2 * (4 + len));
        assert_eq!(crate::net::frames::decode(&replay.0[4..4 + len]).unwrap(), frame);
    }
}
