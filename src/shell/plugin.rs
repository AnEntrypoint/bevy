use bevy::prelude::*;

use super::controls::Selection;
use super::lobby::Lobby;
use super::rules;
use super::seam::{EngineHandle, Order, PlayerId};
use crate::net::frames::{Frame, WireOrder};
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

pub fn route_bot_orders(engine: &dyn super::seam::Engine, bots: &[PlayerId], orders: &mut Vec<Order>, routes: &mut BotRoutes) {
    use super::match_view::{cell_centre_fixed, open_path};
    use super::seam::{Order as SeamOrder, ORDER_MOVE, MAX_SEATS};
    let terrain = engine.terrain();
    let mut at: std::collections::BTreeMap<u32, (i32, i32, PlayerId)> = std::collections::BTreeMap::new();
    for p in 0..MAX_SEATS as u8 {
        for u in engine.view(p) {
            at.insert(u.id, (u.x, u.y, u.owner));
        }
    }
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
        let goal = super::match_view::walkable_near(&terrain, target.0, target.1).or_else(|| super::match_view::nearest_reachable(&terrain, (x, y), target));
        match goal.and_then(|g| open_path(&terrain, (x, y), g)) {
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
            .init_resource::<Outbox>()
            .init_resource::<super::editor_view::Editor>()
            .init_resource::<HashCheck>()
            .init_resource::<Selection>()
            .init_resource::<SimPaused>()
            .init_resource::<BotRoutes>()
            .init_resource::<jayzee_engine::bots::Bots>()
            .init_resource::<HeldFrames>()
            .init_resource::<LobbyNet>()
            .add_systems(Update, lobby_net.run_if(in_state(AppState::Lobby)))
            .add_systems(Update, super::draft::drive_draft.run_if(in_state(AppState::Lobby)))
            .add_systems(Update, (super::editor_view::editor_toggle, super::editor_view::editor_input).run_if(in_state(AppState::Lobby)))
            .add_systems(Update, super::bots_link::sync_bots)
            .add_systems(FixedUpdate, match_tick.run_if(in_state(AppState::Match)));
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
) {
    if paused.0 {
        return;
    }
    let mut inbox = std::mem::take(&mut held.0);
    inbox.extend(net.drain_frames());
    if lobby.is_server() {
        let mut incoming: Vec<(u32, WireOrder)> = outbox.0.drain(..).map(|w| (LOCAL_PEER, w)).collect();
        for (peer, frame) in inbox {
            match frame {
                Ok(Frame::Orders { orders, .. }) => incoming.extend(orders.into_iter().map(|w| (peer, w))),
                Ok(_) => {}
                Err(e) => check.last_error = Some(e),
            }
        }
        let (mut accepted, refused) = rules::host_accept(&incoming, &lobby, engine.0.as_ref());
        check.refused += refused.len() as u32;
        let tick = engine.0.tick_number();
        accepted.extend(rules::host_bot_orders(&lobby, engine.0.as_mut(), &mut bots, tick));
        let bot_seats = lobby.bot_seats();
        route_bot_orders(engine.0.as_ref(), &bot_seats, &mut accepted, &mut bot_routes);
        if let Err(e) = engine.0.tick(&accepted) {
            check.last_error = Some(e);
            return;
        }
        net.send_frame_all(&Frame::Orders { tick: u64::from(tick), orders: accepted.iter().map(to_wire).collect() });
        let hash = engine.0.hash();
        check.last_hash = hash;
        net.send_frame_all(&Frame::Hash { tick: u64::from(engine.0.tick_number()), hash });
        return;
    }

    for (_, frame) in inbox {
        match frame {
            Ok(Frame::Orders { tick, orders }) => {
                let tick = tick as u32;
                while engine.0.tick_number() < tick {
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
                check.checked += 1;
            }
            Ok(Frame::Hash { tick, hash }) => {
                if engine.0.tick_number() as u64 == tick {
                    if engine.0.hash() != hash {
                        check.mismatches += 1;
                    }
                }
            }
            Ok(Frame::Lobby { body }) => {
                if let Err(e) = lobby.adopt(&body) {
                    check.last_error = Some(e.to_owned());
                }
            }
            Ok(_) => {}
            Err(e) => check.last_error = Some(e),
        }
    }
    if !outbox.0.is_empty() {
        let tick = u64::from(engine.0.tick_number());
        let orders = std::mem::take(&mut outbox.0);
        net.send_frame_all(&Frame::Orders { tick, orders });
    }
}