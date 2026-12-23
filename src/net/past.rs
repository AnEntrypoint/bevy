use std::collections::BTreeMap;

use super::frames::{decode, encode, put_orders, read_orders, Frame, WireOrder};

const PART_BYTES: usize = 2048;
const WINDOW_START: u32 = 64;
const WINDOW_MAX: u32 = 512;
const PARTS_PER_TURN: usize = 8;
const PART_HEADER: usize = 28;
const HASHED: u8 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tick {
    pub orders: Vec<WireOrder>,
    pub hash: Option<u64>,
}

impl Tick {
    pub fn is_idle(&self) -> bool {
        self.orders.is_empty() && self.hash.is_none()
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.is_idle() {
            return out;
        }
        out.push(if self.hash.is_some() { HASHED } else { 0 });
        if let Some(hash) = self.hash {
            out.extend_from_slice(&hash.to_le_bytes());
        }
        if !self.orders.is_empty() {
            put_orders(&mut out, &self.orders);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Result<Tick, String> {
        let Some((&flags, rest)) = bytes.split_first() else { return Ok(Tick::default()) };
        let (hash, rest) = match flags {
            0 => (None, rest),
            HASHED => {
                let (hash, rest) = rest.split_first_chunk::<8>().ok_or_else(|| "tick hash is cut short".to_owned())?;
                (Some(u64::from_le_bytes(*hash)), rest)
            }
            _ => return Err(format!("unknown tick flags {flags}")),
        };
        let orders = if rest.is_empty() { Vec::new() } else { read_orders(rest)? };
        Ok(Tick { orders, hash })
    }
}

pub fn record(replay: &mut Vec<u8>, tick: u64, orders: Vec<WireOrder>) {
    let bytes = encode(&Frame::Orders { tick, orders });
    replay.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    replay.extend_from_slice(&bytes);
}

pub fn take_recorded(bytes: &[u8]) -> Result<Option<(u64, Vec<WireOrder>, usize)>, String> {
    let Some((length, rest)) = bytes.split_first_chunk::<4>() else { return Ok(None) };
    let length = u32::from_le_bytes(*length) as usize;
    let Some(frame) = rest.get(..length) else { return Ok(None) };
    match decode(frame)? {
        Frame::Orders { tick, orders } => Ok(Some((tick, orders, 4 + length))),
        _ => Err("the history holds a frame that is not orders".to_owned()),
    }
}

#[derive(Default)]
pub struct Index {
    pub next: u64,
    starts: Vec<(u64, usize)>,
}

impl Index {
    pub fn new(first: u64) -> Index {
        Index { next: first, starts: Vec::new() }
    }

    pub fn note(&mut self, tick: u64, start: usize) {
        self.starts.push((tick, start));
    }

    pub fn since(&self, from: u64, replay: &[u8]) -> Vec<u8> {
        let at = self.starts.partition_point(|&(tick, _)| tick < from);
        self.starts.get(at).and_then(|&(_, start)| replay.get(start..)).unwrap_or_default().to_vec()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub id: u32,
    pub until: u64,
    pub from: u64,
    pub hash: u64,
    pub part: u32,
    pub parts: u32,
    pub bytes: Vec<u8>,
}

impl Part {
    pub fn frame(&self) -> Frame {
        let mut body = Vec::with_capacity(PART_HEADER + self.bytes.len());
        body.extend_from_slice(&self.id.to_le_bytes());
        body.extend_from_slice(&self.from.to_le_bytes());
        body.extend_from_slice(&self.hash.to_le_bytes());
        body.extend_from_slice(&self.part.to_le_bytes());
        body.extend_from_slice(&self.parts.to_le_bytes());
        body.extend_from_slice(&self.bytes);
        Frame::Snapshot { tick: self.until, body }
    }

    pub fn read(until: u64, body: &[u8]) -> Option<Part> {
        let (id, rest) = body.split_first_chunk::<4>()?;
        let (from, rest) = rest.split_first_chunk::<8>()?;
        let (hash, rest) = rest.split_first_chunk::<8>()?;
        let (part, rest) = rest.split_first_chunk::<4>()?;
        let (parts, rest) = rest.split_first_chunk::<4>()?;
        Some(Part {
            id: u32::from_le_bytes(*id),
            until,
            from: u64::from_le_bytes(*from),
            hash: u64::from_le_bytes(*hash),
            part: u32::from_le_bytes(*part),
            parts: u32::from_le_bytes(*parts),
            bytes: rest.to_vec(),
        })
    }
}

pub struct Transfer {
    pub id: u32,
    from: u64,
    until: u64,
    hash: u64,
    bytes: Vec<u8>,
    sent: u32,
    acked: u32,
    window: u32,
}

impl Transfer {
    pub fn new(id: u32, from: u64, until: u64, hash: u64, bytes: Vec<u8>) -> Transfer {
        Transfer { id, from, until, hash, bytes, sent: 0, acked: 0, window: WINDOW_START }
    }

    fn parts(&self) -> u32 {
        self.bytes.len().div_ceil(PART_BYTES).max(1) as u32
    }

    pub fn on_ack(&mut self, parts: u32) {
        let acked = parts.min(self.sent).max(self.acked);
        self.window = (self.window + acked - self.acked).min(WINDOW_MAX);
        self.acked = acked;
    }

    pub fn is_done(&self) -> bool {
        self.acked == self.parts()
    }

    pub fn turn(&mut self, turns: usize) -> Vec<Frame> {
        let mut out = Vec::new();
        while out.len() < PARTS_PER_TURN * turns && self.sent < self.parts() && self.sent - self.acked < self.window {
            let start = self.sent as usize * PART_BYTES;
            let end = (start + PART_BYTES).min(self.bytes.len());
            let part = Part { id: self.id, until: self.until, from: self.from, hash: self.hash, part: self.sent, parts: self.parts(), bytes: self.bytes[start..end].to_vec() };
            out.push(part.frame());
            self.sent += 1;
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct TickLog {
    ticks: BTreeMap<u64, Tick>,
    next: u64,
    complete: u64,
    run: std::ops::Range<u64>,
}

impl TickLog {
    pub fn new(first: u64) -> TickLog {
        TickLog { ticks: BTreeMap::new(), next: first, complete: first, run: first..first }
    }

    pub fn complete(&self) -> u64 {
        self.complete
    }

    pub fn next(&self) -> u64 {
        self.next
    }

    pub fn heard_until(&self) -> u64 {
        self.complete.max(self.run.end)
    }

    pub fn backlog(&self) -> u64 {
        self.complete - self.next
    }

    fn keep(&mut self, tick: u64, record: Tick) {
        if tick < self.next || record.is_idle() {
            return;
        }
        let held = self.ticks.entry(tick).or_default();
        if held.orders.is_empty() {
            held.orders = record.orders;
        }
        held.hash = held.hash.or(record.hash);
    }

    fn join(&mut self) {
        if self.run.start <= self.complete {
            self.complete = self.complete.max(self.run.end);
        }
    }

    pub fn stream(&mut self, tick: u64, record: Tick) {
        if tick != self.run.end {
            self.run = tick..tick;
        }
        self.run.end = tick + 1;
        self.keep(tick, record);
        self.join();
    }

    pub fn past(&mut self, tick: u64, orders: Vec<WireOrder>) {
        self.keep(tick, Tick { orders, hash: None });
    }

    pub fn past_until(&mut self, from: u64, until: u64, hash: Option<u64>) {
        if from > self.complete {
            return;
        }
        if let Some(last) = until.checked_sub(1).filter(|&last| last >= from) {
            self.keep(last, Tick { orders: Vec::new(), hash });
        }
        self.complete = self.complete.max(until);
        self.join();
    }

    pub fn take(&mut self) -> Option<(u64, Tick)> {
        if self.next >= self.complete {
            return None;
        }
        let tick = self.next;
        self.next += 1;
        Some((tick, self.ticks.remove(&tick).unwrap_or_default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(unit: u32) -> WireOrder {
        WireOrder { player: 1, cmd: 0, unit, x: -5, y: 6, aux: 7 }
    }

    #[test]
    fn a_tick_survives_the_wire_and_an_idle_one_costs_nothing() {
        for tick in [
            Tick::default(),
            Tick { orders: vec![order(1)], hash: None },
            Tick { orders: Vec::new(), hash: Some(u64::MAX - 4) },
            Tick { orders: vec![order(1), order(2)], hash: Some(3) },
        ] {
            assert_eq!(Tick::decode(&tick.encode()), Ok(tick));
        }
        assert!(Tick::default().encode().is_empty());
        let bytes = Tick { orders: vec![order(1)], hash: Some(3) }.encode();
        assert!(Tick::decode(&bytes[..bytes.len() - 1]).is_err());
        assert!(Tick::decode(&[9]).is_err());
    }

    fn recorded(ticks: &[u64]) -> (Index, Vec<u8>) {
        let (mut index, mut replay) = (Index::new(0), Vec::new());
        for &tick in ticks {
            index.note(tick, replay.len());
            record(&mut replay, tick, vec![order(tick as u32); 1 + tick as usize % 3]);
        }
        (index, replay)
    }

    #[test]
    fn the_index_cuts_the_recording_at_a_tick() {
        let (index, replay) = recorded(&[2, 5, 9]);
        assert_eq!(index.since(0, &replay), replay);
        assert_eq!(index.since(10, &replay), Vec::<u8>::new());
        let tail = index.since(3, &replay);
        let (tick, orders, used) = take_recorded(&tail).unwrap().expect("a whole record");
        assert_eq!((tick, orders.len()), (5, 3));
        assert_eq!(take_recorded(&tail[used..]).unwrap().map(|(tick, ..)| tick), Some(9));
        assert_eq!(take_recorded(&tail[..used - 1]).unwrap(), None);
    }

    #[test]
    fn a_host_that_turned_late_sends_the_parts_of_the_turns_it_missed() {
        let bytes: Vec<u8> = (0..PART_BYTES * 200).map(|at| at as u8).collect();
        let mut transfer = Transfer::new(4, 0, 3000, 77, bytes);
        assert_eq!(transfer.turn(48).len(), WINDOW_START as usize, "the window still holds it");
        transfer.on_ack(WINDOW_START);
        assert_eq!(transfer.turn(48).len(), 2 * WINDOW_START as usize);
        transfer.on_ack(3 * WINDOW_START);
        assert_eq!(transfer.turn(1).len(), PARTS_PER_TURN, "a turn in time sends as before");
    }

    #[test]
    fn a_transfer_sends_every_byte_once_and_waits_for_acks() {
        let ticks: Vec<u64> = (0..3000).collect();
        let (index, replay) = recorded(&ticks);
        let mut transfer = Transfer::new(4, 0, 3000, 77, index.since(0, &replay));
        let (mut got, mut heard) = (Vec::new(), 0);
        for _ in 0..PARTS_PER_TURN {
            for frame in transfer.turn(1) {
                let Frame::Snapshot { tick, body } = frame else { panic!("a history part") };
                let part = Part::read(tick, &body).expect("a whole part");
                assert_eq!((part.id, part.until, part.hash, part.part), (4, 3000, 77, heard));
                got.extend(part.bytes);
                heard += 1;
            }
        }
        assert_eq!(heard, WINDOW_START, "nothing more leaves before an ack");
        while !transfer.is_done() {
            transfer.on_ack(heard);
            for frame in transfer.turn(1) {
                let Frame::Snapshot { tick, body } = frame else { panic!("a history part") };
                got.extend(Part::read(tick, &body).expect("a whole part").bytes);
                heard += 1;
            }
        }
        assert_eq!(got, replay);
    }

    #[test]
    fn a_log_never_reads_a_missing_tick_as_an_idle_one() {
        let mut log = TickLog::new(0);
        log.stream(0, Tick::default());
        log.stream(5, Tick { orders: vec![order(5)], hash: None });
        assert_eq!(log.take(), Some((0, Tick::default())));
        assert_eq!(log.take(), None);
        log.past(3, vec![order(3)]);
        log.past_until(1, 4, None);
        assert_eq!(log.complete(), 4);
        log.past_until(4, 5, Some(8));
        assert_eq!(log.complete(), 6, "the streamed run joins once the gap is filled");
        let ran: Vec<(u64, Tick)> = std::iter::from_fn(|| log.take()).collect();
        assert_eq!(ran.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(), vec![1, 2, 3, 4, 5]);
        assert_eq!((ran[2].1.orders.clone(), ran[3].1.hash, ran[4].1.orders.clone()), (vec![order(3)], Some(8), vec![order(5)]));
    }

    #[test]
    fn a_history_that_starts_past_the_log_is_not_taken() {
        let mut log = TickLog::new(0);
        log.past_until(3, 9, None);
        assert_eq!((log.complete(), log.take()), (0, None));
    }
}
