use bevy::prelude::*;

use super::chat_view::{ChatInbox, ChatOutbox};
use super::controls::Selection;
use super::lobby::Lobby;
use super::rules;
use super::seam::{EngineHandle, Order, OutEvent, PlayerId, Terrain};
use crate::net::frames::{encode, Frame, WireOrder};
use crate::net::transport::Net;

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
pub const PEER_GONE_TAG: u8 = 0xE0;
pub const PEER_BACK_TAG: u8 = 0xE1;
pub const TICKS_PER_SECOND: f64 = 16.0;
const LOBBY_STATE_EVERY: u32 = 10;
const CLAIM_RESEND_EVERY: u32 = 30;

#[derive(Resource, Default)]
pub struct HeldFrames(pub Vec<(u32, Result<Frame, String>)>);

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
}

#[derive(Message)]
pub struct GameOut(pub OutEvent);

#[derive(Resource, Default)]
pub struct MatchTerrain(pub Terrain);

#[derive(Resource, Default)]
pub struct Replay(pub Vec<u8>);

impl Replay {
    fn record(&mut self, frame: &Frame) {
        let bytes = encode(frame);
        self.0.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.0.extend_from_slice(&bytes);
    }
}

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

pub fn route_bot_orders(engine: &dyn super::seam::Engine, terrain: &Terrain, bots: &[PlayerId], orders: &mut Vec<Order>, routes: &mut BotRoutes) {
    use super::match_view::{cell_centre_fixed, open_path};
    use super::seam::{Order as SeamOrder, ORDER_MOVE};
    if routes.paths.is_empty() && !orders.iter().any(|o| o.kind == ORDER_MOVE && bots.contains(&o.player)) {
        return;
    }
    let at: std::collections::BTreeMap<u32, (i32, i32, PlayerId)> = engine.scene_units().iter().map(|u| (u.id, (u.x.floor() as i32, u.y.floor() as i32, u.owner))).collect();
    for order in orders.iter_mut() {
        if order.kind != ORDER_MOVE || !bots.contains(&order.player) {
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
        let goal = super::match_view::walkable_near(terrain, target.0, target.1).or_else(|| super::match_view::nearest_reachable(terrain, (x, y), target));
        match goal.and_then(|g| open_path(terrain, (x, y), g)) {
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
    let ordered: std::collections::BTreeSet<u32> = orders.iter().map(|o| o.unit).collect();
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

#[derive(Resource, Default, Debug)]
pub struct HashCheck {
    pub checked: u32,
    pub mismatches: u32,
    pub refused: u32,
    pub last_hash: u64,
    pub last_error: Option<String>,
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
            .init_resource::<HeldFrames>()
            .init_resource::<LobbyNet>()
            .init_resource::<MatchTerrain>()
            .init_resource::<super::match_view::LocalSeat>()
            .init_resource::<Replay>()
            .init_resource::<ChatInbox>()
            .init_resource::<ChatOutbox>()
            .add_message::<GameOut>()
            .add_systems(OnEnter(AppState::Match), keep_match_terrain)
            .add_systems(Update, lobby_net.run_if(in_state(AppState::Lobby)))
            .add_systems(Update, super::draft::drive_draft.after(lobby_net))
            .add_systems(Update, (super::editor_view::editor_toggle, super::editor_view::editor_input).run_if(in_state(AppState::Lobby)).run_if(keys_are_free))
            .add_systems(Update, super::bots_link::sync_bots)
            .add_systems(FixedUpdate, match_tick.run_if(playing));
    }
}

fn lobby_net(mut lobby: ResMut<Lobby>, mut net: ResMut<Net>, mut held: ResMut<HeldFrames>, mut stats: ResMut<LobbyNet>, mut next: ResMut<NextState<AppState>>) {
    for (peer, frame) in net.drain_frames() {
        match frame {
            Ok(Frame::Lobby { body }) if body.first() == Some(&LOBBY_ACTION_TAG) && lobby.is_server() => {
                if let Err(e) = lobby.receive(peer, &body[1..]) {
                    stats.refused += 1;
                    stats.last_error = Some(e.to_owned());
                }
            }
            Ok(Frame::Lobby { body }) if body.first() == Some(&LOBBY_STATE_TAG) && !lobby.is_server() => {
                if let Err(e) = lobby.adopt(&body[1..]) {
                    stats.last_error = Some(e.to_owned());
                }
            }
            other => held.0.push((peer, other)),
        }
    }
    stats.frames += 1;
    if stats.frames % CLAIM_RESEND_EVERY == 0 {
        lobby.resend_claim();
    }
    for action in lobby.take_outbox() {
        let mut body = vec![LOBBY_ACTION_TAG];
        body.extend(action.encode());
        net.send_frame_all(&Frame::Lobby { body });
    }
    if lobby.is_server() {
        if lobby.started || stats.frames % LOBBY_STATE_EVERY == 0 {
            let mut body = vec![LOBBY_STATE_TAG];
            body.extend(lobby.encode());
            net.send_frame_all(&Frame::Lobby { body });
        }
    }
    if lobby.started {
        next.set(AppState::Match);
    }
}

fn to_wire(o: &Order) -> WireOrder {
    WireOrder { player: o.player, cmd: o.kind, unit: o.unit, x: o.x, y: o.y, aux: o.aux }
}

fn from_wire(w: &WireOrder) -> Order {
    Order { player: w.player, unit: w.unit, kind: w.cmd, x: w.x, y: w.y, aux: w.aux }
}

fn match_tick(
    mut lobby: ResMut<Lobby>,
    mut engine: ResMut<EngineHandle>,
    mut net: ResMut<Net>,
    mut outbox: ResMut<Outbox>,
    mut check: ResMut<HashCheck>,
    mut bots: ResMut<jayzee_engine::bots::Bots>,
    mut bot_routes: ResMut<BotRoutes>,
    paused: Res<SimPaused>,
    mut held: ResMut<HeldFrames>,
    terrain: Res<MatchTerrain>,
    mut replay: ResMut<Replay>,
    mut said: ResMut<ChatOutbox>,
    mut heard: ResMut<ChatInbox>,
    mut out: MessageWriter<GameOut>,
    seat: Res<super::match_view::LocalSeat>,
) {
    if paused.0 {
        return;
    }
    let mut inbox = std::mem::take(&mut held.0);
    inbox.extend(net.drain_frames());
    if lobby.is_server() {
        let mut incoming: Vec<(u32, WireOrder)> = outbox.0.drain(..).map(|w| (LOCAL_PEER, w)).collect();
        let mut chats: Vec<(u32, Vec<u8>)> = said.0.drain(..).map(|line| (LOCAL_PEER, line.encode())).collect();
        let mut presence = Vec::new();
        for (peer, frame) in inbox {
            match frame {
                Ok(Frame::Orders { orders, .. }) => incoming.extend(orders.into_iter().map(|w| (peer, w))),
                Ok(Frame::Chat { body }) => chats.push((peer, body)),
                Ok(Frame::Lobby { body }) if body.first() == Some(&PEER_GONE_TAG) => presence.push((peer, true)),
                Ok(Frame::Lobby { body }) if body.first() == Some(&PEER_BACK_TAG) => presence.push((peer, false)),
                Ok(_) => {}
                Err(e) => check.last_error = Some(e),
            }
        }
        for (peer, body) in chats {
            match rules::host_chat(peer, &body, &lobby) {
                Ok(line) => {
                    let frame = Frame::Chat { body: line.encode() };
                    for listener in rules::remote_listeners(&line, &lobby, engine.0.as_ref()) {
                        net.send_frame_to(listener, &frame);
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
        accepted.extend(presence.into_iter().filter_map(|(peer, gone)| rules::presence_order(peer, gone, &lobby, engine.0.as_ref())));
        let tick = engine.0.tick_number();
        accepted.extend(rules::host_bot_orders(&lobby, engine.0.as_mut(), &mut bots, tick));
        let bot_seats = lobby.bot_seats();
        route_bot_orders(engine.0.as_ref(), &terrain.0, &bot_seats, &mut accepted, &mut bot_routes);
        if let Err(e) = engine.0.tick(&accepted) {
            check.last_error = Some(e);
            return;
        }
        let frame = Frame::Orders { tick: u64::from(tick), orders: accepted.iter().map(to_wire).collect() };
        net.send_frame_all(&frame);
        if !accepted.is_empty() {
            replay.record(&frame);
        }
        let hash = engine.0.hash();
        check.last_hash = hash;
        net.send_frame_all(&Frame::Hash { tick: u64::from(engine.0.tick_number()), hash });
        out.write_batch(engine.0.take_out().into_iter().map(GameOut));
        return;
    }

    for (_, frame) in inbox {
        match frame {
            Ok(Frame::Orders { tick, orders }) => {
                let until = tick as u32;
                while engine.0.tick_number() < until {
                    if let Err(e) = engine.0.tick(&[]) {
                        check.last_error = Some(e);
                        return;
                    }
                }
                let accepted: Vec<Order> = orders.iter().map(from_wire).collect();
                if let Err(e) = engine.0.tick(&accepted) {
                    check.last_error = Some(e);
                    return;
                }
                if !orders.is_empty() {
                    replay.record(&Frame::Orders { tick, orders });
                }
                check.checked += 1;
                out.write_batch(engine.0.take_out().into_iter().map(GameOut));
            }
            Ok(Frame::Hash { tick, hash }) => {
                if engine.0.tick_number() as u64 == tick && engine.0.hash() != hash {
                    check.mismatches += 1;
                }
            }
            Ok(Frame::Lobby { body }) => {
                let state = if body.first() == Some(&LOBBY_STATE_TAG) { &body[1..] } else { &body[..] };
                if let Err(e) = lobby.adopt(state) {
                    check.last_error = Some(e.to_owned());
                }
            }
            Ok(Frame::Chat { body }) => match super::chat_view::ChatLine::decode(&body) {
                Ok(line) => heard.0.push(line),
                Err(e) => check.last_error = Some(e.to_owned()),
            },
            Ok(_) => {}
            Err(e) => check.last_error = Some(e),
        }
    }
    if !outbox.0.is_empty() {
        let tick = u64::from(engine.0.tick_number());
        let orders = std::mem::take(&mut outbox.0);
        net.send_frame_all(&Frame::Orders { tick, orders });
    }
    for line in said.0.drain(..) {
        net.send_frame_all(&Frame::Chat { body: line.encode() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::live::MobaEngine;
    use crate::shell::seam::{Engine, ORDER_MOVE};

    fn world() -> MobaEngine {
        let image = include_bytes!("../../testdata/moba/moba.osdt");
        let rules = include_str!("../../testdata/moba/attr_rules.txt");
        MobaEngine::new(jayzee_engine::adapter::load_native(image, rules, 1024).expect("moba loads"))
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
    fn the_replay_keeps_each_ticks_orders_as_length_prefixed_frames() {
        let mut replay = Replay::default();
        let frame = Frame::Orders { tick: 9, orders: vec![WireOrder { player: 0, cmd: 0, unit: 1, x: 2, y: 3, aux: 4 }] };
        replay.record(&frame);
        replay.record(&frame);
        let len = u32::from_le_bytes([replay.0[0], replay.0[1], replay.0[2], replay.0[3]]) as usize;
        assert_eq!(replay.0.len(), 2 * (4 + len));
        assert_eq!(crate::net::frames::decode(&replay.0[4..4 + len]).unwrap(), frame);
    }
}
