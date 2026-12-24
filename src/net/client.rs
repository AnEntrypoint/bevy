use std::collections::BTreeMap;

use jayzee_world::stream::{TickReceiver, Uplink};

use super::follow::{Follow, BULK_TICKS};
use super::frames::{put_orders, Frame, WireOrder, GAME_PROTOCOL, ROLE_HOST, ROLE_JOINER};
use super::host::life_of;
use super::past::{take_recorded, Part, Tick};
use super::rhythm::Rhythm;
use super::stale::{is_movement, is_strike};
use super::transport::{Net, PeerChange};

const HELLO_EVERY_MS: f64 = 2000.0;
const STALL_MS: f64 = 10_000.0;
const PART_STALL_MS: f64 = 60_000.0;
const STALL_TURNS: u32 = 3;
const STALL_DOUBLINGS_MAX: u32 = 4;
const ORDERS_PER_ASK: usize = 40;
const ASKS_IN_FLIGHT: usize = 16;
const ORDERS_WAITING_MAX: usize = 256;
const HINT_AFTER_MS: f64 = 1000.0;
const HINTS_MAX: usize = 4;
pub const HOST_GRACE_MS: f64 = 30_000.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Claim {
    Early,
    DuringMatch,
}

struct Want {
    id: u32,
    from: u64,
    fresh: bool,
    next_part: u32,
    told: u32,
    done: bool,
    tail: Vec<u8>,
}

#[derive(Default)]
struct Silence {
    since: Option<f64>,
    turns: u32,
    stalls: u32,
}

impl Silence {
    fn is_broken(&mut self) {
        *self = Silence::default();
    }

    fn starts_again(&mut self) {
        (self.since, self.turns) = (None, 0);
    }

    fn is_a_stall(&mut self, now_ms: f64, patience_ms: f64) -> bool {
        self.turns += 1;
        let lasts_ms = now_ms - *self.since.get_or_insert(now_ms);
        let stalled = self.turns > STALL_TURNS && lasts_ms > patience_ms * f64::from(1 << self.stalls);
        self.stalls = (self.stalls + u32::from(stalled)).min(STALL_DOUBLINGS_MAX);
        stalled
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchingUp {
    Unheard,
    Behind { at: u64, until: u64 },
}

#[derive(Default)]
pub struct ClientHeard {
    pub lobby: Vec<Vec<u8>>,
    pub chats: Vec<Vec<u8>>,
    pub welcomed: Option<u32>,
    pub live: bool,
    pub host_restarted: bool,
    pub notices: Vec<String>,
    pub refused: u32,
    pub error: Option<String>,
}

pub struct ClientLink {
    life: u64,
    host: Option<u32>,
    host_open: bool,
    away_since: Option<f64>,
    claim: Option<(u32, Claim)>,
    session: Option<u64>,
    welcomed: bool,
    hello_at: Option<f64>,
    asks: Uplink,
    waiting: Vec<(u64, WireOrder)>,
    moved: BTreeMap<u32, u64>,
    waits_since: Option<f64>,
    receiver: Option<TickReceiver>,
    follow: Option<Follow>,
    want: Option<Want>,
    want_id: u32,
    history_due: bool,
    silence: Silence,
    rhythm: Rhythm,
    newest: u64,
}

impl ClientLink {
    pub fn new(life: u64) -> ClientLink {
        ClientLink {
            life,
            host: None,
            host_open: false,
            away_since: None,
            claim: None,
            session: None,
            welcomed: false,
            hello_at: None,
            asks: Uplink::new(life_of(life)),
            waiting: Vec::new(),
            moved: BTreeMap::new(),
            waits_since: None,
            receiver: None,
            follow: None,
            want: None,
            want_id: 0,
            history_due: false,
            silence: Silence::default(),
            rhythm: Rhythm::default(),
            newest: 0,
        }
    }

    pub fn remember(mut self, host: Option<u32>) -> ClientLink {
        self.host = host;
        self
    }

    pub fn host(&self) -> Option<u32> {
        self.host.filter(|_| self.welcomed)
    }

    pub fn follow(&mut self) -> Option<&mut Follow> {
        self.follow.as_mut()
    }

    pub fn begin(&mut self, first: u64) {
        if self.follow.is_none() {
            self.follow = Some(Follow::new(first));
            self.receiver = Some(TickReceiver::with_epoch(self.epoch(), first));
            self.silence.is_broken();
        }
    }

    pub fn catching_up(&self) -> Option<CatchingUp> {
        let Some(follow) = &self.follow else { return Some(CatchingUp::Unheard) };
        let (at, until) = (follow.next(), follow.heard_until().max(self.newest));
        if until == 0 {
            return Some(CatchingUp::Unheard);
        }
        (until > at + BULK_TICKS).then_some(CatchingUp::Behind { at, until })
    }

    fn epoch(&self) -> u32 {
        life_of(self.session.unwrap_or(0))
    }

    pub fn change(&mut self, change: PeerChange, now_ms: f64) {
        match change {
            PeerChange::Open(peer) if self.host == Some(peer) => {
                (self.host_open, self.welcomed, self.hello_at, self.want) = (true, false, None, None);
            }
            PeerChange::Closed(peer) if self.host == Some(peer) => {
                (self.host_open, self.welcomed, self.want) = (false, false, None);
                self.away_since = Some(now_ms);
            }
            _ => {}
        }
    }

    pub fn ask(&mut self, orders: &[WireOrder], now_ms: f64) -> bool {
        let at_ms = now_ms as u64;
        for order in orders {
            if is_movement(order) {
                self.waiting.retain(|(_, held)| held.unit != order.unit || !is_movement(held));
                self.moved.insert(order.unit, at_ms);
            }
            self.waiting.push((at_ms, *order));
        }
        self.waits_since.get_or_insert(now_ms);
        let fits = self.waiting.len() <= ORDERS_WAITING_MAX;
        while self.waiting.len() > ORDERS_WAITING_MAX {
            let oldest = self.waiting.iter().position(|(_, held)| is_strike(held)).unwrap_or(0);
            self.waiting.remove(oldest);
        }
        fits
    }

    fn send_asks(&mut self, host: u32, now_ms: f64, net: &mut Net) {
        while let Some(&(at_ms, _)) = self.waiting.first()
            && self.asks.unacked() < ASKS_IN_FLIGHT
        {
            let count = self.waiting.iter().take(ORDERS_PER_ASK).take_while(|(at, _)| *at == at_ms).count();
            let orders: Vec<WireOrder> = self.waiting.drain(..count).map(|(_, order)| order).collect();
            let mut bytes = at_ms.to_le_bytes().to_vec();
            put_orders(&mut bytes, &orders);
            self.asks.push(bytes);
        }
        if self.waiting.is_empty() && self.asks.unacked() == 0 {
            self.waits_since = None;
            self.moved.clear();
        }
        let mut newest = Vec::new();
        if self.waits_since.is_some_and(|since| now_ms - since > HINT_AFTER_MS) {
            newest.extend(self.moved.iter().map(|(&unit, &at)| (unit, at)));
            newest.sort_by_key(|&(_, at)| std::cmp::Reverse(at));
            newest.truncate(HINTS_MAX);
        }
        while let Some(body) = self.asks.packet(now_ms) {
            net.send_frame_unreliable(host, &Frame::Asks { at_ms: now_ms as u64, newest: newest.clone(), body });
        }
    }

    fn hear_claim(&mut self, peer: u32, now_ms: f64, heard: &mut ClientHeard) {
        if self.host == Some(peer) {
            return;
        }
        if self.host.is_none() {
            self.host = Some(peer);
            return;
        }
        if self.host_open {
            return;
        }
        let away = now_ms - *self.away_since.get_or_insert(now_ms);
        let claim = if away < HOST_GRACE_MS { Claim::Early } else { Claim::DuringMatch };
        if claim == Claim::DuringMatch && self.follow.is_none() {
            (self.host, self.welcomed, self.hello_at, self.claim) = (Some(peer), false, None, None);
            heard.notices.push("The host of this room has left. Another player hosts it now.".to_owned());
            return;
        }
        if self.claim.replace((peer, claim)) != Some((peer, claim)) {
            heard.notices.push(
                match claim {
                    Claim::Early => "Another player says they host this room. Waiting for the known host to come back.",
                    Claim::DuringMatch => "The host has left this match. Another player hosts the room now: reload the page to join them.",
                }
                .to_owned(),
            );
        }
    }

    pub fn receive(&mut self, peer: u32, frame: Result<Frame, String>, now_ms: f64, heard: &mut ClientHeard) {
        if let Ok(Frame::Hello { role: ROLE_HOST, protocol, .. }) = &frame {
            self.hear_claim(peer, now_ms, heard);
            if self.host == Some(peer) {
                (self.host_open, self.claim) = (true, None);
                if *protocol != GAME_PROTOCOL {
                    heard.error = Some(format!("the host's page speaks protocol {protocol}, this one {GAME_PROTOCOL}"));
                }
                if self.welcomed {
                    (self.welcomed, self.hello_at, self.want) = (false, None, None);
                }
                return;
            }
        }
        if self.host != Some(peer) {
            if !matches!(frame, Ok(Frame::Hello { .. })) {
                heard.refused += 1;
            }
            return;
        }
        if let Err(why) = frame.and_then(|frame| self.take(frame, heard)) {
            heard.error = Some(why);
        }
    }

    fn take(&mut self, frame: Frame, heard: &mut ClientHeard) -> Result<(), String> {
        match frame {
            Frame::Welcome { peer, session, live } => {
                heard.host_restarted |= self.session.is_some_and(|known| known != session);
                self.session = Some(session);
                self.history_due |= live && !self.welcomed;
                self.welcomed = true;
                heard.live |= live;
                heard.welcomed = Some(peer);
            }
            Frame::Lobby { body } if self.welcomed => heard.lobby.push(body),
            Frame::Chat { body } if self.welcomed => heard.chats.push(body),
            Frame::AsksAck { body } => {
                self.asks.on_ack(&body);
            }
            Frame::Dropped { orders } => heard.notices.push(match orders {
                1 => "The connection was too slow: an attack or cast came too late and was dropped.".to_owned(),
                _ => format!("The connection was too slow: {orders} attacks or casts came too late and were dropped."),
            }),
            Frame::Ticks { body } => return self.take_ticks(&body),
            Frame::Snapshot { tick, body } => {
                let part = Part::read(tick, &body).ok_or_else(|| "a history part is cut short".to_owned())?;
                let taken = self.take_past(part);
                if taken.is_err() {
                    self.want = None;
                }
                return taken;
            }
            _ => {}
        }
        Ok(())
    }

    fn take_ticks(&mut self, body: &[u8]) -> Result<(), String> {
        let (Some(receiver), Some(follow)) = (&mut self.receiver, &mut self.follow) else { return Ok(()) };
        receiver.accept(body)?;
        self.silence.is_broken();
        let read = receiver.by_ref().try_for_each(|(tick, bytes)| Tick::decode(&bytes).map(|record| follow.stream(tick, record)));
        if read.is_err() {
            self.receiver = None;
            self.history_due = true;
        }
        read
    }

    fn take_past(&mut self, part: Part) -> Result<(), String> {
        let epoch = self.epoch();
        self.newest = self.newest.max(part.until);
        let (Some(want), Some(follow)) = (&mut self.want, &mut self.follow) else { return Ok(()) };
        if part.id != want.id || part.part != want.next_part {
            return Ok(());
        }
        self.silence.is_broken();
        if want.fresh && part.part == 0 {
            self.receiver = Some(TickReceiver::with_epoch(epoch, part.until));
        }
        want.next_part += 1;
        want.tail.extend_from_slice(&part.bytes);
        let (mut used, mut known) = (0, None);
        while let Some((tick, orders, length)) = take_recorded(&want.tail[used..])? {
            follow.past(tick, orders);
            known = Some(tick + 1);
            used += length;
        }
        want.tail.drain(..used);
        want.done = part.part + 1 == part.parts;
        if want.done {
            follow.past_until(want.from, part.until, Some(part.hash));
        } else if let Some(known) = known {
            follow.past_until(want.from, known, None);
        }
        Ok(())
    }

    pub fn turn(&mut self, now_ms: f64, net: &mut Net) {
        self.rhythm.turn(now_ms);
        let Some(host) = self.host.filter(|_| self.host_open) else {
            self.away_since.get_or_insert(now_ms);
            return;
        };
        if !self.welcomed {
            if self.hello_at.is_none_or(|at| now_ms - at >= HELLO_EVERY_MS) {
                self.hello_at = Some(now_ms);
                net.send_frame_to(host, &Frame::Hello { role: ROLE_JOINER, seed: self.life, protocol: GAME_PROTOCOL });
            }
            return;
        }
        self.send_asks(host, now_ms, net);
        let Some(follow) = &mut self.follow else { return };
        let is_underway = self.want.as_ref().is_some_and(|want| want.next_part > 0);
        let stalled = self.silence.is_a_stall(now_ms, if is_underway { PART_STALL_MS } else { STALL_MS });
        let mends = follow.take_history_due();
        if let Some(want) = self.want.as_ref().filter(|want| stalled && want.next_part == 0 && !self.history_due && !mends) {
            self.silence.starts_again();
            net.send_frame_to(host, &Frame::Want { from: want.from, id: want.id, fresh: want.fresh });
            return;
        }
        self.history_due |= self.want.is_none() && self.rhythm.take_slowed_down() && self.life == u64::MAX;
        if self.history_due || stalled || mends {
            let fresh = self.history_due || stalled || self.want.as_ref().is_some_and(|want| want.fresh);
            self.history_due = false;
            self.silence.starts_again();
            self.want_id += 1;
            let from = follow.known_until();
            self.want = Some(Want { id: self.want_id, from, fresh, next_part: 0, told: 0, done: false, tail: Vec::new() });
            net.send_frame_to(host, &Frame::Want { from, id: self.want_id, fresh });
        }
        if let Some(want) = &mut self.want
            && want.next_part > want.told
        {
            want.told = want.next_part;
            net.send_frame_to(host, &Frame::PastAck { id: want.id, parts: want.next_part });
        }
        if self.want.as_ref().is_some_and(|want| want.done) {
            self.want = None;
        }
        if let Some(body) = self.receiver.as_mut().and_then(|receiver| receiver.ack(now_ms)) {
            net.send_frame_unreliable(host, &Frame::TicksAck { at_ms: now_ms as u64, body });
        }
    }
}
