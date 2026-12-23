use super::lying::{LYING_MAX_MM, Lying};
use super::shapes::REACH_MAX_MM;
use super::wire::{self, Hello, Letter, Pose, Refused, put_block, put_refused, take, take_block, take_refused};
use jayzee_world::clock::TICK_MS;
use jayzee_world::event::{Act, WorldEvent};
use jayzee_world::place::{BodyKey, Ground, Place, Shapes};
use jayzee_world::state::{self, EVENTS_PER_TICK_MAX, Gate, Happening, LivingWorld, Part, Refusal, is_sane};
use jayzee_world::stream::{BulkReceiver, BulkSender, IDLE_RATE, PacketKind, SharedClock, TickReceiver, TickSender, Uplink, UplinkReceiver};
use jayzee_world::walk::edge;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub const DIGEST_EVERY_TICKS: u64 = 64;
const EVENTS_PER_TICK: usize = EVENTS_PER_TICK_MAX as usize;
const TICKS_PER_UPDATE: usize = 64;
const HISTORY_TICKS: u64 = 4096;
const LEDGERS: usize = 8;
const HELD_ACTS: usize = 64;
const REFUSED_KEPT: usize = 64;
const REFUSED_PER_TICK: usize = 2;
const REFUSED_KNOWN: usize = 256;
const HAS_DIGEST: u8 = 1;
const HAS_REFUSED: u8 = 2;
const HELD_ACT_MS: f64 = 20_000.0;
const GHOST_MS: f64 = 30_000.0;
const HELLO_MS: f64 = 10_000.0;
const SILENCE_MS: f64 = 12_000.0;
const SNAPSHOT_MS: f64 = 8_000.0;
const REPAIR_MS: f64 = 15_000.0;
const BULK_PER_UPDATE: usize = 8;
const SPARE_SECONDS_MAX: f64 = 4.0;
const KEPT_BODIES: usize = 256;
const HOST_ACTOR: u16 = 0;
const _: () = assert!(LYING_MAX_MM == state::LYING_MAX_MM);
const SNAPSHOT: u8 = 1;
const REPAIR: u8 = 2;
const LEDGER: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Alone,
    Host,
    Guest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Around(Place, i32),
    Body(BodyKey),
}

pub trait Stand: Shapes {
    fn has(&self, need: Need) -> bool;
    fn allows(&self, place: Place) -> bool;
    fn length_mm(&self, body: BodyKey) -> Option<i32>;
}

#[derive(Clone, Debug, PartialEq)]
pub enum Mail {
    Opened,
    Closed,
    Data(Vec<u8>),
    Host,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Parcel {
    pub to: u32,
    pub reliable: bool,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Moved(u32, Pose),
    Named(u32, String),
    Left(u32),
    Joined(u32),
    Bodies(Vec<u8>),
}

#[derive(Clone, Debug)]
struct Spare {
    tokens: f64,
    counted_ms: Option<f64>,
    sure: VecDeque<Vec<u8>>,
    loose: Option<Vec<u8>>,
}

impl Spare {
    fn new() -> Spare {
        Spare { tokens: IDLE_RATE, counted_ms: None, sure: VecDeque::new(), loose: None }
    }

    fn turn(&mut self, now_ms: f64, spent: usize) {
        let elapsed_ms = (now_ms - self.counted_ms.replace(now_ms).unwrap_or(now_ms)).max(0.0);
        self.tokens = (self.tokens + elapsed_ms * IDLE_RATE / 1000.0).min(IDLE_RATE * (elapsed_ms / 1000.0).clamp(1.0, SPARE_SECONDS_MAX));
        self.tokens = (self.tokens - spent as f64).max(-IDLE_RATE);
    }

    fn next(&mut self) -> Option<(bool, Vec<u8>)> {
        let reliable = !self.sure.is_empty();
        let size = self.sure.front().or(self.loose.as_ref())?.len() as f64;
        if size > self.tokens {
            return None;
        }
        self.tokens -= size;
        let bytes = if reliable { self.sure.pop_front() } else { self.loose.take() };
        bytes.map(|bytes| (reliable, bytes))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ghost {
    pub seq: u32,
    pub act: Act,
    pub since_ms: f64,
}

#[derive(Clone, Debug)]
struct Held {
    seq: u32,
    act: Act,
    since_ms: f64,
}

struct Answer {
    seq: u32,
    why: Refusal,
    told_tick: Option<u64>,
}

struct Guest {
    actor: u16,
    requests: UplinkReceiver,
    held: VecDeque<Held>,
    refused: Vec<Answer>,
    life: u32,
    stands: Option<Place>,
    sending: Option<BulkSender>,
    receiving: BulkReceiver,
    snapshot_ms: f64,
    greeted: Option<u32>,
}

struct Hosting {
    sender: TickSender,
    started_ms: Option<f64>,
    guests: BTreeMap<u32, Guest>,
    own: VecDeque<Held>,
    ledgers: VecDeque<(u64, Vec<(Part, u64)>)>,
    actors: u16,
    gate: Gate,
}

#[derive(Default)]
struct Joining {
    host: Option<u32>,
    receiver: Option<TickReceiver>,
    bulk: BulkReceiver,
    sending: Option<BulkSender>,
    clock: SharedClock,
    actor: u16,
    joined: bool,
    asked_ms: Option<f64>,
    heard_ms: f64,
    waiting: Option<Blob>,
    broken: Option<Broken>,
    repair: Option<(u64, Vec<(Part, Vec<u8>)>)>,
    mended_tick: Option<u64>,
}

struct Broken {
    since_ms: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Blob {
    tick: u64,
    digest: Option<u64>,
    refused: Vec<Refused>,
    events: Vec<WorldEvent>,
}

impl Blob {
    fn write(&self) -> Vec<u8> {
        if self.digest.is_none() && self.refused.is_empty() && self.events.is_empty() {
            return Vec::new();
        }
        let digest = if self.digest.is_some() { HAS_DIGEST } else { 0 };
        let refused = if self.refused.is_empty() { 0 } else { HAS_REFUSED };
        let mut out = vec![digest | refused];
        if let Some(digest) = self.digest {
            out.extend_from_slice(&digest.to_le_bytes());
        }
        if !self.refused.is_empty() {
            out.push(self.refused.len() as u8);
            self.refused.iter().for_each(|refused| put_refused(&mut out, *refused));
        }
        self.events.iter().for_each(|event| event.encode(&mut out));
        out
    }

    fn read(tick: u64, bytes: &[u8]) -> Blob {
        let mut input = bytes;
        let [holds] = take(&mut input).unwrap_or([0]);
        let digest = if holds & HAS_DIGEST == 0 { None } else { take(&mut input).map(u64::from_le_bytes) };
        let [count] = if holds & HAS_REFUSED == 0 { [0] } else { take(&mut input).unwrap_or([0]) };
        let refused = (0..count).map_while(|_| take_refused(&mut input)).collect();
        let mut events = Vec::new();
        while let Some(event) = WorldEvent::decode(&mut input) {
            events.push(WorldEvent { tick, ..event });
        }
        events.sort_by_key(WorldEvent::order);
        Blob { tick, digest, refused, events }
    }
}

fn write_ledger(ledger: &[(Part, u64)]) -> Vec<u8> {
    let mut out = vec![LEDGER];
    for (part, hash) in ledger {
        part.encode(&mut out);
        out.extend_from_slice(&hash.to_le_bytes());
    }
    out
}

fn read_ledger(mut input: &[u8]) -> Option<Vec<(Part, u64)>> {
    let mut ledger = Vec::new();
    while !input.is_empty() {
        ledger.push((Part::decode(&mut input)?, u64::from_le_bytes(take(&mut input)?)));
    }
    Some(ledger)
}

fn differing(ours: &[(Part, u64)], theirs: &[(Part, u64)]) -> Vec<Part> {
    let mut hashes: BTreeMap<Part, [Option<u64>; 2]> = BTreeMap::new();
    for (side, ledger) in [ours, theirs].into_iter().enumerate() {
        for (part, hash) in ledger {
            hashes.entry(*part).or_default()[side] = Some(*hash);
        }
    }
    hashes.into_iter().filter(|(_, [ours, theirs])| ours != theirs).map(|(part, _)| part).collect()
}

fn chunks_due(sending: &mut BulkSender, now_ms: f64) -> impl Iterator<Item = Vec<u8>> + '_ {
    let share = BULK_PER_UPDATE * sending.turns(now_ms);
    std::iter::from_fn(move || sending.packet(now_ms)).take(share)
}

fn write_act(act: Act) -> Vec<u8> {
    let mut out = Vec::new();
    WorldEvent { tick: 0, actor: 0, seq: 0, act }.encode(&mut out);
    out
}

fn act_needs(act: Act) -> Option<Need> {
    match act {
        Act::Dig { .. } | Act::Front { .. } => None,
        Act::Strike { body, .. } => Some(Need::Body(body)),
        Act::Ignite { .. } | Act::Douse { .. } => LivingWorld::act_reach(&act).map(|(place, reach_mm)| Need::Around(place, reach_mm - REACH_MAX_MM)),
    }
}

fn is_fire(act: Act) -> bool {
    matches!(act, Act::Ignite { .. } | Act::Douse { .. })
}

fn act_place(act: Act, shapes: &dyn Stand) -> Option<Place> {
    match act {
        Act::Dig { at, .. } => Some(at),
        Act::Strike { body, .. } => shapes.shape(body).map(|shape| shape.root.place),
        Act::Ignite { at, .. } | Act::Douse { at, .. } => Some(at.place),
        Act::Front { .. } => None,
    }
}

fn world_needs(world: &LivingWorld) -> Vec<Need> {
    let around = world.fire_reaches().into_iter().map(|(root, reach_mm)| Need::Around(root, reach_mm - REACH_MAX_MM));
    world.needs().into_iter().map(Need::Body).chain(around).collect()
}

enum Verdict {
    Wait,
    Refuse(Refusal),
    Take,
}

impl Guest {
    fn new(actor: u16) -> Guest {
        Guest {
            actor,
            requests: UplinkReceiver::new(),
            held: VecDeque::new(),
            refused: Vec::new(),
            life: 0,
            stands: None,
            sending: None,
            receiving: BulkReceiver::new(),
            snapshot_ms: f64::NEG_INFINITY,
            greeted: None,
        }
    }

    fn open_requests(&mut self, now_ms: f64) {
        while self.refused.len() < REFUSED_KEPT
            && let Some((seq, request)) = self.requests.next()
        {
            match WorldEvent::decode(&mut request.as_slice()) {
                Some(event) if self.held.len() < HELD_ACTS => self.held.push_back(Held { seq, act: event.act, since_ms: now_ms }),
                Some(_) => self.refuse(seq, Refusal::Crowded),
                None => self.refuse(seq, Refusal::Absurd),
            }
        }
    }

    fn refuse(&mut self, seq: u32, why: Refusal) {
        self.refused.push(Answer { seq, why, told_tick: None });
    }
}

impl Hosting {
    fn new(epoch: u32, first_tick: u64) -> Hosting {
        Hosting { sender: TickSender::with_epoch(epoch, first_tick), started_ms: None, guests: BTreeMap::new(), own: VecDeque::new(), ledgers: VecDeque::new(), actors: HOST_ACTOR, gate: Gate::new(HOST_ACTOR) }
    }

    fn tell_refused(&mut self, tick: u64) -> Vec<Refused> {
        for (peer, guest) in &mut self.guests {
            if let Some(state) = self.sender.peer(*peer) {
                guest.refused.retain(|answer| answer.told_tick.is_none_or(|told| told >= state.next_tick));
            }
        }
        let untold = |guest: &'_ mut Guest| -> Option<Refused> {
            let actor = guest.actor;
            let answer = guest.refused.iter_mut().find(|answer| answer.told_tick.is_none())?;
            answer.told_tick = Some(tick);
            Some(Refused { actor, seq: answer.seq, why: answer.why })
        };
        let mut guests: Vec<&mut Guest> = self.guests.values_mut().filter(|guest| guest.refused.iter().any(|answer| answer.told_tick.is_none())).collect();
        if !guests.is_empty() {
            let turn = (tick % guests.len() as u64) as usize;
            guests.rotate_left(turn);
        }
        guests.into_iter().take(REFUSED_PER_TICK).filter_map(untold).collect()
    }

    fn collect(&mut self, world: &LivingWorld, now_ms: f64, shapes: &dyn Stand) -> (Vec<WorldEvent>, Vec<(Option<u32>, u32, Refusal)>) {
        let tick = world.clock.tick;
        let fire = self.own.iter().chain(self.guests.values().flat_map(|guest| &guest.held)).any(|held| is_fire(held.act));
        let lying = Lying::over(world, shapes, fire);
        let (mut events, mut refused) = (Vec::new(), Vec::new());
        let mut open: Vec<(Option<u32>, u16, Option<Place>, &mut VecDeque<Held>)> = vec![(None, HOST_ACTOR, None, &mut self.own)];
        open.extend(self.guests.iter_mut().map(|(peer, guest)| (Some(*peer), guest.actor, guest.stands, &mut guest.held)));
        while events.len() < EVENTS_PER_TICK && !open.is_empty() {
            open.retain_mut(|(peer, actor, stands, held)| {
                let Some(first) = held.front() else { return false };
                let event = WorldEvent { tick, actor: *actor, seq: first.seq, act: first.act };
                match judge(&mut self.gate, &event, world, now_ms - first.since_ms, *stands, &lying) {
                    Verdict::Take => events.push(event),
                    Verdict::Refuse(why) => refused.push((*peer, first.seq, why)),
                    Verdict::Wait => return false,
                }
                held.pop_front();
                true
            });
        }
        events.sort_by_key(WorldEvent::order);
        (events, refused)
    }
}

fn judge(gate: &mut Gate, event: &WorldEvent, world: &LivingWorld, waited_ms: f64, stands: Option<Place>, shapes: &dyn Stand) -> Verdict {
    let later = |why: Refusal| if waited_ms < HELD_ACT_MS { Verdict::Wait } else { Verdict::Refuse(why) };
    let unplaced = event.actor != HOST_ACTOR && stands.is_none();
    if unplaced || act_needs(event.act).is_some_and(|need| !shapes.has(need)) {
        return later(Refusal::Unknown);
    }
    let place = act_place(event.act, shapes);
    if place.is_some_and(|place| !shapes.allows(place)) {
        return Verdict::Refuse(Refusal::Absurd);
    }
    let stands = stands.map(|stands| place.filter(|place| place.face != stands.face).and_then(|place| edge::seen_from(stands, place.face)).unwrap_or(stands));
    match gate.admit(event.actor, event, world, stands, shapes) {
        Ok(()) => Verdict::Take,
        Err(why @ (Refusal::TooFast | Refusal::Crowded)) => later(why),
        Err(why) => Verdict::Refuse(why),
    }
}

pub struct Session {
    role: Role,
    world: LivingWorld,
    life: u32,
    hosting: Hosting,
    joining: Joining,
    uplink: Uplink,
    own_seq: u32,
    bulk_id: u32,
    peers: BTreeSet<u32>,
    kept_host: Option<u32>,
    claimants: BTreeSet<u32>,
    names: BTreeMap<u32, String>,
    name: String,
    ghosts: Vec<Ghost>,
    out: Vec<Parcel>,
    spare: BTreeMap<u32, Spare>,
    news: Vec<News>,
    repairs: u32,
    refusals: u32,
    known_refused: BTreeSet<u32>,
    last_refusal: Option<Refusal>,
    lost: BTreeSet<Part>,
}

impl Session {
    pub fn new(role: Role, seed: u64, life: u32, name: &str) -> Session {
        let world = LivingWorld::new(seed);
        let first_tick = world.clock.tick;
        Session {
            role,
            world,
            life,
            hosting: Hosting::new(life, first_tick),
            joining: Joining::default(),
            uplink: Uplink::new(life),
            own_seq: 0,
            bulk_id: life,
            peers: BTreeSet::new(),
            kept_host: None,
            claimants: BTreeSet::new(),
            names: BTreeMap::new(),
            name: name.to_owned(),
            ghosts: Vec::new(),
            out: Vec::new(),
            spare: BTreeMap::new(),
            news: Vec::new(),
            repairs: 0,
            refusals: 0,
            known_refused: BTreeSet::new(),
            last_refusal: None,
            lost: BTreeSet::new(),
        }
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn world(&self) -> &LivingWorld {
        &self.world
    }

    pub fn changed(&mut self) -> Vec<Part> {
        let mut parts = std::mem::take(&mut self.lost);
        parts.extend(self.world.changed());
        parts.into_iter().collect()
    }

    pub fn refusals(&self) -> u32 {
        self.refusals
    }

    pub fn last_refusal(&self) -> Option<Refusal> {
        self.last_refusal
    }

    pub fn joined(&self) -> bool {
        self.role != Role::Guest || self.joining.joined
    }

    pub fn kept_host(&self) -> Option<u32> {
        self.kept_host
    }

    pub fn host_is_here(&self) -> bool {
        self.kept_host.is_some_and(|host| self.peers.contains(&host))
    }

    fn host_heard(&self) -> Option<u32> {
        self.kept_host.or(self.joining.host)
    }

    pub fn rival_host(&self) -> Option<u32> {
        match (self.role, self.host_heard()) {
            (Role::Host, _) => self.claimants.first().copied(),
            (_, Some(host)) => self.claimants.iter().find(|claimant| **claimant != host).copied(),
            (_, None) => None,
        }
    }

    pub fn repairs(&self) -> u32 {
        self.repairs
    }

    pub fn ghosts(&self) -> &[Ghost] {
        &self.ghosts
    }

    pub fn name_of(&self, peer: u32) -> &str {
        self.names.get(&peer).map_or("", String::as_str)
    }

    pub fn join_progress(&self) -> (u32, u32) {
        self.joining.bulk.progress()
    }

    pub fn room_ms(&mut self, now_ms: f64) -> Option<f64> {
        match self.role {
            Role::Guest => self.joining.clock.read(now_ms),
            _ => self.hosting.started_ms.map(|started| (now_ms - started).max(0.0)),
        }
    }

    pub fn lag_ms(&mut self, now_ms: f64) -> f64 {
        let confirmed = self.world.clock.tick as f64 * TICK_MS;
        self.room_ms(now_ms).map_or(0.0, |room| (room - confirmed).max(0.0))
    }

    pub fn needs_later(&self) -> Vec<Need> {
        self.world.bodies().take(KEPT_BODIES).map(|(body, _)| Need::Body(body)).collect()
    }

    pub fn needs(&self) -> Vec<Need> {
        let mut needs = world_needs(&self.world);
        let guests = self.hosting.guests.values().filter_map(|guest| guest.held.front());
        needs.extend(self.hosting.own.front().into_iter().chain(guests).filter_map(|held| act_needs(held.act)));
        needs.extend(self.joining.waiting.iter().flat_map(|blob| &blob.events).filter_map(|event| act_needs(event.act)));
        needs
    }

    pub fn act(&mut self, act: Act, now_ms: f64) -> Option<u32> {
        if !is_sane(&act) || !self.joined() {
            return None;
        }
        let seq = if self.role == Role::Guest {
            self.uplink.push(write_act(act))?
        } else {
            if self.hosting.own.len() >= HELD_ACTS {
                return None;
            }
            self.own_seq += 1;
            self.hosting.own.push_back(Held { seq: self.own_seq, act, since_ms: now_ms });
            self.own_seq
        };
        self.ghosts.push(Ghost { seq, act, since_ms: now_ms });
        Some(seq)
    }

    pub fn tell_pose(&mut self, pose: &Pose) {
        let bytes = wire::pose(pose);
        for &to in &self.peers {
            self.out.push(Parcel { to, reliable: false, bytes: bytes.clone() });
        }
    }

    pub fn tell_card(&mut self) {
        let bytes = wire::card(&self.name, self.role == Role::Host);
        for &to in &self.peers {
            self.out.push(Parcel { to, reliable: false, bytes: bytes.clone() });
        }
    }

    pub fn epoch(&self) -> u32 {
        self.hosting.sender.epoch()
    }

    pub fn post_bodies(&mut self, to: u32, reliable: bool, bytes: Vec<u8>) {
        if !self.peers.contains(&to) {
            return;
        }
        let spare = self.spare.entry(to).or_insert_with(Spare::new);
        if reliable {
            spare.sure.push_back(bytes);
        } else {
            spare.loose = Some(bytes);
        }
    }

    pub fn outgoing(&mut self, now_ms: f64) -> Vec<Parcel> {
        let mut out = std::mem::take(&mut self.out);
        for (&to, spare) in &mut self.spare {
            spare.turn(now_ms, out.iter().filter(|parcel| parcel.to == to).map(|parcel| parcel.bytes.len()).sum());
            out.extend(std::iter::from_fn(|| spare.next()).map(|(reliable, bytes)| Parcel { to, reliable, bytes }));
        }
        out
    }

    pub fn news(&mut self) -> Vec<News> {
        std::mem::take(&mut self.news)
    }

    pub fn receive(&mut self, from: u32, mail: Mail, now_ms: f64) {
        match mail {
            Mail::Opened => {
                self.peers.insert(from);
                self.post(from, true, wire::card(&self.name, self.role == Role::Host));
                if !self.joining.joined || self.host_heard() == Some(from) {
                    self.joining.asked_ms = None;
                }
            }
            Mail::Closed => {
                self.peers.remove(&from);
                self.claimants.remove(&from);
                self.spare.remove(&from);
                self.hosting.sender.leave(from);
                if let Some(guest) = self.hosting.guests.get_mut(&from) {
                    guest.sending = None;
                    guest.snapshot_ms = f64::NEG_INFINITY;
                    guest.greeted = None;
                }
                if self.joining.host == Some(from) {
                    self.joining.sending = None;
                    self.joining.asked_ms = None;
                    if self.kept_host.is_none() {
                        self.joining.host = None;
                        self.joining.bulk = BulkReceiver::default();
                    }
                }
                self.news.push(News::Left(from));
            }
            Mail::Host => self.keep_host(from),
            Mail::Data(bytes) => match wire::read(&bytes) {
                Some(Letter::Hello(hello)) if self.role == Role::Host => self.greet(from, hello, now_ms),
                Some(Letter::Pose(pose)) => {
                    if let Some(guest) = self.hosting.guests.get_mut(&from) {
                        guest.stands = Some(pose.spot.place);
                    }
                    self.news.push(News::Moved(from, pose));
                }
                Some(Letter::Card { name, hosts }) => {
                    if hosts {
                        self.claimants.insert(from);
                    } else {
                        self.claimants.remove(&from);
                    }
                    self.names.insert(from, name.clone());
                    self.news.push(News::Named(from, name));
                }
                Some(Letter::Stream(kind)) => self.stream(from, kind, &bytes, now_ms),
                Some(Letter::Bodies) if self.role == Role::Guest && self.joining.host == Some(from) => self.news.push(News::Bodies(bytes)),
                _ => {}
            },
        }
    }

    fn keep_host(&mut self, peer: u32) {
        if self.role != Role::Guest {
            return;
        }
        if self.host_heard().is_some_and(|host| host != peer) {
            self.joining.host = None;
            self.joining.bulk = BulkReceiver::default();
            self.start_over();
        }
        self.kept_host = Some(peer);
    }

    fn refuse(&mut self, seq: u32, why: Refusal) {
        if !self.known_refused.insert(seq) {
            return;
        }
        if self.known_refused.len() > REFUSED_KNOWN {
            self.known_refused.pop_first();
        }
        self.ghosts.retain(|ghost| ghost.seq != seq);
        self.refusals += 1;
        self.last_refusal = Some(why);
    }

    fn hear_refused(&mut self, blob: &Blob, actor: u16) {
        for refused in blob.refused.iter().filter(|refused| refused.actor == actor) {
            self.refuse(refused.seq, refused.why);
        }
    }

    fn post(&mut self, to: u32, reliable: bool, bytes: Vec<u8>) {
        self.out.push(Parcel { to, reliable, bytes });
    }

    fn next_bulk(&mut self) -> u32 {
        self.bulk_id = self.bulk_id.wrapping_add(1);
        self.bulk_id
    }

    fn greet(&mut self, from: u32, hello: Hello, now_ms: f64) {
        self.peers.insert(from);
        let next_actor = self.hosting.actors.saturating_add(1);
        let actors = &mut self.hosting.actors;
        let guest = self.hosting.guests.entry(from).or_insert_with(|| {
            *actors = next_actor;
            Guest::new(next_actor)
        });
        let mut resumes = false;
        if hello.epoch == self.hosting.sender.epoch() && hello.next_tick > 0 {
            guest.sending = None;
            resumes = self.hosting.sender.join(from, hello.next_tick);
        }
        if std::mem::replace(&mut guest.life, hello.life) != hello.life {
            guest.refused.clear();
            guest.held.clear();
        }
        let is_new = guest.greeted.replace(hello.life) != Some(hello.life);
        if !resumes && now_ms - guest.snapshot_ms >= SNAPSHOT_MS {
            self.send_snapshot(from, now_ms);
        }
        if is_new {
            self.news.push(News::Joined(from));
        }
    }

    fn send_snapshot(&mut self, to: u32, now_ms: f64) {
        let id = self.next_bulk();
        let tick = self.world.clock.tick;
        let Some(guest) = self.hosting.guests.get_mut(&to) else { return };
        let mut bytes = vec![SNAPSHOT];
        bytes.extend_from_slice(&self.hosting.sender.epoch().to_le_bytes());
        bytes.extend_from_slice(&guest.actor.to_le_bytes());
        bytes.extend_from_slice(&self.world.snapshot());
        guest.snapshot_ms = now_ms;
        guest.refused.iter_mut().for_each(|answer| answer.told_tick = None);
        guest.sending = BulkSender::new(id, tick, bytes);
        self.hosting.sender.join(to, tick);
    }

    fn stream(&mut self, from: u32, kind: PacketKind, bytes: &[u8], now_ms: f64) {
        if self.role == Role::Host {
            let Some(guest) = self.hosting.guests.get_mut(&from) else { return };
            match kind {
                PacketKind::TicksAck => {
                    self.hosting.sender.on_ack(from, bytes);
                }
                PacketKind::Requests => {
                    if guest.requests.accept(bytes).is_ok() {
                        guest.open_requests(now_ms);
                    }
                }
                PacketKind::BulkAck => {
                    if let Some(sending) = guest.sending.as_mut() {
                        sending.on_ack(bytes);
                    }
                }
                PacketKind::Bulk => {
                    if guest.receiving.accept(bytes).is_ok()
                        && let Some((tick, whole)) = guest.receiving.finish()
                    {
                        self.compare(from, tick, &whole, now_ms);
                    }
                }
                PacketKind::Ticks | PacketKind::RequestsAck => {}
            }
        } else if self.role == Role::Guest {
            self.hear_host(from, kind, bytes, now_ms);
        }
    }

    fn compare(&mut self, from: u32, tick: u64, whole: &[u8], now_ms: f64) {
        let ours = self.hosting.ledgers.iter().find(|(at, _)| *at == tick).map(|(_, ledger)| ledger.clone());
        let theirs = whole.strip_prefix(&[LEDGER]).and_then(read_ledger);
        let (Some(ours), Some(theirs)) = (ours, theirs) else {
            self.send_snapshot(from, now_ms);
            return;
        };
        let mut bytes = vec![REPAIR];
        for part in differing(&ours, &theirs) {
            part.encode(&mut bytes);
            put_block(&mut bytes, &self.world.encode_part(part));
        }
        let id = self.next_bulk();
        if let Some(guest) = self.hosting.guests.get_mut(&from) {
            guest.sending = BulkSender::new(id, self.world.clock.tick, bytes);
        }
    }

    fn hear_host(&mut self, from: u32, kind: PacketKind, bytes: &[u8], now_ms: f64) {
        if self.host_heard().is_some_and(|host| host != from) {
            return;
        }
        let joining = &mut self.joining;
        match kind {
            PacketKind::Ticks if joining.host == Some(from) => {
                if let Some(receiver) = joining.receiver.as_mut() {
                    if receiver.accept(bytes).is_ok() {
                        joining.heard_ms = now_ms;
                    } else if receiver.restarted().is_some() {
                        self.start_over();
                    }
                }
            }
            PacketKind::RequestsAck if joining.host == Some(from) => {
                self.uplink.on_ack(bytes);
            }
            PacketKind::BulkAck if joining.host == Some(from) => {
                if let Some(sending) = joining.sending.as_mut() {
                    sending.on_ack(bytes);
                }
            }
            PacketKind::Bulk => {
                if joining.bulk.accept(bytes).is_err() {
                    return;
                }
                joining.host = Some(from);
                joining.heard_ms = now_ms;
                joining.asked_ms = Some(now_ms);
                if !joining.joined && joining.receiver.is_none() {
                    joining.receiver = joining.bulk.tick().map(TickReceiver::new);
                }
                if let Some((tick, whole)) = joining.bulk.finish() {
                    self.open_bulk(tick, &whole);
                }
            }
            _ => {}
        }
    }

    fn start_over(&mut self) {
        let bulk = std::mem::take(&mut self.joining.bulk);
        self.joining = Joining { host: self.joining.host, bulk, ..Joining::default() };
        self.life = self.life.wrapping_add(1);
        self.uplink = Uplink::new(self.life);
        self.ghosts.clear();
        self.known_refused.clear();
    }

    fn open_bulk(&mut self, tick: u64, whole: &[u8]) {
        let mut input = whole;
        match take(&mut input) {
            Some([SNAPSHOT]) => {
                let read = (|| {
                    let epoch = u32::from_le_bytes(take(&mut input)?);
                    let actor = u16::from_le_bytes(take(&mut input)?);
                    Some((epoch, actor, LivingWorld::restore(input)?))
                })();
                let Some((epoch, actor, world)) = read.filter(|(_, _, world)| world.clock.tick == tick) else {
                    self.joining.asked_ms = None;
                    return;
                };
                let joining = &mut self.joining;
                let fits = joining.receiver.as_ref().is_some_and(|receiver| receiver.next_tick() == tick && receiver.epoch().is_none_or(|known| known == epoch));
                let mut passed: Vec<Blob> = joining.waiting.take().into_iter().collect();
                if !fits {
                    if let Some(receiver) = joining.receiver.as_mut() {
                        passed.extend(receiver.map(|(tick, bytes)| Blob::read(tick, &bytes)));
                    }
                    joining.receiver = Some(TickReceiver::with_epoch(epoch, tick));
                }
                (joining.actor, joining.joined) = (actor, true);
                (joining.waiting, joining.broken, joining.repair, joining.mended_tick) = (None, None, None, None);
                self.lost.extend(self.world.chunk_hashes().into_iter().map(|(part, _)| part));
                self.world = world;
                passed.iter().for_each(|blob| self.hear_refused(blob, actor));
                self.kept_host = self.kept_host.or(self.joining.host);
            }
            Some([REPAIR]) if self.joining.broken.is_some() => {
                let mut parts = Vec::new();
                while !input.is_empty() {
                    let (Some(part), Some(bytes)) = (Part::decode(&mut input), take_block(&mut input)) else { return };
                    parts.push((part, bytes.to_vec()));
                }
                self.joining.repair = Some((tick, parts));
                self.joining.broken = None;
            }
            _ => {}
        }
    }

    pub fn update(&mut self, now_ms: f64, ground: &dyn Ground, shapes: &dyn Stand) -> Vec<(u64, Happening)> {
        self.ghosts.retain(|ghost| now_ms - ghost.since_ms < GHOST_MS);
        if self.role == Role::Guest {
            self.keep_joined(now_ms);
            let happened = self.confirm(now_ms, ground, shapes);
            self.write_host(now_ms);
            happened
        } else {
            let happened = self.host(now_ms, ground, shapes);
            self.write_guests(now_ms);
            happened
        }
    }

    fn step(&mut self, events: &[WorldEvent], actor: u16, ground: &dyn Ground, shapes: &dyn Stand) -> Vec<(u64, Happening)> {
        let tick = self.world.clock.tick;
        self.ghosts.retain(|ghost| !events.iter().any(|event| event.actor == actor && event.seq == ghost.seq));
        let fire = events.iter().any(|event| is_fire(event.act)) || self.world.fires().next().is_some();
        let lying = Lying::over(&self.world, shapes, fire);
        let happened = self.world.step(events, ground, &lying);
        for happening in &happened {
            if let Happening::Refused { actor: refused, seq, why } = *happening
                && refused == actor
            {
                self.refuse(seq, why);
            }
        }
        happened.into_iter().map(|happening| (tick, happening)).collect()
    }

    fn host(&mut self, now_ms: f64, ground: &dyn Ground, shapes: &dyn Stand) -> Vec<(u64, Happening)> {
        let started = *self.hosting.started_ms.get_or_insert(now_ms - self.world.clock.tick as f64 * TICK_MS);
        let mut happened = Vec::new();
        self.hosting.guests.values_mut().for_each(|guest| guest.open_requests(now_ms));
        for _ in 0..TICKS_PER_UPDATE {
            let tick = self.world.clock.tick;
            if now_ms - started < tick as f64 * TICK_MS || !world_needs(&self.world).into_iter().all(|need| shapes.has(need)) {
                break;
            }
            let (events, refused) = self.hosting.collect(&self.world, now_ms, shapes);
            for (peer, seq, why) in refused {
                match peer {
                    Some(from) => {
                        if let Some(guest) = self.hosting.guests.get_mut(&from) {
                            guest.refuse(seq, why);
                        }
                    }
                    None => self.refuse(seq, why),
                }
            }
            let digest = (tick % DIGEST_EVERY_TICKS == 0 && !self.hosting.guests.is_empty()).then(|| {
                self.hosting.ledgers.push_back((tick, self.world.chunk_hashes()));
                if self.hosting.ledgers.len() > LEDGERS {
                    self.hosting.ledgers.pop_front();
                }
                self.world.hash()
            });
            let refused = self.hosting.tell_refused(tick);
            self.hosting.sender.push(tick, Blob { tick, digest, refused, events: events.clone() }.write());
            self.hosting.sender.forget(tick.saturating_sub(HISTORY_TICKS));
            happened.extend(self.step(&events, HOST_ACTOR, ground, shapes));
        }
        happened
    }

    fn write_guests(&mut self, now_ms: f64) {
        let mut stranded = Vec::new();
        for (&to, guest) in &mut self.hosting.guests {
            if !self.peers.contains(&to) {
                continue;
            }
            if self.hosting.sender.peer(to).is_some_and(|state| state.stranded) {
                stranded.push(to);
            }
            let ticks = std::iter::from_fn(|| self.hosting.sender.packet(to, now_ms));
            self.out.extend(ticks.chain(guest.requests.ack()).map(|bytes| Parcel { to, reliable: false, bytes }));
            let chunks = guest.sending.iter_mut().flat_map(|sending| chunks_due(sending, now_ms));
            self.out.extend(chunks.chain(guest.receiving.ack()).map(|bytes| Parcel { to, reliable: true, bytes }));
            if guest.sending.as_ref().is_some_and(BulkSender::done) {
                guest.sending = None;
            }
        }
        for to in stranded {
            self.send_snapshot(to, now_ms);
        }
    }

    fn keep_joined(&mut self, now_ms: f64) {
        let joining = &mut self.joining;
        let quiet = now_ms - joining.heard_ms > SILENCE_MS;
        let lost = joining.broken.as_ref().is_some_and(|broken| now_ms - broken.since_ms > REPAIR_MS);
        if (joining.joined && !quiet && !lost && joining.asked_ms.is_some()) || joining.asked_ms.is_some_and(|asked| now_ms - asked < HELLO_MS) {
            return;
        }
        let keeps = joining.joined && !lost;
        let hello = match joining.receiver.as_ref().filter(|_| keeps) {
            Some(receiver) => Hello { life: self.life, epoch: receiver.epoch().unwrap_or(0), next_tick: receiver.next_tick() },
            None => Hello { life: self.life, epoch: 0, next_tick: 0 },
        };
        if !joining.joined {
            joining.receiver = None;
            if quiet && self.kept_host.is_none() {
                joining.host = None;
                joining.bulk = BulkReceiver::default();
            }
        }
        let asked: Vec<u32> = match self.kept_host.or(joining.host) {
            Some(host) => self.peers.get(&host).copied().into_iter().collect(),
            None => self.peers.iter().copied().collect(),
        };
        if !asked.is_empty() {
            joining.asked_ms = Some(now_ms);
        }
        for to in asked {
            self.post(to, true, wire::hello(hello));
        }
    }

    fn confirm(&mut self, now_ms: f64, ground: &dyn Ground, shapes: &dyn Stand) -> Vec<(u64, Happening)> {
        let mut happened = Vec::new();
        for _ in 0..TICKS_PER_UPDATE {
            let joining = &mut self.joining;
            if !joining.joined || joining.broken.is_some() {
                break;
            }
            let Some(blob) = joining.waiting.take().or_else(|| joining.receiver.as_mut()?.next().map(|(tick, bytes)| Blob::read(tick, &bytes))) else { break };
            if let Some((_, parts)) = joining.repair.take_if(|(tick, _)| *tick <= blob.tick) {
                for (part, bytes) in parts {
                    self.world.adopt_part(part, &bytes);
                }
                joining.mended_tick = Some(blob.tick);
                self.repairs += 1;
            }
            let events_need = blob.events.iter().filter_map(|event| act_needs(event.act));
            if !world_needs(&self.world).into_iter().chain(events_need).all(|need| shapes.has(need)) {
                joining.waiting = Some(blob);
                break;
            }
            if joining.repair.is_none() && blob.digest.is_some_and(|digest| digest != self.world.hash()) {
                joining.waiting = Some(blob);
                self.ask_repair(now_ms);
                break;
            }
            let actor = joining.actor;
            self.hear_refused(&blob, actor);
            happened.extend(self.step(&blob.events, actor, ground, shapes));
        }
        happened
    }

    fn ask_repair(&mut self, now_ms: f64) {
        let tick = self.world.clock.tick;
        let id = self.next_bulk();
        self.joining.broken = Some(Broken { since_ms: now_ms });
        if self.joining.mended_tick.is_some_and(|mended| tick - mended < 2 * DIGEST_EVERY_TICKS) {
            self.joining.mended_tick = None;
            self.joining.broken = Some(Broken { since_ms: f64::NEG_INFINITY });
            self.joining.asked_ms = None;
            return;
        }
        self.joining.sending = BulkSender::new(id, tick, write_ledger(&self.world.chunk_hashes()));
    }

    fn write_host(&mut self, now_ms: f64) {
        let Some(to) = self.joining.host.filter(|host| self.peers.contains(host)) else { return };
        let joining = &mut self.joining;
        if let Some(receiver) = joining.receiver.as_mut() {
            self.out.extend(receiver.ack(now_ms).map(|bytes| Parcel { to, reliable: false, bytes }));
            if let Some(sample) = receiver.clock_sample() {
                joining.clock.sample(sample);
            }
        }
        if joining.joined {
            self.out.extend(std::iter::from_fn(|| self.uplink.packet(now_ms)).map(|bytes| Parcel { to, reliable: false, bytes }));
        }
        let chunks = joining.sending.iter_mut().flat_map(|sending| chunks_due(sending, now_ms));
        self.out.extend(chunks.chain(joining.bulk.ack()).map(|bytes| Parcel { to, reliable: true, bytes }));
        if joining.sending.as_ref().is_some_and(BulkSender::done) {
            joining.sending = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planet_living::shapes::PlanetShapes;
    use crate::planet_bodies::host::{Changes, Field, Host};
    use crate::planet_living::shapes::tests::{CHART, one_tree, one_trunk};
    use jayzee_world::bodies::turn::{length, sub};
    use jayzee_world::bodies::{Id, Kind, Mode, Post, Pusher, Receiver, Scene, Walked, laid};
    use jayzee_world::lossy::{GOOD, LossyLink, MEASURED, PROFILES, Profile, ReliableLink};
    use jayzee_world::place::Spot;

    const HERE: Place = Place { face: 4, u: 30_000_000, v: 52_000_000 };
    const FRAME_MS: f64 = 25.0;
    const STANDING: Pose = Pose { room_ms: 0.0, spot: Spot { place: HERE, height_mm: 2_000 }, velocity: [0; 3], yaw_q16: 0, pitch_deg: 0, grounded: true, tool: 0, works: 0 };

    struct Flat;

    impl Ground for Flat {
        fn height_mm(&self, _: Place) -> i32 {
            2_000
        }
    }

    struct Room {
        sessions: Vec<Session>,
        loose: BTreeMap<(usize, usize), LossyLink>,
        sure: BTreeMap<(usize, usize), ReliableLink>,
        shapes: PlanetShapes,
        tree: BodyKey,
        now_ms: f64,
        host_hashes: BTreeMap<u64, u64>,
        dug: Vec<usize>,
        stands: Vec<Pose>,
        walks: bool,
        sent: BTreeMap<(usize, usize), usize>,
    }

    fn dig(east_mm: i32) -> Act {
        Act::Dig { at: HERE.moved(6_000 + east_mm, 3_000), radius_mm: 500, depth_mm: 120 }
    }

    impl Room {
        fn new(guests: usize, profile: Profile) -> Room {
            Room::among(one_tree(HERE, 2_000), guests, profile)
        }

        fn among((shapes, tree): (PlanetShapes, BodyKey), guests: usize, profile: Profile) -> Room {
            let count = guests + 1;
            let ways: Vec<(usize, usize)> = (0..count).flat_map(|from| (0..count).filter(move |to| *to != from).map(move |to| (from, to))).collect();
            let seed = |(from, to): (usize, usize)| (from * 16 + to + 1) as u64;
            Room {
                sessions: (0..count).map(|index| Session::new(if index == 0 { Role::Host } else { Role::Guest }, 5, 100 + index as u32, "walker")).collect(),
                loose: ways.iter().map(|way| (*way, LossyLink::new(seed(*way), profile))).collect(),
                sure: ways.iter().map(|way| (*way, ReliableLink::new(seed(*way) + 900, profile))).collect(),
                shapes,
                tree,
                now_ms: 0.0,
                host_hashes: BTreeMap::new(),
                dug: vec![0; count],
                stands: vec![STANDING; count],
                walks: false,
                sent: BTreeMap::new(),
            }
        }

        fn meet(&mut self, a: usize, b: usize) {
            let now = self.now_ms;
            self.sessions[a].receive(b as u32, Mail::Opened, now);
            self.sessions[b].receive(a as u32, Mail::Opened, now);
        }

        fn part(&mut self, a: usize, b: usize) {
            let now = self.now_ms;
            self.sessions[a].receive(b as u32, Mail::Closed, now);
            self.sessions[b].receive(a as u32, Mail::Closed, now);
        }

        fn act(&mut self, who: usize, act: Act) -> Option<u32> {
            self.sessions[who].act(act, self.now_ms)
        }

        fn run(&mut self, seconds: f64, faithful: bool) {
            for frame in 0..(seconds * 1000.0 / FRAME_MS) as u32 {
                self.now_ms += FRAME_MS;
                let now = self.now_ms;
                let loose = self.loose.iter_mut().map(|(way, link)| (*way, link.arrive(now)));
                let sure = self.sure.iter_mut().map(|(way, link)| (*way, link.arrive(now)));
                let arrived: Vec<_> = loose.chain(sure).collect();
                for ((from, to), letters) in arrived {
                    for bytes in letters {
                        self.sessions[to].receive(from as u32, Mail::Data(bytes), now);
                    }
                }
                for index in 0..self.sessions.len() {
                    let happened = self.sessions[index].update(now, &Flat, &self.shapes);
                    self.dug[index] += happened.iter().filter(|(_, happening)| matches!(happening, Happening::Dug { .. })).count();
                    if if self.walks { now % 100.0 == 0.0 } else { frame % 40 == 0 } {
                        let pose = Pose { room_ms: now, ..self.stands[index] };
                        self.sessions[index].tell_pose(&pose);
                    }
                    for Parcel { to, reliable, bytes } in self.sessions[index].outgoing(now) {
                        let way = (index, to as usize);
                        *self.sent.entry(way).or_default() += bytes.len();
                        if reliable {
                            self.sure.get_mut(&way).unwrap().send(now, bytes);
                        } else {
                            self.loose.get_mut(&way).unwrap().send(now, bytes);
                        }
                    }
                    let (tick, hash) = (self.sessions[index].world().clock.tick, self.sessions[index].world().hash());
                    if index == 0 {
                        self.host_hashes.insert(tick, hash);
                    } else if faithful && self.sessions[index].joined() {
                        assert_eq!(self.host_hashes.get(&tick), Some(&hash), "guest {index} at tick {tick}");
                    }
                }
            }
        }

        fn agrees(&self, guest: usize) -> bool {
            let world = self.sessions[guest].world();
            self.sessions[guest].joined() && self.host_hashes.get(&world.clock.tick) == Some(&world.hash())
        }
    }

    #[test]
    fn every_guest_holds_the_hosts_world_at_every_tick_on_every_network() {
        for (name, profile) in PROFILES {
            let mut room = Room::new(2, profile);
            room.meet(0, 1);
            room.meet(1, 2);
            room.run(20.0, true);
            for turn in 0..8 {
                room.act(0, dig(turn * 300));
                room.act(1, dig(-turn * 400));
                room.run(1.0, true);
            }
            room.act(1, Act::Ignite { at: Spot { place: HERE, height_mm: 2_600 }, radius_mm: 600, power: 255 });
            room.act(0, Act::Strike { body: room.tree, point: [0, 900, 0], direction: [127, 0, 0], energy: 150 });
            room.meet(0, 2);
            room.run(65.0, true);
            for guest in [1, 2] {
                let behind = room.sessions[0].world().clock.tick - room.sessions[guest].world().clock.tick;
                assert!(room.agrees(guest) && behind < 320, "{name}: guest {guest} is {behind} ticks behind");
                assert!(room.sessions[guest].ghosts().is_empty(), "{name}: {:?}", room.sessions[guest].ghosts());
                assert_eq!(room.sessions[guest].repairs(), 0, "{name}");
            }
            assert!(room.dug[0] >= 8 && room.sessions[2].world().sand.chunks().count() > 0, "{name}");
        }
    }

    #[test]
    fn a_world_that_went_wrong_is_mended_part_by_part() {
        let mut room = Room::new(1, GOOD);
        room.meet(0, 1);
        room.act(0, dig(0));
        room.run(6.0, true);
        room.sessions[1].world.sand.dig(&Flat, HERE.moved(40_000, 0), 700, 300);
        room.sessions[1].world.rehash();
        assert!(!room.agrees(1));
        room.run(20.0, false);
        assert!(room.agrees(1));
        assert_eq!(room.sessions[1].repairs(), 1);
        room.run(5.0, true);
    }

    #[test]
    fn only_the_host_turns_the_weather_and_the_guest_learns_why() {
        let mut room = Room::new(1, GOOD);
        room.meet(0, 1);
        room.run(4.0, true);
        let calm = room.sessions[0].world().front;
        room.act(1, Act::Front { kind: 2 }).unwrap();
        room.run(4.0, true);
        assert_eq!((room.sessions[1].refusals(), room.sessions[1].last_refusal()), (1, Some(Refusal::HostOnly)));
        assert!(room.sessions[0].world().front == calm && room.sessions[1].ghosts().is_empty());
        room.act(0, Act::Front { kind: 2 }).unwrap();
        room.run(4.0, true);
        assert!(room.sessions[1].world().front != calm);
    }

    #[test]
    fn a_refusal_in_flight_when_the_link_closes_is_heard_once_after_the_guest_returns() {
        for history_is_gone in [false, true] {
            let mut room = Room::new(1, GOOD);
            room.meet(0, 1);
            room.run(4.0, true);
            let seq = room.act(1, Act::Front { kind: 2 }).unwrap();
            while room.sessions[0].hosting.guests[&1].refused.iter().all(|answer| answer.told_tick.is_none()) {
                room.run(FRAME_MS / 1000.0, true);
                assert!(room.now_ms < 10_000.0, "the host never refused");
            }
            for way in [(0, 1), (1, 0)] {
                room.loose.insert(way, LossyLink::new(7, GOOD));
                room.sure.insert(way, ReliableLink::new(8, GOOD));
            }
            room.part(0, 1);
            room.run(1.0, false);
            assert_eq!(room.sessions[1].refusals(), 0);
            if history_is_gone {
                room.sessions[0].hosting.sender.forget(u64::MAX);
            }
            room.meet(0, 1);
            room.run(30.0, false);
            assert_eq!((room.sessions[1].refusals(), room.sessions[1].last_refusal()), (1, Some(Refusal::HostOnly)), "history gone: {history_is_gone}");
            assert!(room.agrees(1) && room.sessions[0].hosting.guests[&1].refused.is_empty());
            room.sessions[1].refuse(seq, Refusal::HostOnly);
            assert_eq!(room.sessions[1].refusals(), 1);
        }
    }

    #[test]
    fn a_burst_of_acts_is_spread_over_ticks_and_none_is_lost() {
        let mut room = Room::new(1, GOOD);
        room.meet(0, 1);
        room.run(4.0, true);
        for turn in 0..55 {
            room.act(1, dig(turn * 50)).unwrap();
        }
        room.run(1.5, true);
        assert!(room.dug[0] >= 16 && room.dug[0] < 55, "{}", room.dug[0]);
        room.run(12.0, true);
        assert_eq!((room.dug[0], room.dug[1], room.sessions[1].refusals()), (55, 55, 0));
    }

    #[test]
    fn a_joined_guest_takes_no_world_from_another_peer() {
        let mut room = Room::new(2, GOOD);
        room.meet(0, 1);
        room.meet(1, 2);
        room.run(5.0, true);
        let mut rogue = vec![SNAPSHOT];
        rogue.extend_from_slice(&77u32.to_le_bytes());
        rogue.extend_from_slice(&1u16.to_le_bytes());
        rogue.extend_from_slice(&LivingWorld::new(99).snapshot());
        let mut sender = BulkSender::new(4_000, 0, rogue).unwrap();
        let now = room.now_ms;
        for packet in std::iter::from_fn(|| sender.packet(now)).take(16).collect::<Vec<_>>() {
            room.sessions[1].receive(2, Mail::Data(packet), now);
        }
        assert_eq!(room.sessions[1].world().clock.seed, 5);
        room.run(3.0, true);
        assert!(room.agrees(1));
    }

    fn with_a_second_host() -> Room {
        let mut room = Room::new(2, GOOD);
        room.sessions[2] = Session::new(Role::Host, 99, 300, "other");
        room
    }

    #[test]
    fn a_guest_keeps_its_host_when_the_host_is_gone_and_another_claims_the_room() {
        let mut room = with_a_second_host();
        room.meet(0, 1);
        room.run(5.0, false);
        assert_eq!((room.sessions[1].kept_host(), room.sessions[1].rival_host()), (Some(0), None));
        room.meet(1, 2);
        room.run(5.0, false);
        assert!(room.agrees(1));
        assert_eq!(room.sessions[1].rival_host(), Some(2));
        room.part(0, 1);
        room.run(40.0, false);
        let guest = &room.sessions[1];
        assert_eq!((guest.world().clock.seed, guest.kept_host(), guest.host_is_here(), guest.rival_host()), (5, Some(0), false, Some(2)));
        room.sessions[1].receive(2, Mail::Host, room.now_ms);
        room.run(15.0, false);
        let guest = &room.sessions[1];
        assert!(guest.joined() && guest.host_is_here());
        assert_eq!((guest.world().clock.seed, guest.kept_host(), guest.rival_host()), (99, Some(2), None));
    }

    #[test]
    fn a_guest_that_remembers_its_host_waits_for_it() {
        let mut room = with_a_second_host();
        room.sessions[1].receive(0, Mail::Host, 0.0);
        room.meet(1, 2);
        room.run(25.0, false);
        assert!(!room.sessions[1].joined());
        assert_eq!(room.sessions[1].rival_host(), Some(2));
        room.meet(0, 1);
        room.run(12.0, false);
        assert!(room.agrees(1));
    }

    #[test]
    fn hosts_learn_of_each_other() {
        let mut room = with_a_second_host();
        room.meet(0, 2);
        room.run(2.0, false);
        assert_eq!((room.sessions[0].rival_host(), room.sessions[2].rival_host()), (Some(2), Some(0)));
        room.part(0, 2);
        assert_eq!(room.sessions[0].rival_host(), None);
    }

    #[test]
    fn a_peer_that_starts_a_world_and_falls_silent_does_not_hold_the_guest() {
        let mut room = Room::new(2, GOOD);
        room.meet(1, 2);
        let mut sender = BulkSender::new(4_000, 0, vec![SNAPSHOT; 20_000]).unwrap();
        let packet = sender.packet(0.0).unwrap();
        room.sessions[1].receive(2, Mail::Data(packet), 0.0);
        room.meet(0, 1);
        room.run(40.0, false);
        assert!(room.agrees(1));
        assert_eq!(room.sessions[1].kept_host(), Some(0));
    }

    #[test]
    fn a_felled_trunk_is_lit_at_its_far_end_in_every_world_alike() {
        let mut room = Room::among(one_trunk(HERE, 2_000), 1, GOOD);
        room.meet(0, 1);
        room.run(5.0, true);
        let body = room.tree;
        for blow in 0..60i16 {
            if room.sessions[0].world().has_fallen(body) {
                break;
            }
            let point = [((blow * 7) % 5 - 2) * 8, 1_000 + ((blow * 3) % 5 - 2) * 8, -150];
            room.act(0, Act::Strike { body, point, direction: [0, 0, 127], energy: 60 });
            room.run(0.5, true);
        }
        room.run(20.0, true);
        assert!(room.sessions[0].world().has_fallen(body));
        for heading in 0..24 {
            let turn = f64::from(heading) * std::f64::consts::TAU / 24.0;
            let place = HERE.moved((libm::cos(turn) * 4_800.0) as i32, (libm::sin(turn) * 4_800.0) as i32);
            room.act(0, Act::Ignite { at: Spot { place, height_mm: 2_150 }, radius_mm: 900, power: 255 });
            room.run(0.5, true);
        }
        assert!(room.sessions[0].world().is_burnt(body), "no torch lit the far end");
        room.run(10.0, true);
        assert!(room.agrees(1) && room.sessions[1].world().is_burnt(body));
        assert_eq!(room.sessions[1].repairs(), 0);
    }

    #[test]
    fn a_guest_sees_a_barrel_that_another_guest_pushes_over_a_lossy_link() {
        let mut room = Room::new(2, MEASURED);
        room.meet(0, 1);
        room.meet(0, 2);
        room.meet(1, 2);
        room.run(12.0, true);
        assert!(room.sessions[1].joined() && room.sessions[2].joined());

        let from = HERE.moved(8_000, 0);
        let (id, kind) = (Id::new(from.chunk(), 0).unwrap(), Kind::Barrel);
        let litter = [(id, kind, laid(kind, from, 16_384, &Flat))];
        let mut host = Host::new(0);
        let mut post = Post { epoch: room.sessions[0].epoch(), ..Post::default() };
        let mut receivers = [Receiver::default(), Receiver::default()];
        let mut drawn: Option<[f64; 3]> = None;
        let mut bytes_after_a_second = 0;
        room.walks = true;
        for frame in 0..1_400 {
            let walked = (f64::from(frame) * FRAME_MS * 1.5).min(6_000.0) as i32;
            room.stands[1].spot.place = HERE.moved(5_500 + walked, 0);
            room.run(FRAME_MS / 1000.0, true);
            let now = room.now_ms;
            for news in room.sessions[0].news() {
                match news {
                    News::Joined(peer) => post.opened.push(peer),
                    News::Moved(peer, pose) => post.walked.push(Walked { peer, room_ms: pose.room_ms, spot: pose.spot }),
                    _ => {}
                }
            }
            host.hear(&mut post, now);
            let world = room.sessions[0].world();
            let field = Field { world, ground: &Flat, shapes: &room.shapes, chart: &CHART };
            host.advance(&field, Pusher::of(STANDING.spot, [0; 3]), &litter, &Changes::default());
            host.tell(&mut post, now);
            for parcel in post.leaving.drain(..) {
                room.sessions[0].post_bodies(parcel.to, parcel.reliable, parcel.bytes);
            }
            for (receiver, session) in receivers.iter_mut().zip(&mut room.sessions[1..]) {
                for news in session.news() {
                    if let News::Bodies(bytes) = news {
                        assert!(receiver.accept(&bytes));
                    }
                }
            }
            if frame == 40 {
                bytes_after_a_second = room.sent[&(0, 2)];
            }
            let world = room.sessions[2].world();
            let scene = Scene { world, ground: &Flat, front: world.front, ticks: now / TICK_MS };
            if let Some(seen) = receivers[1].draw(id, &scene) {
                let step = drawn.map_or(0.0, |before| length(sub(seen.motion.at, before)));
                assert!(step < 0.4, "a jump of {step} m in frame {frame}");
                drawn = Some(seen.motion.at);
            }
        }
        let state = host.moved().get(id).unwrap().state;
        assert!(state.mode == Mode::Rest && state.spot.place.u - from.u > 1_000, "{state:?}");
        for receiver in &receivers {
            assert_eq!(receiver.state(id), Some((kind, state)));
        }
        let rate = (room.sent[&(0, 2)] - bytes_after_a_second) as f64 / ((1_400.0 - 41.0) * FRAME_MS / 1000.0);
        assert!(rate < IDLE_RATE, "{rate} bytes a second");
        assert!(room.agrees(1) && room.agrees(2));
    }

    #[test]
    fn packets_of_bodies_wait_for_everything_else_and_only_the_newest_loose_one_is_kept() {
        let mut host = Session::new(Role::Host, 5, 9, "host");
        let bytes = |session: &mut Session, now_ms: f64| session.outgoing(now_ms).into_iter().map(|parcel| (parcel.reliable, parcel.bytes.len())).collect::<Vec<_>>();
        host.post_bodies(7, false, vec![1; 10]);
        host.receive(7, Mail::Opened, 0.0);
        assert_eq!(bytes(&mut host, 0.0).len(), 1);
        host.post_bodies(7, false, vec![1; 20]);
        host.post_bodies(7, false, vec![1; 30]);
        host.post_bodies(7, true, vec![1; 40]);
        host.post(7, true, vec![1; 9_000]);
        assert_eq!(bytes(&mut host, 100.0), [(true, 9_000)]);
        assert!(bytes(&mut host, 1_000.0).is_empty());
        assert_eq!(bytes(&mut host, 1_200.0), [(true, 40), (false, 30)]);
    }

    #[test]
    fn a_guest_is_greeted_once_for_each_time_it_comes() {
        let mut room = Room::new(1, GOOD);
        let joined = |room: &mut Room| room.sessions[0].news().into_iter().filter(|news| *news == News::Joined(1)).count();
        room.meet(0, 1);
        room.run(25.0, true);
        assert_eq!(joined(&mut room), 1);
        room.part(0, 1);
        room.run(1.0, true);
        room.meet(0, 1);
        room.run(5.0, true);
        assert_eq!(joined(&mut room), 1);
    }

    #[test]
    fn a_blob_and_a_ledger_round_trip() {
        let event = WorldEvent { tick: 9, actor: 3, seq: 4, act: dig(0) };
        let refused = Refused { actor: 3, seq: 5, why: Refusal::TooFar };
        for digest in [None, Some(7)] {
            for refused in [Vec::new(), vec![refused; 2]] {
                for events in [Vec::new(), vec![event]] {
                    let blob = Blob { tick: 9, digest, refused: refused.clone(), events };
                    assert_eq!(Blob::read(9, &blob.write()), blob);
                }
            }
        }
        let ledger = LivingWorld::new(3).chunk_hashes();
        let bytes = write_ledger(&ledger);
        assert_eq!(read_ledger(&bytes[1..]), Some(ledger.clone()));
        assert_eq!(read_ledger(&bytes[1..bytes.len() - 1]), None);
        assert_eq!(differing(&ledger, &[]), vec![Part::Clock]);
    }
}
