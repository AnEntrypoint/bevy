use std::collections::BTreeMap;

use jayzee_world::stream::{pause_ms, turns_owed, TickSender, UplinkReceiver, WINDOW};

use crate::shell::plugin::TICKS_PER_SECOND;

use super::frames::{read_orders, Frame, WireOrder, GAME_PROTOCOL, ROLE_HOST, ROLE_JOINER};
use super::past::{record, Index, Tick, Transfer};
use super::stale::{sift, Asked, Trip};
use super::transport::{Net, PeerChange};

pub const HASH_EVERY: u64 = 8;
const HELLO_EVERY_MS: f64 = 2000.0;
const UNITS_TOLD_MAX: usize = 64;
const BEHIND_MAX: u64 = WINDOW - 64;
pub const ABSENT_TICKS_MAX: u32 = 600 * TICKS_PER_SECOND as u32;
pub const STAYS_TICKS: u32 = 60 * TICKS_PER_SECOND as u32;
const ORDERS_PER_TICK_MAX: usize = 1024;
const ORDERS_HELD_MAX: usize = 8 * ORDERS_PER_TICK_MAX;

pub fn life_of(incarnation: u64) -> u32 {
    (incarnation / 1000) as u32
}

#[derive(Default)]
struct Guest {
    open: bool,
    greeted: bool,
    hello_at: Option<f64>,
    life: u64,
    trip: Trip,
    newest: BTreeMap<u32, u64>,
    asks: UplinkReceiver,
    past: Option<Past>,
    absent: u32,
    stayed: u32,
}

struct Past {
    transfer: Transfer,
    joins_at: Option<u64>,
}

#[derive(Default)]
pub struct HostHeard {
    pub orders: Vec<Asked>,
    pub chats: Vec<(u32, Vec<u8>)>,
    pub actions: Vec<(u32, Vec<u8>)>,
    pub greeted: Vec<u32>,
    pub refused: u32,
    pub error: Option<String>,
}

pub struct HostLink {
    session: u64,
    guests: BTreeMap<u32, Guest>,
    sender: Option<TickSender>,
    index: Index,
    hash: Option<u64>,
    held: Vec<Asked>,
    turned_at: Option<f64>,
}

impl HostLink {
    pub fn new(session: u64) -> HostLink {
        HostLink { session, guests: BTreeMap::new(), sender: None, index: Index::default(), hash: None, held: Vec::new(), turned_at: None }
    }

    fn paused(&self, now_ms: f64) -> f64 {
        self.turned_at.map_or(0.0, |at| pause_ms(now_ms - at))
    }

    pub fn is_live(&self) -> bool {
        self.sender.is_some()
    }

    pub fn has_returned(&self, peer: u32) -> bool {
        self.guests.get(&peer).is_some_and(|guest| guest.greeted || (guest.open && guest.absent <= ABSENT_TICKS_MAX))
    }

    pub fn count_tick(&mut self) {
        for guest in self.guests.values_mut() {
            if guest.greeted {
                guest.stayed = guest.stayed.saturating_add(1);
                if guest.stayed >= STAYS_TICKS {
                    guest.absent = 0;
                }
            } else {
                guest.stayed = 0;
                guest.absent = guest.absent.saturating_add(1);
            }
        }
    }

    pub fn is_here(&self, peer: u32) -> bool {
        self.guests.get(&peer).is_some_and(|guest| guest.greeted)
    }

    pub fn here(&self) -> impl Iterator<Item = u32> + '_ {
        self.guests.iter().filter(|(_, guest)| guest.greeted).map(|(&peer, _)| peer)
    }

    pub fn change(&mut self, change: PeerChange) {
        let (PeerChange::Open(peer) | PeerChange::Closed(peer)) = change;
        if let Some(sender) = &mut self.sender {
            sender.leave(peer);
        }
        let guest = self.guests.entry(peer).or_default();
        guest.open = matches!(change, PeerChange::Open(_));
        (guest.greeted, guest.hello_at, guest.past) = (false, None, None);
    }

    pub fn go_live(&mut self, first: u64, hash: u64) {
        let mut sender = TickSender::with_epoch(life_of(self.session), first);
        for peer in self.here() {
            sender.join(peer, first);
        }
        self.sender = Some(sender);
        self.index = Index::new(first);
        self.hash = Some(hash);
    }

    pub fn tells_hash_of(tick: u64) -> bool {
        (tick + 1).is_multiple_of(HASH_EVERY)
    }

    pub fn lacks_hash_for(&self, frame: &Result<Frame, String>) -> bool {
        self.is_live() && self.hash.is_none() && matches!(frame, Ok(Frame::Want { .. }))
    }

    pub fn hashed(&mut self, hash: u64) {
        self.hash = Some(hash);
    }

    pub fn take_orders(&mut self, now_ms: f64, net: &mut Net) -> Vec<(u32, WireOrder)> {
        let guests = &self.guests;
        let told = |peer: u32, unit: u32| guests.get(&peer).and_then(|guest| guest.newest.get(&unit)).copied();
        let sifted = sift(&mut self.held, ORDERS_PER_TICK_MAX, told, now_ms);
        for (peer, orders) in sifted.dropped {
            if self.is_here(peer) {
                net.send_frame_to(peer, &Frame::Dropped { orders });
            }
        }
        sifted.orders
    }

    pub fn push(&mut self, tick: u64, orders: Vec<WireOrder>, hash: Option<u64>, replay: &mut Vec<u8>) -> bool {
        self.hash = hash;
        self.index.next = tick + 1;
        let told = Tick { orders, hash: hash.filter(|_| HostLink::tells_hash_of(tick)) };
        let sent = self.sender.as_mut().is_some_and(|sender| sender.push(tick, told.encode()));
        if !told.orders.is_empty() {
            self.index.note(tick, replay.len());
            record(replay, tick, told.orders);
        }
        sent
    }

    pub fn receive(&mut self, peer: u32, frame: Result<Frame, String>, replay: &[u8], now_ms: f64, net: &mut Net, heard: &mut HostHeard) {
        if let Err(why) = self.take(peer, frame, replay, now_ms, net, heard) {
            heard.refused += 1;
            heard.error = Some(why);
        }
    }

    fn take(&mut self, peer: u32, frame: Result<Frame, String>, replay: &[u8], now_ms: f64, net: &mut Net, heard: &mut HostHeard) -> Result<(), String> {
        let frame = frame?;
        let paused = self.paused(now_ms);
        let guest = self.guests.get_mut(&peer).filter(|guest| guest.open).ok_or_else(|| "a frame from a peer that is not connected".to_owned())?;
        if let Frame::Hello { role: ROLE_JOINER, seed, protocol } = frame {
            if protocol != GAME_PROTOCOL {
                return Err(format!("a player's page speaks protocol {protocol}, this one {GAME_PROTOCOL}"));
            }
            if guest.life != seed {
                (guest.life, guest.trip) = (seed, Trip::default());
                guest.newest.clear();
                guest.past = None;
                if let Some(sender) = &mut self.sender {
                    sender.leave(peer);
                }
            }
            guest.greeted = true;
            net.send_frame_to(peer, &Frame::Welcome { peer, session: self.session, live: self.sender.is_some() });
            heard.greeted.push(peer);
            return Ok(());
        }
        if !guest.greeted {
            return match frame {
                Frame::Hello { .. } | Frame::Asks { .. } | Frame::TicksAck { .. } => Ok(()),
                _ => Err("a frame from a peer that has not said hello".to_owned()),
            };
        }
        match frame {
            Frame::Orders { orders, .. } => heard.orders.extend(orders.into_iter().map(|order| Asked { peer, order, at_ms: 0, due_ms: now_ms })),
            Frame::Asks { at_ms, newest, body } => {
                guest.asks.accept(&body)?;
                guest.trip.sample(at_ms, now_ms);
                if guest.newest.len() + newest.len() > UNITS_TOLD_MAX {
                    guest.newest.clear();
                }
                guest.newest.extend(newest.into_iter().take(UNITS_TOLD_MAX));
                for (_, bytes) in guest.asks.by_ref() {
                    let (at_ms, orders) = bytes.split_first_chunk::<8>().ok_or_else(|| "a request has no time".to_owned())?;
                    let at_ms = u64::from_le_bytes(*at_ms);
                    let due_ms = guest.trip.expected_at(at_ms, now_ms) + paused;
                    heard.orders.extend(read_orders(orders)?.into_iter().map(|order| Asked { peer, order, at_ms, due_ms }));
                }
            }
            Frame::Chat { body } => heard.chats.push((peer, body)),
            Frame::Lobby { body } => heard.actions.push((peer, body)),
            Frame::TicksAck { at_ms, body } => {
                guest.trip.sample(at_ms, now_ms);
                if let Some(sender) = &mut self.sender {
                    sender.on_ack(peer, &body);
                }
            }
            Frame::Want { from, id, fresh } => {
                if guest.past.as_ref().is_some_and(|past| past.transfer.id == id) {
                    return Ok(());
                }
                let Some(sender) = self.sender.as_mut() else { return Ok(()) };
                let until = self.index.next;
                if from > until {
                    return Err("history asked from a tick that has not run".to_owned());
                }
                let hash = self.hash.ok_or_else(|| "history asked before the world was hashed".to_owned())?;
                if fresh {
                    sender.leave(peer);
                }
                guest.past = Some(Past { transfer: Transfer::new(id, from, until, hash, self.index.since(from, replay)), joins_at: fresh.then_some(until) });
            }
            Frame::PastAck { id, parts } => {
                if let Some(past) = guest.past.as_mut().filter(|past| past.transfer.id == id) {
                    past.transfer.on_ack(parts);
                    if let Some((sender, until)) = self.sender.as_mut().zip(past.joins_at.take()) {
                        sender.join(peer, until);
                    }
                }
            }
            Frame::Hello { .. } => {}
            _ => return Err("a frame only the host may send".to_owned()),
        }
        Ok(())
    }

    pub fn hold(&mut self, orders: Vec<Asked>) -> u32 {
        let room = ORDERS_HELD_MAX.saturating_sub(self.held.len());
        let lost = orders.len().saturating_sub(room);
        self.held.extend(orders.into_iter().take(room));
        lost as u32
    }

    pub fn turn(&mut self, now_ms: f64, net: &mut Net) {
        let turns = turns_owed(self.paused(now_ms));
        self.turned_at = Some(now_ms);
        for (&peer, guest) in self.guests.iter_mut().filter(|(_, guest)| guest.open) {
            if !guest.greeted {
                if guest.hello_at.is_none_or(|at| now_ms - at >= HELLO_EVERY_MS) {
                    guest.hello_at = Some(now_ms);
                    net.send_frame_to(peer, &Frame::Hello { role: ROLE_HOST, seed: self.session, protocol: GAME_PROTOCOL });
                }
                continue;
            }
            if let Some(body) = guest.asks.ack() {
                net.send_frame_unreliable(peer, &Frame::AsksAck { body });
            }
            if let Some(past) = &mut guest.past {
                for frame in past.transfer.turn(turns) {
                    net.send_frame_to(peer, &frame);
                }
            }
            guest.past.take_if(|past| past.transfer.is_done());
        }
        let Some(sender) = &mut self.sender else { return };
        let mut floor = sender.next_tick();
        for (&peer, guest) in &self.guests {
            if let Some(until) = guest.past.as_ref().and_then(|past| past.joins_at) {
                floor = floor.min(until);
            }
            let Some(state) = sender.peer(peer) else { continue };
            if state.behind > BEHIND_MAX {
                sender.leave(peer);
                continue;
            }
            floor = floor.min(state.next_tick);
            while let Some(body) = sender.packet(peer, now_ms) {
                net.send_frame_unreliable(peer, &Frame::Ticks { body });
            }
        }
        sender.forget(floor);
    }
}
