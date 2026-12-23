use super::clock::TICK_MS;
use super::hash;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

pub const PACKET_MAX: usize = 1100;
pub const WINDOW: u64 = 1024;
pub const PART_BYTES: usize = 900;
pub const TICK_BYTES_MAX: usize = PART_BYTES * 64;
pub const REQUEST_BYTES_MAX: usize = 900;
pub const REQUEST_QUEUE_MAX: usize = 256;
pub const HELD_BYTES_MAX: usize = 1 << 20;
pub const BULK_CHUNK: usize = 1024;
pub const BULK_BYTES_MAX: usize = 16 << 20;
pub const HISTORY_TICKS_MAX: u64 = 16 * 3600 * 24;
pub const PEERS_MAX: usize = 64;
pub const IDLE_RATE: f64 = 1400.0;

const MAGIC: u8 = 0xb8;
const REQUEST_WINDOW: u32 = 64;
const SLOT_MS: f64 = 62.5;
const REPEAT_SLOTS: [f64; 4] = [0.0, 1.0, 3.0, 7.0];
const WATERMARK_MS: f64 = 100.0;
const KEEPALIVE_MS: f64 = 1000.0;
const SILENT_MS: f64 = 500.0;
const SILENT_BYTES: usize = 400;
const ACK_MS: f64 = 100.0;
const GAP_ACK_MS: f64 = 50.0;
const ROUND_MS: f64 = 1.0;
const RATE_MIN: f64 = 600.0;
const RATE_STARVED_MIN: f64 = 1050.0;
const RATE_MAX: f64 = 8000.0;
const RATE_PAUSED_MAX: f64 = 4000.0;
const PAUSE_MIN_MS: f64 = 250.0;
const PAUSE_PAID_MS: f64 = 4000.0;
const TOKENS_MAX: f64 = 2.0 * PACKET_MAX as f64;
const BUFFERED_MAX: usize = 3 * PACKET_MAX;
const RECORD_OVERHEAD: usize = 6;
const SENT_LOG: usize = 512;
const ACKED_PARTS: usize = 8;
const ROUND_TRIP_MAX_MS: f64 = 60_000.0;
const BULK_WINDOW_MIN: f64 = 2.0;
const BULK_WINDOW_FIRST: f64 = 4.0;
const BULK_WINDOW_MAX: f64 = 96.0;
const BULK_STALL_MS: f64 = 5000.0;
const CLOCK_SAMPLES: usize = 32;
const CLOCK_SLEW: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PacketKind {
    Ticks = 1,
    TicksAck = 2,
    Requests = 3,
    RequestsAck = 4,
    Bulk = 5,
    BulkAck = 6,
}

pub fn kind(packet: &[u8]) -> Option<PacketKind> {
    if packet.len() > PACKET_MAX || packet.first() != Some(&MAGIC) {
        return None;
    }
    match packet.get(1)? {
        1 => Some(PacketKind::Ticks),
        2 => Some(PacketKind::TicksAck),
        3 => Some(PacketKind::Requests),
        4 => Some(PacketKind::RequestsAck),
        5 => Some(PacketKind::Bulk),
        6 => Some(PacketKind::BulkAck),
        _ => None,
    }
}

fn begin(kind: PacketKind) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&[MAGIC, kind as u8]);
    out
}

fn body(packet: &[u8], expected: PacketKind) -> Option<&[u8]> {
    (kind(packet)? == expected).then(|| &packet[2..])
}

fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = input.split_first_chunk::<N>()?;
    *input = tail;
    Some(*head)
}

fn slice<'a>(input: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (head, tail) = input.split_at_checked(len)?;
    *input = tail;
    Some(head)
}

fn put_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn take_varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..63).step_by(7) {
        let [byte] = take(input)?;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn put_bits(out: &mut Vec<u8>, bits: &[u8]) {
    let used = bits.iter().rposition(|byte| *byte != 0).map_or(0, |last| last + 1);
    out.push(used as u8);
    out.extend_from_slice(&bits[..used]);
}

fn take_bits<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let [used] = take(input)?;
    if u64::from(used) * 8 > WINDOW {
        return None;
    }
    slice(input, usize::from(used))
}

fn set_bit(bits: &mut Vec<u8>, index: usize) {
    if bits.len() <= index / 8 {
        bits.resize(index / 8 + 1, 0);
    }
    bits[index / 8] |= 1 << (index % 8);
}

fn has_bit(bits: &[u8], index: usize) -> bool {
    bits.get(index / 8).is_some_and(|byte| byte >> (index % 8) & 1 == 1)
}

pub fn pause_ms(elapsed_ms: f64) -> f64 {
    if elapsed_ms > PAUSE_MIN_MS { elapsed_ms } else { 0.0 }
}

pub fn turns_owed(paused_ms: f64) -> usize {
    ((paused_ms.min(PAUSE_PAID_MS) / SLOT_MS) as usize).max(1)
}

fn hold_ms(since: Option<f64>, now_ms: f64) -> u16 {
    since.map_or(0.0, |at| (now_ms - at).clamp(0.0, 65535.0)) as u16
}

#[derive(Clone, Copy, Debug)]
struct Sent {
    first: f64,
    last: f64,
    count: u8,
}

impl Sent {
    fn again(sent: Option<Sent>, now_ms: f64) -> Sent {
        match sent {
            Some(sent) => Sent { last: now_ms, count: sent.count.saturating_add(1), ..sent },
            None => Sent { first: now_ms, last: now_ms, count: 1 },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Due {
    Late,
    Fresh,
    Repeat,
}

#[derive(Clone, Debug)]
struct Pace {
    smooth: f64,
    spread: f64,
    least: f64,
    sampled: bool,
    rate: f64,
    tokens: f64,
    turned_at: Option<f64>,
    adjusted_at: f64,
    heard_at: f64,
    paused: f64,
    owed: u32,
    starved: bool,
    log: VecDeque<(u32, f64)>,
    arrived_sent_at: f64,
    echo: Option<(f64, f64)>,
}

impl Pace {
    fn new() -> Pace {
        Pace {
            smooth: 800.0,
            spread: 400.0,
            least: 800.0,
            sampled: false,
            rate: IDLE_RATE,
            tokens: TOKENS_MAX,
            turned_at: None,
            adjusted_at: 0.0,
            heard_at: 0.0,
            paused: 0.0,
            owed: 0,
            starved: false,
            log: VecDeque::new(),
            arrived_sent_at: f64::NEG_INFINITY,
            echo: None,
        }
    }

    fn turn(&mut self, now_ms: f64) {
        let turned_at = self.turned_at.replace(now_ms).unwrap_or_else(|| {
            self.adjusted_at = now_ms;
            self.heard_at = now_ms;
            now_ms
        });
        let elapsed = (now_ms - turned_at).max(0.0);
        if elapsed > 0.0 {
            self.paused = pause_ms(elapsed);
            let paid = self.paused.min(PAUSE_PAID_MS);
            self.owed = (paid / self.interval()) as u32;
            self.tokens = (self.tokens + self.rate * elapsed / 1000.0).min(TOKENS_MAX.max(self.rate * paid / 1000.0));
        }
        if let Some((sent_at, hold)) = self.echo.take() {
            self.heard_at = now_ms;
            let longest = (now_ms - sent_at - hold).max(0.0);
            let shortest = (longest - self.paused).max(0.0);
            self.sample(if self.paused > 0.0 { self.smooth.clamp(shortest, longest) } else { longest });
        }
        if now_ms - self.adjusted_at >= 1000.0 {
            self.adjusted_at = now_ms;
            self.adjust(now_ms);
        }
    }

    fn sample(&mut self, round_trip_ms: f64) {
        let sample = round_trip_ms.clamp(0.0, ROUND_TRIP_MAX_MS);
        if !self.sampled {
            self.sampled = true;
            self.smooth = sample;
            self.spread = sample / 2.0;
            self.least = sample;
            return;
        }
        self.spread += ((sample - self.smooth).abs() - self.spread) / 4.0;
        self.smooth += (sample - self.smooth) / 8.0;
        self.least = sample.min(self.least + (self.smooth - self.least) * 0.002);
    }

    fn adjust(&mut self, now_ms: f64) {
        let starved = std::mem::take(&mut self.starved);
        let answered = now_ms - self.heard_at - self.paused < self.timeout();
        let ceiling = match starved && answered {
            true if self.paused > 0.0 => RATE_PAUSED_MAX,
            true => RATE_MAX,
            false => IDLE_RATE,
        };
        let floor = if starved { RATE_STARVED_MIN } else { RATE_MIN };
        self.rate = if self.congested() {
            (self.rate * 0.7).max(floor)
        } else if self.rate > ceiling {
            (self.rate * 0.8).max(ceiling)
        } else {
            (self.rate * 1.25 + 100.0).min(ceiling)
        };
    }

    fn congested(&self) -> bool {
        self.sampled && self.smooth > self.least * 1.5 + 250.0
    }

    fn timeout(&self) -> f64 {
        (self.smooth * 1.25 + 2.0 * self.spread + ACK_MS).clamp(400.0, 7000.0)
    }

    fn silent(&self, now_ms: f64) -> bool {
        now_ms - self.heard_at - self.paused > (3.0 * self.timeout()).clamp(3000.0, 10_000.0)
    }

    fn holds(&self, since: f64, silent: bool) -> bool {
        if silent { since < SILENT_MS } else { since < self.interval() && self.owed == 0 }
    }

    fn interval(&self) -> f64 {
        SLOT_MS * (IDLE_RATE / self.rate).clamp(1.0, 3.0)
    }

    fn sent(&mut self, serial: u32, now_ms: f64, bytes: usize) {
        self.tokens -= bytes as f64;
        self.owed = self.owed.saturating_sub(1);
        self.log.push_back((serial, now_ms));
        if self.log.len() > SENT_LOG {
            self.log.pop_front();
        }
    }

    fn arrived(&mut self, serial: u32, hold: u16) -> bool {
        let Ok(index) = self.log.binary_search_by_key(&serial, |(serial, _)| *serial) else {
            return false;
        };
        let sent_at = self.log[index].1;
        self.arrived_sent_at = self.arrived_sent_at.max(sent_at);
        self.echo = Some((sent_at, f64::from(hold)));
        true
    }

    fn due(&self, sent: Option<&Sent>, now_ms: f64) -> Option<Due> {
        let Some(sent) = sent else {
            return Some(Due::Fresh);
        };
        let overtaken = sent.last + self.spread.clamp(2.0 * SLOT_MS, 750.0) < self.arrived_sent_at;
        if overtaken || now_ms - sent.last >= self.timeout() {
            return Some(Due::Late);
        }
        let slot = REPEAT_SLOTS.get(usize::from(sent.count))?;
        (now_ms - sent.first >= slot * SLOT_MS - ROUND_MS).then_some(Due::Repeat)
    }

    fn admits(&mut self, due: Due, size: usize, room: usize, carries: bool) -> bool {
        let fits = size <= PACKET_MAX && (size <= room || !carries) && (due != Due::Repeat || size as f64 <= self.tokens);
        self.starved |= !fits && due != Due::Repeat;
        fits
    }
}

#[derive(Clone, Debug)]
struct Peer {
    next: u64,
    held: BTreeSet<u64>,
    parts: BTreeMap<u64, u64>,
    sent: BTreeMap<(u64, u8), Sent>,
    pace: Pace,
    sent_at: f64,
    told: u64,
    ack_serial: u32,
    ack_at: Option<f64>,
    buffered: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PeerState {
    pub next_tick: u64,
    pub behind: u64,
    pub round_trip_ms: f64,
    pub bytes_per_second: f64,
    pub stranded: bool,
}

#[derive(Clone, Debug)]
pub struct TickSender {
    epoch: u32,
    floor: u64,
    end: u64,
    blobs: BTreeMap<u64, Vec<u8>>,
    peers: BTreeMap<u32, Peer>,
    serial: u32,
    ticked_at: Option<f64>,
}

struct Wanted<'a> {
    due: Due,
    tick: u64,
    part: u8,
    parts: u8,
    piece: &'a [u8],
}

impl TickSender {
    pub fn new(first_tick: u64) -> TickSender {
        TickSender::with_epoch(0, first_tick)
    }

    pub fn with_epoch(epoch: u32, first_tick: u64) -> TickSender {
        TickSender { epoch, floor: first_tick, end: first_tick, blobs: BTreeMap::new(), peers: BTreeMap::new(), serial: 0, ticked_at: None }
    }

    pub fn epoch(&self) -> u32 {
        self.epoch
    }

    pub fn next_tick(&self) -> u64 {
        self.end
    }

    pub fn push(&mut self, tick: u64, bytes: Vec<u8>) -> bool {
        let Some(end) = tick.checked_add(1) else {
            return false;
        };
        if tick < self.end || bytes.len() > TICK_BYTES_MAX {
            return false;
        }
        if !bytes.is_empty() {
            self.blobs.insert(tick, bytes);
        }
        self.end = end;
        self.ticked_at = None;
        true
    }

    pub fn join(&mut self, peer: u32, from_tick: u64) -> bool {
        if from_tick < self.floor || (self.peers.len() >= PEERS_MAX && !self.peers.contains_key(&peer)) {
            return false;
        }
        self.peers.insert(
            peer,
            Peer {
                next: from_tick,
                held: BTreeSet::new(),
                parts: BTreeMap::new(),
                sent: BTreeMap::new(),
                pace: Pace::new(),
                sent_at: f64::NEG_INFINITY,
                told: from_tick,
                ack_serial: 0,
                ack_at: None,
                buffered: 0,
            },
        );
        true
    }

    pub fn leave(&mut self, peer: u32) {
        self.peers.remove(&peer);
    }

    pub fn buffered(&mut self, peer: u32, bytes: usize) {
        if let Some(peer) = self.peers.get_mut(&peer) {
            peer.buffered = bytes;
        }
    }

    pub fn peer(&self, peer: u32) -> Option<PeerState> {
        self.peers.get(&peer).map(|peer| PeerState {
            next_tick: peer.next,
            behind: self.end.saturating_sub(peer.next),
            round_trip_ms: peer.pace.smooth,
            bytes_per_second: peer.pace.rate,
            stranded: peer.next < self.floor,
        })
    }

    pub fn forget(&mut self, before_tick: u64) {
        let floor = before_tick.min(self.end);
        if floor > self.floor {
            self.blobs = self.blobs.split_off(&floor);
            self.floor = floor;
        }
    }

    pub fn history(&self, from_tick: u64) -> Option<Vec<u8>> {
        if from_tick < self.floor || from_tick > self.end {
            return None;
        }
        let mut out = Vec::new();
        out.extend_from_slice(&from_tick.to_le_bytes());
        out.extend_from_slice(&self.end.to_le_bytes());
        let mut next = from_tick;
        for (&tick, bytes) in self.blobs.range(from_tick..) {
            put_varint(&mut out, tick - next);
            put_varint(&mut out, bytes.len() as u64);
            out.extend_from_slice(bytes);
            next = tick + 1;
        }
        Some(out)
    }

    pub fn packet(&mut self, peer: u32, now_ms: f64) -> Option<Vec<u8>> {
        let ticked_at = *self.ticked_at.get_or_insert(now_ms);
        let to = self.peers.get_mut(&peer)?;
        to.pace.turn(now_ms);
        if to.ack_serial != 0 {
            to.ack_at.get_or_insert(now_ms);
        }
        if to.next < self.floor || to.next > self.end || to.buffered > BUFFERED_MAX {
            return None;
        }
        let silent = to.pace.silent(now_ms);
        let since = now_ms - to.sent_at + ROUND_MS;
        if to.pace.holds(since, silent) {
            return None;
        }

        let last = self.end.min(to.next.saturating_add(WINDOW));
        let mut filled = Vec::new();
        let mut wanted = Vec::new();
        for (&tick, bytes) in self.blobs.range(to.next..last) {
            set_bit(&mut filled, (tick - to.next) as usize);
            if to.held.contains(&tick) {
                continue;
            }
            let got = to.parts.get(&tick).copied().unwrap_or(0);
            let parts = bytes.len().div_ceil(PART_BYTES) as u8;
            for (part, piece) in (0u8..).zip(bytes.chunks(PART_BYTES)) {
                if got >> part & 1 == 1 {
                    continue;
                }
                if let Some(due) = to.pace.due(to.sent.get(&(tick, part)), now_ms) {
                    wanted.push(Wanted { due, tick, part, parts, piece });
                }
            }
        }
        if wanted.is_empty() && since < if self.end > to.told { WATERMARK_MS } else { KEEPALIVE_MS } {
            return None;
        }
        wanted.sort_by_key(|record| (record.due, record.tick, record.part));
        if to.pace.tokens <= 0.0 {
            to.pace.starved |= wanted.first().is_some_and(|record| record.due != Due::Repeat);
            return None;
        }

        self.serial = self.serial.wrapping_add(1).max(1);
        let mut out = begin(PacketKind::Ticks);
        out.extend_from_slice(&self.epoch.to_le_bytes());
        out.extend_from_slice(&self.serial.to_le_bytes());
        out.extend_from_slice(&to.ack_serial.to_le_bytes());
        out.extend_from_slice(&hold_ms(to.ack_at, now_ms).to_le_bytes());
        out.extend_from_slice(&self.end.to_le_bytes());
        out.extend_from_slice(&hold_ms(Some(ticked_at), now_ms).to_le_bytes());
        put_varint(&mut out, self.end - to.next);
        put_bits(&mut out, &filled);

        let room = if silent { SILENT_BYTES } else { PACKET_MAX };
        let mut carries = false;
        for record in wanted {
            let size = out.len() + record.piece.len() + RECORD_OVERHEAD;
            if !to.pace.admits(record.due, size, room, carries) {
                continue;
            }
            carries = true;
            let split = record.parts > 1;
            put_varint(&mut out, record.tick - to.next);
            put_varint(&mut out, (record.piece.len() as u64) << 1 | u64::from(split));
            if split {
                out.extend_from_slice(&[record.part, record.parts]);
            }
            out.extend_from_slice(record.piece);
            let key = (record.tick, record.part);
            let sent = Sent::again(to.sent.get(&key).copied(), now_ms);
            to.sent.insert(key, sent);
        }
        to.pace.sent(self.serial, now_ms, out.len());
        to.sent_at = now_ms;
        to.told = self.end;
        Some(out)
    }

    pub fn on_ack(&mut self, peer: u32, packet: &[u8]) -> bool {
        let (epoch, end) = (self.epoch, self.end);
        let Some(to) = self.peers.get_mut(&peer) else {
            return false;
        };
        let Some(ack) = TickAck::read(packet) else {
            return false;
        };
        if ack.epoch != epoch || ack.serial <= to.ack_serial || ack.next < to.next || ack.next > end || !to.pace.arrived(ack.echo, ack.hold) {
            return false;
        }
        to.ack_serial = ack.serial;
        to.ack_at = None;
        to.next = ack.next;
        to.held = (0..ack.held.len() * 8).filter(|&index| has_bit(ack.held, index)).map(|index| ack.next + 1 + index as u64).collect();
        to.parts = ack.parts.into_iter().map(|(offset, got)| (ack.next + offset, got)).collect();
        to.sent = to.sent.split_off(&(ack.next, 0));
        let held = &to.held;
        to.sent.retain(|(tick, _), _| !held.contains(tick));
        true
    }
}

struct TickAck<'a> {
    epoch: u32,
    serial: u32,
    echo: u32,
    hold: u16,
    next: u64,
    held: &'a [u8],
    parts: Vec<(u64, u64)>,
}

impl<'a> TickAck<'a> {
    fn read(packet: &'a [u8]) -> Option<TickAck<'a>> {
        let mut input = body(packet, PacketKind::TicksAck)?;
        let epoch = u32::from_le_bytes(take(&mut input)?);
        let serial = u32::from_le_bytes(take(&mut input)?);
        let echo = u32::from_le_bytes(take(&mut input)?);
        let hold = u16::from_le_bytes(take(&mut input)?);
        let next = u64::from_le_bytes(take(&mut input)?);
        next.checked_add(2 * WINDOW)?;
        let held = take_bits(&mut input)?;
        let [count] = take(&mut input)?;
        if usize::from(count) > ACKED_PARTS {
            return None;
        }
        let mut parts = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let offset = take_varint(&mut input)?;
            if offset >= WINDOW {
                return None;
            }
            parts.push((offset, u64::from_le_bytes(take(&mut input)?)));
        }
        input.is_empty().then_some(TickAck { epoch, serial, echo, hold, next, held, parts })
    }
}

#[derive(Clone, Debug)]
enum Slot {
    Unknown,
    Empty,
    Partial { parts: u8, got: u64, pieces: Vec<Vec<u8>> },
    Full(Vec<u8>),
}

struct Record<'a> {
    tick: u64,
    part: u8,
    parts: u8,
    piece: &'a [u8],
}

struct TickPacket<'a> {
    epoch: u32,
    serial: u32,
    echo: u32,
    hold: u16,
    end: u64,
    age: u16,
    base: u64,
    told: u64,
    filled: &'a [u8],
    records: Vec<Record<'a>>,
}

impl<'a> TickPacket<'a> {
    fn read(packet: &'a [u8]) -> Option<TickPacket<'a>> {
        let mut input = body(packet, PacketKind::Ticks)?;
        let epoch = u32::from_le_bytes(take(&mut input)?);
        let serial = u32::from_le_bytes(take(&mut input)?);
        let echo = u32::from_le_bytes(take(&mut input)?);
        let hold = u16::from_le_bytes(take(&mut input)?);
        let end = u64::from_le_bytes(take(&mut input)?);
        let age = u16::from_le_bytes(take(&mut input)?);
        let back = take_varint(&mut input)?;
        let base = end.checked_sub(back)?;
        let told = back.min(WINDOW);
        let filled = take_bits(&mut input)?;
        let mut records = Vec::new();
        while !input.is_empty() {
            let offset = take_varint(&mut input)?;
            let size = take_varint(&mut input)?;
            let [part, parts] = if size & 1 == 1 { take(&mut input)? } else { [0, 1] };
            let piece = slice(&mut input, usize::try_from(size >> 1).ok()?)?;
            if offset >= told || !has_bit(filled, offset as usize) || piece.is_empty() || parts > 64 || part >= parts {
                return None;
            }
            records.push(Record { tick: base + offset, part, parts, piece });
        }
        Some(TickPacket { epoch, serial, echo, hold, end, age, base, told, filled, records })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockSample {
    pub at_ms: f64,
    pub shared_ms: f64,
    pub round_trip_ms: f64,
}

#[derive(Clone, Copy, Debug)]
struct Timing {
    echo: u32,
    hold: u16,
    shared_ms: f64,
}

#[derive(Clone, Debug)]
pub struct TickReceiver {
    epoch: Option<u32>,
    newer: Option<u32>,
    next: u64,
    complete: u64,
    end: u64,
    ready: BTreeMap<u64, Vec<u8>>,
    open: VecDeque<Slot>,
    held_bytes: usize,
    heard: u32,
    timing: Option<Timing>,
    heard_at: Option<f64>,
    unacked: bool,
    acked_at: f64,
    ack_serial: u32,
    acks: VecDeque<(u32, f64)>,
    sample: Option<ClockSample>,
}

impl TickReceiver {
    pub fn new(next_tick: u64) -> TickReceiver {
        TickReceiver {
            epoch: None,
            newer: None,
            next: next_tick,
            complete: next_tick,
            end: next_tick,
            ready: BTreeMap::new(),
            open: VecDeque::new(),
            held_bytes: 0,
            heard: 0,
            timing: None,
            heard_at: None,
            unacked: false,
            acked_at: f64::NEG_INFINITY,
            ack_serial: 0,
            acks: VecDeque::new(),
            sample: None,
        }
    }

    pub fn with_epoch(epoch: u32, next_tick: u64) -> TickReceiver {
        TickReceiver { epoch: Some(epoch), ..TickReceiver::new(next_tick) }
    }

    pub fn epoch(&self) -> Option<u32> {
        self.epoch
    }

    pub fn restarted(&self) -> Option<u32> {
        self.newer
    }

    pub fn next_tick(&self) -> u64 {
        self.next
    }

    pub fn behind(&self) -> u64 {
        self.end.saturating_sub(self.next)
    }

    pub fn accept(&mut self, packet: &[u8]) -> Result<(), &'static str> {
        let packet = TickPacket::read(packet).ok_or("malformed tick packet")?;
        match self.epoch {
            Some(epoch) if packet.epoch < epoch => return Err("tick packet of an old host"),
            Some(epoch) if packet.epoch > epoch => {
                self.newer = self.newer.max(Some(packet.epoch));
                return Err("tick packet of a restarted host");
            }
            _ => self.epoch = Some(packet.epoch),
        }
        self.unacked = true;
        self.end = self.end.max(packet.end);
        if packet.serial > self.heard {
            self.heard = packet.serial;
            self.heard_at = None;
            let shared_ms = (packet.end as f64 - 1.0) * TICK_MS + f64::from(packet.age);
            self.timing = Some(Timing { echo: packet.echo, hold: packet.hold, shared_ms });
        }
        for tick in packet.base.max(self.complete)..packet.base + packet.told {
            if has_bit(packet.filled, (tick - packet.base) as usize) {
                continue;
            }
            let Some(slot) = self.slot(tick) else {
                break;
            };
            if matches!(slot, Slot::Unknown) {
                *slot = Slot::Empty;
            }
        }
        for record in &packet.records {
            self.store(record);
        }
        self.advance();
        Ok(())
    }

    fn slot(&mut self, tick: u64) -> Option<&mut Slot> {
        let index = tick.checked_sub(self.complete).filter(|index| *index < WINDOW)? as usize;
        if self.open.len() <= index {
            self.open.resize(index + 1, Slot::Unknown);
        }
        self.open.get_mut(index)
    }

    fn store(&mut self, record: &Record) {
        let limit = if record.tick == self.complete { HELD_BYTES_MAX + 64 * PACKET_MAX } else { HELD_BYTES_MAX };
        if self.held_bytes + record.piece.len() > limit {
            return;
        }
        let Some(slot) = self.slot(record.tick) else {
            return;
        };
        if matches!(slot, Slot::Unknown) {
            *slot = Slot::Partial { parts: record.parts, got: 0, pieces: vec![Vec::new(); usize::from(record.parts)] };
        }
        let Slot::Partial { parts, got, pieces } = slot else {
            return;
        };
        if *parts != record.parts || *got >> record.part & 1 == 1 {
            return;
        }
        *got |= 1 << record.part;
        pieces[usize::from(record.part)] = record.piece.to_vec();
        if got.count_ones() == u32::from(*parts) {
            let whole = pieces.concat();
            *slot = Slot::Full(whole);
        }
        self.held_bytes += record.piece.len();
    }

    fn advance(&mut self) {
        while let Some(slot) = self.open.pop_front() {
            match slot {
                Slot::Empty => {}
                Slot::Full(bytes) => {
                    self.ready.insert(self.complete, bytes);
                }
                waiting => {
                    self.open.push_front(waiting);
                    return;
                }
            }
            self.complete += 1;
        }
    }

    pub fn ack(&mut self, now_ms: f64) -> Option<Vec<u8>> {
        let epoch = self.epoch?;
        self.heard_at.get_or_insert(now_ms);
        if let Some(timing) = self.timing.take()
            && let Ok(index) = self.acks.binary_search_by_key(&timing.echo, |(serial, _)| *serial)
        {
            let round_trip_ms = (now_ms - self.acks[index].1 - f64::from(timing.hold)).clamp(0.0, ROUND_TRIP_MAX_MS);
            self.sample = Some(ClockSample { at_ms: now_ms, shared_ms: timing.shared_ms, round_trip_ms });
        }
        let wait = match (self.unacked, self.open.is_empty()) {
            (true, false) => GAP_ACK_MS,
            (true, true) => ACK_MS,
            (false, _) => KEEPALIVE_MS,
        };
        if self.heard == 0 || now_ms - self.acked_at + ROUND_MS < wait {
            return None;
        }
        self.unacked = false;
        self.acked_at = now_ms;
        self.ack_serial += 1;
        self.acks.push_back((self.ack_serial, now_ms));
        if self.acks.len() > SENT_LOG {
            self.acks.pop_front();
        }

        let mut held = Vec::new();
        let mut parts = Vec::new();
        for (index, slot) in self.open.iter().enumerate() {
            match slot {
                Slot::Full(_) if index > 0 => set_bit(&mut held, index - 1),
                Slot::Partial { got, .. } if parts.len() < ACKED_PARTS => parts.push((index as u64, *got)),
                _ => {}
            }
        }
        let mut out = begin(PacketKind::TicksAck);
        out.extend_from_slice(&epoch.to_le_bytes());
        out.extend_from_slice(&self.ack_serial.to_le_bytes());
        out.extend_from_slice(&self.heard.to_le_bytes());
        out.extend_from_slice(&hold_ms(self.heard_at, now_ms).to_le_bytes());
        out.extend_from_slice(&self.complete.to_le_bytes());
        put_bits(&mut out, &held);
        out.push(parts.len() as u8);
        for (offset, got) in parts {
            put_varint(&mut out, offset);
            out.extend_from_slice(&got.to_le_bytes());
        }
        Some(out)
    }

    pub fn clock_sample(&mut self) -> Option<ClockSample> {
        self.sample.take()
    }
}

impl Iterator for TickReceiver {
    type Item = (u64, Vec<u8>);

    fn next(&mut self) -> Option<(u64, Vec<u8>)> {
        if self.next >= self.complete {
            return None;
        }
        let tick = self.next;
        self.next += 1;
        let bytes = self.ready.remove(&tick).unwrap_or_default();
        self.held_bytes -= bytes.len();
        Some((tick, bytes))
    }
}

#[derive(Clone, Debug)]
pub struct History {
    next: u64,
    end: u64,
    blobs: BTreeMap<u64, Vec<u8>>,
}

impl History {
    pub fn read(mut input: &[u8]) -> Option<History> {
        let input = &mut input;
        let next = u64::from_le_bytes(take(input)?);
        let end = u64::from_le_bytes(take(input)?);
        if end.checked_sub(next)? > HISTORY_TICKS_MAX {
            return None;
        }
        let mut blobs = BTreeMap::new();
        let mut at = next;
        while !input.is_empty() {
            let tick = at.checked_add(take_varint(input)?).filter(|tick| *tick < end)?;
            let len = usize::try_from(take_varint(input)?).ok().filter(|len| (1..=TICK_BYTES_MAX).contains(len))?;
            blobs.insert(tick, slice(input, len)?.to_vec());
            at = tick + 1;
        }
        Some(History { next, end, blobs })
    }

    pub fn end(&self) -> u64 {
        self.end
    }
}

impl Iterator for History {
    type Item = (u64, Vec<u8>);

    fn next(&mut self) -> Option<(u64, Vec<u8>)> {
        if self.next >= self.end {
            return None;
        }
        let tick = self.next;
        self.next += 1;
        Some((tick, self.blobs.remove(&tick).unwrap_or_default()))
    }
}

#[derive(Clone, Debug)]
struct Request {
    bytes: Vec<u8>,
    sent: Option<Sent>,
    held: bool,
}

#[derive(Clone, Debug)]
pub struct Uplink {
    life: u32,
    first: u32,
    queue: VecDeque<Request>,
    pace: Pace,
    sent_at: f64,
    serial: u32,
}

impl Uplink {
    pub fn new(life: u32) -> Uplink {
        Uplink { life, first: 1, queue: VecDeque::new(), pace: Pace::new(), sent_at: f64::NEG_INFINITY, serial: 0 }
    }

    pub fn push(&mut self, bytes: Vec<u8>) -> Option<u32> {
        let seq = self.first.checked_add(self.queue.len() as u32).filter(|seq| *seq < u32::MAX - REQUEST_WINDOW)?;
        if bytes.len() > REQUEST_BYTES_MAX || self.queue.len() >= REQUEST_QUEUE_MAX {
            return None;
        }
        self.queue.push_back(Request { bytes, sent: None, held: false });
        Some(seq)
    }

    pub fn unacked(&self) -> usize {
        self.queue.len()
    }

    pub fn packet(&mut self, now_ms: f64) -> Option<Vec<u8>> {
        self.pace.turn(now_ms);
        if self.queue.iter().take(REQUEST_WINDOW as usize).all(|request| request.sent.is_none()) {
            self.pace.heard_at = now_ms;
        }
        let silent = self.pace.silent(now_ms);
        if self.pace.holds(now_ms - self.sent_at + ROUND_MS, silent) {
            return None;
        }
        let mut wanted: Vec<(Due, usize)> = self
            .queue
            .iter()
            .take(REQUEST_WINDOW as usize)
            .enumerate()
            .filter(|(_, request)| !request.held)
            .filter_map(|(index, request)| Some((self.pace.due(request.sent.as_ref(), now_ms)?, index)))
            .collect();
        wanted.sort();
        let (due, _) = *wanted.first()?;
        if self.pace.tokens <= 0.0 {
            self.pace.starved |= due != Due::Repeat;
            return None;
        }

        self.serial = self.serial.wrapping_add(1).max(1);
        let mut out = begin(PacketKind::Requests);
        out.extend_from_slice(&self.life.to_le_bytes());
        out.extend_from_slice(&self.serial.to_le_bytes());
        out.extend_from_slice(&self.first.to_le_bytes());
        let room = if silent { SILENT_BYTES } else { PACKET_MAX };
        let mut carries = false;
        for (due, index) in wanted {
            let request = &mut self.queue[index];
            if !self.pace.admits(due, out.len() + request.bytes.len() + RECORD_OVERHEAD, room, carries) {
                continue;
            }
            carries = true;
            put_varint(&mut out, index as u64);
            put_varint(&mut out, request.bytes.len() as u64);
            out.extend_from_slice(&request.bytes);
            request.sent = Some(Sent::again(request.sent, now_ms));
        }
        if !carries {
            return None;
        }
        self.pace.sent(self.serial, now_ms, out.len());
        self.sent_at = now_ms;
        Some(out)
    }

    pub fn on_ack(&mut self, packet: &[u8]) -> bool {
        self.apply_ack(packet).is_some()
    }

    fn apply_ack(&mut self, packet: &[u8]) -> Option<()> {
        let mut input = body(packet, PacketKind::RequestsAck)?;
        let life = u32::from_le_bytes(take(&mut input)?);
        let echo = u32::from_le_bytes(take(&mut input)?);
        let next = u32::from_le_bytes(take(&mut input)?);
        let held = u64::from_le_bytes(take(&mut input)?);
        let done = next.checked_sub(self.first)? as usize;
        if life != self.life || done > self.queue.len() || !input.is_empty() {
            return None;
        }
        self.queue.drain(..done);
        self.first = next;
        for (index, request) in self.queue.iter_mut().skip(1).take(64).enumerate() {
            request.held |= held >> index & 1 == 1;
        }
        self.pace.arrived(echo, 0);
        Some(())
    }
}

#[derive(Clone, Debug, Default)]
pub struct UplinkReceiver {
    life: Option<u32>,
    next: u32,
    ready: VecDeque<(u32, Vec<u8>)>,
    open: BTreeMap<u32, Vec<u8>>,
    heard: u32,
    unacked: bool,
}

impl UplinkReceiver {
    pub fn new() -> UplinkReceiver {
        UplinkReceiver::default()
    }

    pub fn accept(&mut self, packet: &[u8]) -> Result<(), &'static str> {
        let (life, serial, first, requests) = read_requests(packet).ok_or("malformed request packet")?;
        if self.life.is_some_and(|known| life < known) {
            return Err("requests of an old client");
        }
        if self.life != Some(life) {
            self.life = Some(life);
            self.next = first;
            self.heard = 0;
            self.open.clear();
        }
        self.unacked = true;
        self.heard = self.heard.max(serial);
        if first > self.next {
            self.next = first;
            self.open = self.open.split_off(&first);
        }
        for (seq, bytes) in requests {
            if seq >= self.next && seq - self.next < REQUEST_WINDOW && self.ready.len() < REQUEST_QUEUE_MAX {
                self.open.entry(seq).or_insert_with(|| bytes.to_vec());
            }
        }
        while let Some(bytes) = self.open.remove(&self.next) {
            self.ready.push_back((self.next, bytes));
            self.next += 1;
        }
        Ok(())
    }

    pub fn ack(&mut self) -> Option<Vec<u8>> {
        if !std::mem::take(&mut self.unacked) {
            return None;
        }
        let held = self.open.keys().filter_map(|seq| seq.checked_sub(self.next + 1)).filter(|index| *index < 64).fold(0u64, |held, index| held | 1 << index);
        let mut out = begin(PacketKind::RequestsAck);
        out.extend_from_slice(&self.life?.to_le_bytes());
        out.extend_from_slice(&self.heard.to_le_bytes());
        out.extend_from_slice(&self.next.to_le_bytes());
        out.extend_from_slice(&held.to_le_bytes());
        Some(out)
    }
}

impl Iterator for UplinkReceiver {
    type Item = (u32, Vec<u8>);

    fn next(&mut self) -> Option<(u32, Vec<u8>)> {
        self.ready.pop_front()
    }
}

type Requests<'a> = (u32, u32, u32, Vec<(u32, &'a [u8])>);

fn read_requests(packet: &[u8]) -> Option<Requests<'_>> {
    let mut input = body(packet, PacketKind::Requests)?;
    let life = u32::from_le_bytes(take(&mut input)?);
    let serial = u32::from_le_bytes(take(&mut input)?);
    let first = u32::from_le_bytes(take(&mut input)?);
    if first == 0 || first > u32::MAX - 2 * REQUEST_WINDOW {
        return None;
    }
    let mut requests = Vec::new();
    while !input.is_empty() {
        let offset = u32::try_from(take_varint(&mut input)?).ok().filter(|offset| *offset < REQUEST_WINDOW)?;
        let len = usize::try_from(take_varint(&mut input)?).ok()?;
        requests.push((first + offset, slice(&mut input, len)?));
    }
    Some((life, serial, first, requests))
}

#[derive(Clone, Debug)]
pub struct BulkSender {
    id: u32,
    tick: u64,
    bytes: Arc<[u8]>,
    hash: u64,
    acked: u32,
    sent: u32,
    window: f64,
    steady: bool,
    pace: Pace,
    progress_at: Option<f64>,
}

fn chunks_of(len: usize) -> u32 {
    len.div_ceil(BULK_CHUNK).max(1) as u32
}

impl BulkSender {
    pub fn new(id: u32, tick: u64, bytes: impl Into<Arc<[u8]>>) -> Option<BulkSender> {
        let bytes = bytes.into();
        (bytes.len() <= BULK_BYTES_MAX).then(|| BulkSender {
            id,
            tick,
            hash: hash::of(&bytes),
            bytes,
            acked: 0,
            sent: 0,
            window: BULK_WINDOW_FIRST,
            steady: false,
            pace: Pace::new(),
            progress_at: None,
        })
    }

    pub fn chunks(&self) -> u32 {
        chunks_of(self.bytes.len())
    }

    pub fn done(&self) -> bool {
        self.acked == self.chunks()
    }

    pub fn turns(&mut self, now_ms: f64) -> usize {
        self.pace.turn(now_ms);
        turns_owed(self.pace.paused)
    }

    pub fn packet(&mut self, now_ms: f64) -> Option<Vec<u8>> {
        self.pace.turn(now_ms);
        let progress_at = *self.progress_at.get_or_insert(now_ms);
        if self.sent > self.acked && now_ms - progress_at > (4.0 * self.pace.timeout()).max(BULK_STALL_MS) {
            self.rewind(self.acked);
            self.progress_at = Some(now_ms);
        }
        if self.sent >= self.chunks() || f64::from(self.sent - self.acked) >= self.window.floor() {
            return None;
        }
        let start = self.sent as usize * BULK_CHUNK;
        let piece = &self.bytes[start..self.bytes.len().min(start + BULK_CHUNK)];
        let mut out = begin(PacketKind::Bulk);
        out.extend_from_slice(&self.id.to_le_bytes());
        out.extend_from_slice(&self.sent.to_le_bytes());
        out.extend_from_slice(&(self.bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.extend_from_slice(&self.hash.to_le_bytes());
        out.extend_from_slice(piece);
        self.sent += 1;
        self.pace.sent(self.sent, now_ms, 0);
        Some(out)
    }

    fn rewind(&mut self, have: u32) {
        self.acked = have;
        self.sent = have;
        self.window = (self.window / 2.0).max(BULK_WINDOW_MIN);
        self.pace.log.clear();
        self.pace.echo = None;
        self.progress_at = None;
    }

    pub fn on_ack(&mut self, packet: &[u8]) -> bool {
        let Some((id, have)) = read_bulk_ack(packet) else {
            return false;
        };
        if id != self.id || have > self.chunks() {
            return false;
        }
        if have < self.acked || have > self.sent {
            self.rewind(have);
            return true;
        }
        let fresh = f64::from(have - self.acked);
        if fresh > 0.0 {
            self.acked = have;
            self.progress_at = None;
            self.pace.arrived(have, 0);
            self.steady |= self.pace.congested();
            self.window = if self.pace.congested() {
                (self.window * 0.8).max(BULK_WINDOW_MIN)
            } else if self.steady {
                (self.window + fresh / self.window).min(BULK_WINDOW_MAX)
            } else {
                (self.window + fresh).min(BULK_WINDOW_MAX)
            };
        }
        true
    }

    pub fn resume(&mut self, request: &[u8]) -> bool {
        let Some((id, have)) = read_bulk_ack(request) else {
            return false;
        };
        if id != self.id || have > self.chunks() {
            return false;
        }
        self.rewind(have);
        self.pace = Pace::new();
        self.window = BULK_WINDOW_FIRST;
        self.steady = false;
        true
    }
}

fn read_bulk_ack(packet: &[u8]) -> Option<(u32, u32)> {
    let mut input = body(packet, PacketKind::BulkAck)?;
    let id = u32::from_le_bytes(take(&mut input)?);
    let have = u32::from_le_bytes(take(&mut input)?);
    input.is_empty().then_some((id, have))
}

#[derive(Clone, Debug)]
struct Transfer {
    id: u32,
    tick: u64,
    hash: u64,
    total: usize,
    have: u32,
    bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct BulkReceiver {
    transfer: Option<Transfer>,
    unacked: bool,
    taken: bool,
}

impl BulkReceiver {
    pub fn new() -> BulkReceiver {
        BulkReceiver::default()
    }

    pub fn accept(&mut self, packet: &[u8]) -> Result<(), &'static str> {
        let (id, index, total, tick, whole, piece) = read_bulk(packet).ok_or("malformed bulk chunk")?;
        if self.transfer.as_ref().is_none_or(|transfer| transfer.id != id) {
            if index != 0 {
                return Err("bulk chunk of an unknown transfer");
            }
            self.transfer = Some(Transfer { id, tick, hash: whole, total, have: 0, bytes: Vec::new() });
            self.taken = false;
        }
        let Some(transfer) = &mut self.transfer else {
            return Err("bulk chunk of an unknown transfer");
        };
        if transfer.total != total || transfer.tick != tick || transfer.hash != whole {
            return Err("bulk chunk does not match its transfer");
        }
        self.unacked = true;
        if index != transfer.have {
            return Ok(());
        }
        transfer.bytes.extend_from_slice(piece);
        transfer.have += 1;
        if transfer.have == chunks_of(total) && hash::of(&transfer.bytes) != whole {
            transfer.have = 0;
            transfer.bytes = Vec::new();
            return Err("bulk transfer is damaged and starts again");
        }
        Ok(())
    }

    pub fn tick(&self) -> Option<u64> {
        self.transfer.as_ref().map(|transfer| transfer.tick)
    }

    pub fn progress(&self) -> (u32, u32) {
        self.transfer.as_ref().map_or((0, 0), |transfer| (transfer.have, chunks_of(transfer.total)))
    }

    pub fn finish(&mut self) -> Option<(u64, Vec<u8>)> {
        let transfer = self.transfer.as_mut()?;
        if self.taken || transfer.have != chunks_of(transfer.total) {
            return None;
        }
        self.taken = true;
        Some((transfer.tick, std::mem::take(&mut transfer.bytes)))
    }

    pub fn ack(&mut self) -> Option<Vec<u8>> {
        if std::mem::take(&mut self.unacked) { self.request() } else { None }
    }

    pub fn request(&self) -> Option<Vec<u8>> {
        let transfer = self.transfer.as_ref()?;
        let mut out = begin(PacketKind::BulkAck);
        out.extend_from_slice(&transfer.id.to_le_bytes());
        out.extend_from_slice(&transfer.have.to_le_bytes());
        Some(out)
    }
}

type Chunk<'a> = (u32, u32, usize, u64, u64, &'a [u8]);

fn read_bulk(packet: &[u8]) -> Option<Chunk<'_>> {
    let mut input = body(packet, PacketKind::Bulk)?;
    let id = u32::from_le_bytes(take(&mut input)?);
    let index = u32::from_le_bytes(take(&mut input)?);
    let total = u32::from_le_bytes(take(&mut input)?) as usize;
    let tick = u64::from_le_bytes(take(&mut input)?);
    let whole = u64::from_le_bytes(take(&mut input)?);
    if total > BULK_BYTES_MAX || index >= chunks_of(total) {
        return None;
    }
    let expected = (total - index as usize * BULK_CHUNK).min(BULK_CHUNK);
    (input.len() == expected).then_some((id, index, total, tick, whole, input))
}

#[derive(Clone, Debug, Default)]
pub struct SharedClock {
    samples: VecDeque<(f64, f64)>,
    offset: Option<f64>,
    target: f64,
    read_at: f64,
    shown: f64,
}

impl SharedClock {
    pub fn new() -> SharedClock {
        SharedClock::default()
    }

    pub fn sample(&mut self, sample: ClockSample) {
        self.samples.push_back((sample.round_trip_ms, sample.shared_ms + sample.round_trip_ms / 2.0 - sample.at_ms));
        if self.samples.len() > CLOCK_SAMPLES {
            self.samples.pop_front();
        }
        if let Some((_, offset)) = self.samples.iter().min_by(|a, b| a.0.total_cmp(&b.0)) {
            self.target = *offset;
        }
        if self.offset.is_none() {
            self.offset = Some(self.target);
            self.read_at = sample.at_ms;
            self.shown = sample.at_ms + self.target;
        }
    }

    pub fn read(&mut self, now_ms: f64) -> Option<f64> {
        let offset = self.offset?;
        let slew = (now_ms - self.read_at).max(0.0) * CLOCK_SLEW;
        let offset = offset + (self.target - offset).clamp(-slew, slew);
        self.offset = Some(offset);
        self.read_at = self.read_at.max(now_ms);
        self.shown = self.shown.max(now_ms + offset);
        Some(self.shown)
    }

    pub fn tick(&mut self, now_ms: f64) -> Option<(u64, f64)> {
        let ticks = (self.read(now_ms)? / TICK_MS).max(0.0);
        Some((ticks as u64, ticks.fract()))
    }

    pub fn restart(&mut self) {
        *self = SharedClock::default();
    }
}

#[cfg(test)]
mod tests {
    use super::super::lossy::{GOOD, LossyLink, Profile, Random};
    use super::*;

    fn exchange(sender: &mut TickSender, receiver: &mut TickReceiver, now: f64) {
        if let Some(packet) = sender.packet(1, now) {
            receiver.accept(&packet).unwrap();
        }
        if let Some(ack) = receiver.ack(now) {
            sender.on_ack(1, &ack);
        }
    }

    #[test]
    fn an_empty_tick_is_known_empty_and_a_lost_one_is_waited_for() {
        let mut sender = TickSender::new(10);
        let mut receiver = TickReceiver::new(10);
        assert!(sender.join(1, 10));
        sender.push(10, vec![]);
        receiver.accept(&sender.packet(1, 0.0).unwrap()).unwrap();
        assert_eq!(receiver.next(), Some((10, vec![])));
        sender.push(11, vec![1]);
        let lost = sender.packet(1, 62.5).unwrap();
        sender.push(12, vec![]);
        sender.push(13, vec![3]);
        sender.push(14, vec![]);
        let mut silent = sender.clone();
        silent.peers.get_mut(&1).unwrap().sent.get_mut(&(11, 0)).unwrap().count = 4;
        receiver.accept(&silent.packet(1, 125.0).unwrap()).unwrap();
        assert_eq!(receiver.next(), None);
        assert_eq!(receiver.behind(), 4);
        receiver.accept(&lost).unwrap();
        assert_eq!(receiver.by_ref().collect::<Vec<_>>(), vec![(11, vec![1]), (12, vec![]), (13, vec![3]), (14, vec![])]);
        assert_eq!(receiver.next(), None);
    }

    #[test]
    fn a_blob_is_sent_at_slots_0_1_3_and_7_and_then_waits_for_the_timeout() {
        let mut sender = TickSender::new(0);
        sender.join(1, 0);
        sender.push(0, vec![0xee; 20]);
        let sends: Vec<u32> = (0..60).filter(|slot| sender.packet(1, f64::from(*slot) * SLOT_MS).is_some_and(|packet| packet.windows(20).any(|run| run == [0xee; 20]))).collect();
        assert_eq!(sends[..4], [0, 1, 3, 7]);
        assert!(sends[4] >= 7 + 30, "timeout send at slot {}", sends[4]);
    }

    #[test]
    fn duplicates_and_any_arrival_order_deliver_each_tick_once() {
        let mut sender = TickSender::new(0);
        sender.join(1, 0);
        let mut packets = Vec::new();
        for tick in 0..60u64 {
            sender.push(tick, if tick % 3 == 0 { vec![] } else { vec![tick as u8; 5] });
            packets.extend(sender.packet(1, tick as f64 * SLOT_MS));
        }
        let mut random = Random::new(4);
        for index in (1..packets.len()).rev() {
            packets.swap(index, random.bits() as usize % (index + 1));
        }
        let mut receiver = TickReceiver::new(0);
        let mut got = Vec::new();
        for packet in packets.iter().chain(&packets) {
            receiver.accept(packet).unwrap();
            got.extend(receiver.by_ref());
        }
        let want: Vec<(u64, Vec<u8>)> = (0..60).map(|tick| (tick, if tick % 3 == 0 { vec![] } else { vec![tick as u8; 5] })).collect();
        assert_eq!(got, want);
    }

    #[test]
    fn a_tick_larger_than_a_packet_crosses_in_parts_and_only_missing_parts_repeat() {
        let whole: Vec<u8> = (0..20_000u32).map(|i| (i * 7 % 251) as u8).collect();
        let mut sender = TickSender::new(0);
        let mut receiver = TickReceiver::new(0);
        sender.join(1, 0);
        assert!(!sender.push(0, vec![0; TICK_BYTES_MAX + 1]));
        assert!(sender.push(0, whole.clone()));
        let mut bytes = 0;
        let mut got = None;
        for slot in 0..2000 {
            let now = f64::from(slot) * SLOT_MS;
            if let Some(packet) = sender.packet(1, now) {
                assert!(packet.len() <= PACKET_MAX);
                bytes += packet.len();
                if slot % 5 != 2 {
                    receiver.accept(&packet).unwrap();
                }
            }
            if let Some(ack) = receiver.ack(now) {
                sender.on_ack(1, &ack);
            }
            got = got.or_else(|| receiver.next());
        }
        assert_eq!(got, Some((0, whole)));
        assert!(bytes < 120_000, "{bytes} bytes for 20000");
    }

    #[test]
    fn a_restarted_host_is_told_apart_from_the_old_one() {
        let mut old = TickSender::with_epoch(5, 0);
        let mut new = TickSender::with_epoch(6, 0);
        for sender in [&mut old, &mut new] {
            sender.join(1, 0);
        }
        old.push(0, vec![1]);
        new.push(0, vec![2]);
        let mut receiver = TickReceiver::new(0);
        receiver.accept(&old.packet(1, 0.0).unwrap()).unwrap();
        let after = new.packet(1, 0.0).unwrap();
        assert!(receiver.accept(&after).is_err());
        assert_eq!(receiver.restarted(), Some(6));
        assert_eq!(receiver.next(), Some((0, vec![1])));
        assert!(!new.on_ack(1, &receiver.ack(0.0).unwrap()));
        let mut again = TickReceiver::with_epoch(6, 0);
        assert!(again.accept(&old.packet(1, 62.5).unwrap()).is_err());
        assert_eq!(again.restarted(), None);
        again.accept(&after).unwrap();
        assert_eq!(again.next(), Some((0, vec![2])));
    }

    #[test]
    fn an_ack_from_before_a_rejoin_changes_nothing() {
        let mut sender = TickSender::new(0);
        let mut receiver = TickReceiver::new(0);
        sender.join(1, 0);
        for tick in 0..20 {
            sender.push(tick, vec![1]);
        }
        receiver.accept(&sender.packet(1, 0.0).unwrap()).unwrap();
        let stale = receiver.ack(0.0).unwrap();
        sender.join(1, 0);
        assert!(!sender.on_ack(1, &stale));
        assert_eq!(sender.peer(1).unwrap().next_tick, 0);
    }

    #[test]
    fn a_forgotten_start_strands_the_peer_and_refuses_a_join() {
        let mut sender = TickSender::new(0);
        sender.join(1, 0);
        for tick in 0..10 {
            sender.push(tick, vec![1]);
        }
        sender.forget(5);
        assert!(sender.peer(1).unwrap().stranded);
        assert_eq!(sender.packet(1, 0.0), None);
        assert!(!sender.join(2, 4));
        assert!(sender.join(2, 5));
        assert!(sender.history(4).is_none());
        assert_eq!(History::read(&sender.history(5).unwrap()).unwrap().count(), 5);
    }

    fn bytes_at_round_trip(sender: &mut TickSender, receiver: &mut TickReceiver, slots: std::ops::Range<u32>, round_trip: f64) -> usize {
        let mut back: VecDeque<(f64, Vec<u8>)> = VecDeque::new();
        let mut bytes = 0;
        let half = slots.start + (slots.end - slots.start) / 2;
        for slot in slots {
            let now = f64::from(slot) * SLOT_MS;
            sender.push(u64::from(slot), vec![slot as u8; 24]);
            while back.front().is_some_and(|(at, _)| *at <= now) {
                let (_, ack) = back.pop_front().unwrap();
                sender.on_ack(1, &ack);
            }
            if let Some(packet) = sender.packet(1, now) {
                bytes += if slot >= half { packet.len() } else { 0 };
                receiver.accept(&packet).unwrap();
            }
            if let Some(ack) = receiver.ack(now) {
                back.push_back((now + round_trip, ack));
            }
        }
        bytes
    }

    #[test]
    fn the_sender_backs_off_when_the_round_trip_rises() {
        let mut sender = TickSender::new(0);
        let mut receiver = TickReceiver::new(0);
        sender.join(1, 0);
        let quick = bytes_at_round_trip(&mut sender, &mut receiver, 0..320, 100.0);
        let slow = bytes_at_round_trip(&mut sender, &mut receiver, 320..640, 2500.0);
        assert!(quick <= 16_200, "{quick} bytes in 10 s");
        assert!(slow * 100 < quick * 85, "{slow} bytes against {quick}");
    }

    #[test]
    fn a_full_local_buffer_holds_the_sender_and_a_silent_peer_is_only_probed() {
        let mut sender = TickSender::new(0);
        sender.join(1, 0);
        sender.push(0, vec![1]);
        sender.buffered(1, BUFFERED_MAX + 1);
        assert_eq!(sender.packet(1, 0.0), None);
        sender.buffered(1, 0);
        let mut late = 0;
        for tick in 1..480u64 {
            sender.push(tick, vec![7; 24]);
            if let Some(packet) = sender.packet(1, tick as f64 * SLOT_MS)
                && tick >= 320
            {
                late += packet.len();
            }
        }
        assert!(late <= 21 * (SILENT_BYTES + 200), "{late} bytes in 10 s to a silent peer");
        assert!(late > 0);
    }

    struct Drawn {
        bytes_per_second: usize,
        lag_ms: f64,
    }

    fn drawn_every(turn_ms: f64, blob: usize, profile: Profile) -> Drawn {
        const MINUTES: f64 = 3.0;
        let mut sender = TickSender::new(0);
        let mut receiver = TickReceiver::new(0);
        let (mut down, mut up) = (LossyLink::new(3, profile), LossyLink::new(4, profile));
        sender.join(1, 0);
        let (mut pushed, mut bytes, mut turned_at, mut worst) = (0u64, 0, f64::NEG_INFINITY, 0.0f64);
        let steps = (MINUTES * 60_000.0 / SLOT_MS) as u32;
        for step in 0..steps {
            let now = f64::from(step) * SLOT_MS;
            if now - turned_at >= turn_ms {
                turned_at = now;
                for ack in up.arrive(now) {
                    sender.on_ack(1, &ack);
                }
                while pushed as f64 * SLOT_MS <= now {
                    sender.push(pushed, vec![pushed as u8; blob]);
                    pushed += 1;
                }
                let mut packets = 0;
                while let Some(packet) = sender.packet(1, now) {
                    bytes += packet.len();
                    packets += 1;
                    down.send(now, packet);
                }
                assert!(turn_ms > SLOT_MS || packets <= 1, "{packets} packets in a turn that was not late");
                assert!(packets <= 64);
            }
            for packet in down.arrive(now) {
                receiver.accept(&packet).unwrap();
            }
            while receiver.next().is_some() {}
            if let Some(ack) = receiver.ack(now) {
                up.send(now, ack);
            }
            if step > steps / 2 {
                worst = worst.max(now - receiver.next_tick() as f64 * SLOT_MS);
            }
        }
        Drawn { bytes_per_second: bytes / (MINUTES * 60.0) as usize, lag_ms: worst }
    }

    #[test]
    fn a_host_that_draws_every_three_seconds_keeps_a_guest_within_seconds() {
        for turn_ms in [1000.0, 3000.0] {
            let drawn = drawn_every(turn_ms, 170, GOOD);
            assert!(drawn.lag_ms < 3.0 * turn_ms + 1000.0, "{} ms behind at a turn every {turn_ms} ms", drawn.lag_ms);
        }
    }

    #[test]
    fn late_turns_send_no_more_a_second_than_frequent_ones_on_a_bad_link() {
        let bad = Profile { delay_ms: 900.0, jitter_ms: 600.0, loss: 0.06, burst: 2.0, bytes_per_second: 130_000.0, ..GOOD };
        for blob in [24, 170] {
            let often = drawn_every(SLOT_MS, blob, bad).bytes_per_second;
            for turn_ms in [1000.0, 3000.0, 5000.0] {
                let seldom = drawn_every(turn_ms, blob, bad).bytes_per_second;
                let most = if blob > 100 { often.max(RATE_PAUSED_MAX as usize) } else { often };
                assert!(seldom * 10 <= most * 11, "{seldom} bytes a second at a turn every {turn_ms} ms, {often} at every slot");
            }
        }
    }

    #[test]
    fn requests_kept_by_a_page_that_draws_seldom_leave_in_one_turn() {
        let mut uplink = Uplink::new(1);
        let mut host = UplinkReceiver::new();
        uplink.push(vec![0; 800]).unwrap();
        host.accept(&uplink.packet(0.0).unwrap()).unwrap();
        uplink.on_ack(&host.ack().unwrap());
        for id in 1..=4u8 {
            uplink.push(vec![id; 800]).unwrap();
        }
        let packets: Vec<Vec<u8>> = std::iter::from_fn(|| uplink.packet(4000.0)).collect();
        assert_eq!(packets.len(), 4);
        for packet in packets {
            host.accept(&packet).unwrap();
        }
        assert_eq!(host.by_ref().count(), 5);
    }

    #[test]
    fn requests_apply_once_in_order_through_loss_and_a_host_restart() {
        let mut uplink = Uplink::new(9);
        let mut host = UplinkReceiver::new();
        let mut random = Random::new(2);
        let mut got = Vec::new();
        for slot in 0..2000u32 {
            let now = f64::from(slot) * SLOT_MS;
            if slot < 1000 && slot % 4 == 0 {
                uplink.push(slot.to_le_bytes().to_vec()).unwrap();
            }
            if let Some(packet) = uplink.packet(now)
                && !random.chance(0.4)
            {
                host.accept(&packet).unwrap();
                host.accept(&packet).unwrap();
            }
            got.extend(host.by_ref().map(|(_, bytes)| bytes));
            if let Some(ack) = host.ack()
                && !random.chance(0.4)
            {
                uplink.on_ack(&ack);
            }
        }
        let want: Vec<Vec<u8>> = (0..1000u32).step_by(4).map(|slot| slot.to_le_bytes().to_vec()).collect();
        assert_eq!(got, want);
        assert_eq!(uplink.unacked(), 0);

        uplink.push(vec![1]).unwrap();
        let mut restarted = UplinkReceiver::new();
        restarted.accept(&uplink.packet(1e6).unwrap()).unwrap();
        assert_eq!(restarted.next().map(|(_, bytes)| bytes), Some(vec![1]));
        let mut reloaded = Uplink::new(10);
        reloaded.push(vec![2]).unwrap();
        restarted.accept(&reloaded.packet(1e6).unwrap()).unwrap();
        assert_eq!(restarted.next(), Some((1, vec![2])));
        uplink.push(vec![3]).unwrap();
        assert!(restarted.accept(&uplink.packet(1.1e6).unwrap()).is_err());
    }

    #[test]
    fn a_bulk_transfer_resumes_where_it_stopped_and_repairs_damage() {
        let bytes: Vec<u8> = (0..50_000u32).map(|i| (i % 253) as u8).collect();
        let mut sender = BulkSender::new(3, 77, bytes.clone()).unwrap();
        let mut receiver = BulkReceiver::new();
        while receiver.progress().0 < 20 {
            let packet = sender.packet(0.0).unwrap();
            assert!(packet.len() <= PACKET_MAX);
            receiver.accept(&packet).unwrap();
            sender.on_ack(&receiver.ack().unwrap());
        }
        while sender.packet(0.0).is_some() {}
        assert!(sender.resume(&receiver.request().unwrap()));
        let mut chunks = 0;
        while !sender.done() {
            receiver.accept(&sender.packet(1.0).unwrap()).unwrap();
            sender.on_ack(&receiver.ack().unwrap());
            chunks += 1;
        }
        assert_eq!(chunks, sender.chunks() - 20);
        assert_eq!(receiver.finish(), Some((77, bytes.clone())));
        assert_eq!(receiver.finish(), None);

        let mut sender = BulkSender::new(4, 78, bytes.clone()).unwrap();
        let mut packet = sender.packet(0.0).unwrap();
        *packet.last_mut().unwrap() ^= 1;
        receiver.accept(&packet).unwrap();
        sender.on_ack(&receiver.ack().unwrap());
        let mut damaged = 0;
        while !sender.done() {
            damaged += u32::from(receiver.accept(&sender.packet(1.0).unwrap()).is_err());
            sender.on_ack(&receiver.ack().unwrap());
        }
        assert_eq!(damaged, 1);
        assert_eq!(receiver.finish(), Some((78, bytes)));
        assert!(BulkSender::new(5, 0, vec![0; BULK_BYTES_MAX + 1]).is_none());
    }

    #[test]
    fn the_shared_clock_steps_once_then_slews_and_never_runs_back() {
        let mut clock = SharedClock::new();
        assert_eq!(clock.read(0.0), None);
        clock.sample(ClockSample { at_ms: 1000.0, shared_ms: 50_000.0, round_trip_ms: 200.0 });
        assert_eq!(clock.read(1000.0), Some(50_100.0));
        clock.sample(ClockSample { at_ms: 1100.0, shared_ms: 49_000.0, round_trip_ms: 100.0 });
        clock.sample(ClockSample { at_ms: 1100.0, shared_ms: 90_000.0, round_trip_ms: 900.0 });
        let mut last = 50_100.0;
        for step in 1..=400 {
            let now = 1000.0 + f64::from(step) * 100.0;
            let shown = clock.read(now).unwrap();
            assert!(shown - last >= 94.9 && shown - last <= 105.1, "moved {}", shown - last);
            last = shown;
        }
        assert!((last - (41_000.0 + 47_950.0)).abs() < 0.5, "settled at {last}");
        assert_eq!(clock.tick(41_000.0).unwrap().0, (last / TICK_MS) as u64);
    }

    #[test]
    fn hostile_bytes_are_refused_without_a_panic_or_unbounded_memory() {
        let mut random = Random::new(11);
        let mut sender = TickSender::new(0);
        let mut receiver = TickReceiver::new(0);
        let mut uplink = Uplink::new(1);
        let mut requests = UplinkReceiver::new();
        let mut bulk = BulkSender::new(1, 0, vec![5; 5000]).unwrap();
        let mut bulk_receiver = BulkReceiver::new();
        sender.join(1, 0);
        let mut seeds = Vec::new();
        for tick in 0..40u64 {
            let now = tick as f64 * SLOT_MS;
            sender.push(tick, vec![tick as u8; (tick * 60) as usize]);
            uplink.push(vec![1; 30]).unwrap();
            exchange(&mut sender, &mut receiver, now);
            seeds.extend(sender.packet(1, now + SLOT_MS));
            seeds.extend(receiver.ack(now + SLOT_MS));
            seeds.extend(uplink.packet(now));
            seeds.extend(bulk.packet(now));
        }
        requests.accept(seeds.iter().find(|seed| kind(seed) == Some(PacketKind::Requests)).unwrap()).unwrap();
        seeds.extend(requests.ack());
        bulk_receiver.accept(seeds.iter().find(|seed| kind(seed) == Some(PacketKind::Bulk)).unwrap()).unwrap();
        seeds.extend(bulk_receiver.ack());
        for round in 0..60_000usize {
            let mut bytes = seeds[round % seeds.len()].clone();
            for _ in 0..1 + random.bits() % 4 {
                let at = random.bits() as usize % bytes.len();
                match random.bits() % 4 {
                    0 => bytes[at] = random.bits() as u8,
                    1 => bytes[at] = 0xff,
                    2 => bytes.truncate(at.max(1)),
                    _ => bytes.push(random.bits() as u8),
                }
            }
            let _ = receiver.accept(&bytes);
            let _ = requests.accept(&bytes);
            let _ = bulk_receiver.accept(&bytes);
            sender.on_ack(1, &bytes);
            uplink.on_ack(&bytes);
            bulk.on_ack(&bytes);
            assert!(receiver.open.len() as u64 <= WINDOW);
            assert!(receiver.held_bytes <= HELD_BYTES_MAX + 64 * PACKET_MAX);
            assert!(requests.open.len() <= REQUEST_WINDOW as usize);
            assert!(requests.ready.len() <= REQUEST_QUEUE_MAX + REQUEST_WINDOW as usize);
            assert!(bulk_receiver.transfer.as_ref().is_none_or(|transfer| transfer.bytes.len() <= transfer.total));
            assert!(sender.peers[&1].held.len() as u64 <= WINDOW);
            let now = 3000.0 + round as f64;
            sender.packet(1, now);
            uplink.packet(now);
            bulk.packet(now);
            receiver.ack(now);
            History::read(&bytes);
            if round % 64 == 0 {
                receiver.next();
                requests.next();
            }
        }
        assert_eq!(kind(&[MAGIC; PACKET_MAX + 1]), None);
        assert!(History::read(&[[0u8; 8], u64::MAX.to_le_bytes()].concat()).is_none());
    }
}
