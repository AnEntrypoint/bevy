pub const PROTOCOL: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Hello = 1,
    Orders = 2,
    Hash = 3,
    Snapshot = 4,
    Delta = 5,
    Lobby = 6,
    Chat = 7,
    Ticks = 8,
    TicksAck = 9,
    Asks = 10,
    AsksAck = 11,
    Welcome = 12,
    Want = 13,
    PastAck = 14,
    Dropped = 15,
}

pub const ROLE_HOST: u8 = 1;
pub const ROLE_JOINER: u8 = 2;
pub const GAME_PROTOCOL: u32 = 2;

impl Kind {
    fn from_byte(b: u8) -> Option<Kind> {
        Some(match b { 1 => Kind::Hello, 2 => Kind::Orders, 3 => Kind::Hash, 4 => Kind::Snapshot, 5 => Kind::Delta, 6 => Kind::Lobby, 7 => Kind::Chat, 8 => Kind::Ticks, 9 => Kind::TicksAck, 10 => Kind::Asks, 11 => Kind::AsksAck, 12 => Kind::Welcome, 13 => Kind::Want, 14 => Kind::PastAck, 15 => Kind::Dropped, _ => return None })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Frame {
    Hello { role: u8, seed: u64, protocol: u32 },
    Orders { tick: u64, orders: Vec<WireOrder> },
    Hash { tick: u64, hash: u64 },
    Snapshot { tick: u64, body: Vec<u8> },
    Delta { tick: u64, body: Vec<u8> },
    Lobby { body: Vec<u8> },
    Chat { body: Vec<u8> },
    Ticks { body: Vec<u8> },
    TicksAck { at_ms: u64, body: Vec<u8> },
    Asks { at_ms: u64, newest: Vec<(u32, u64)>, body: Vec<u8> },
    AsksAck { body: Vec<u8> },
    Welcome { peer: u32, session: u64, live: bool },
    Want { from: u64, id: u32, fresh: bool },
    PastAck { id: u32, parts: u32 },
    Dropped { orders: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireOrder {
    pub player: u8,
    pub cmd: u8,
    pub unit: u32,
    pub x: i32,
    pub y: i32,
    pub aux: i32,
}

pub const ORDER_BYTES: usize = 18;

pub fn put_orders(out: &mut Vec<u8>, orders: &[WireOrder]) {
    out.reserve(2 + orders.len() * ORDER_BYTES);
    out.extend_from_slice(&(orders.len() as u16).to_le_bytes());
    for o in orders {
        out.push(o.player);
        out.push(o.cmd);
        out.extend_from_slice(&o.unit.to_le_bytes());
        out.extend_from_slice(&o.x.to_le_bytes());
        out.extend_from_slice(&o.y.to_le_bytes());
        out.extend_from_slice(&o.aux.to_le_bytes());
    }
}

pub fn read_orders(body: &[u8]) -> Result<Vec<WireOrder>, String> {
    let (count, rest) = body.split_first_chunk::<2>().ok_or_else(|| "orders frame has no count".to_owned())?;
    let (records, spare) = rest.as_chunks::<ORDER_BYTES>();
    if records.len() != usize::from(u16::from_le_bytes(*count)) || !spare.is_empty() {
        return Err("orders frame length does not match its count".to_owned());
    }
    let word = |record: &[u8; ORDER_BYTES], at: usize| [record[at], record[at + 1], record[at + 2], record[at + 3]];
    Ok(records
        .iter()
        .map(|record| WireOrder {
            player: record[0],
            cmd: record[1],
            unit: u32::from_le_bytes(word(record, 2)),
            x: i32::from_le_bytes(word(record, 6)),
            y: i32::from_le_bytes(word(record, 10)),
            aux: i32::from_le_bytes(word(record, 14)),
        })
        .collect())
}

fn header(kind: Kind, tick: u64, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(9 + body.len());
    out.push(kind as u8);
    out.extend_from_slice(&tick.to_le_bytes());
    out.extend_from_slice(body);
    out
}

pub fn encode(frame: &Frame) -> Vec<u8> {
    match frame {
        Frame::Hello { role, seed, protocol } => {
            let mut body = vec![*role];
            body.extend_from_slice(&seed.to_le_bytes());
            body.extend_from_slice(&protocol.to_le_bytes());
            header(Kind::Hello, 0, &body)
        }
        Frame::Orders { tick, orders } => {
            let mut body = Vec::new();
            put_orders(&mut body, orders);
            header(Kind::Orders, *tick, &body)
        }
        Frame::Hash { tick, hash } => header(Kind::Hash, *tick, &hash.to_le_bytes()),
        Frame::Snapshot { tick, body } => header(Kind::Snapshot, *tick, body),
        Frame::Delta { tick, body } => header(Kind::Delta, *tick, body),
        Frame::Lobby { body } => header(Kind::Lobby, 0, body),
        Frame::Chat { body } => header(Kind::Chat, 0, body),
        Frame::Ticks { body } => header(Kind::Ticks, 0, body),
        Frame::TicksAck { at_ms, body } => header(Kind::TicksAck, *at_ms, body),
        Frame::Asks { at_ms, newest, body } => {
            let newest = &newest[..newest.len().min(usize::from(u8::MAX))];
            let mut out = vec![newest.len() as u8];
            for (unit, asked_ms) in newest {
                out.extend_from_slice(&unit.to_le_bytes());
                out.extend_from_slice(&asked_ms.to_le_bytes());
            }
            out.extend_from_slice(body);
            header(Kind::Asks, *at_ms, &out)
        }
        Frame::Dropped { orders } => header(Kind::Dropped, 0, &orders.to_le_bytes()),
        Frame::AsksAck { body } => header(Kind::AsksAck, 0, body),
        Frame::Welcome { peer, session, live } => {
            let mut body = peer.to_le_bytes().to_vec();
            body.extend_from_slice(&session.to_le_bytes());
            body.push(u8::from(*live));
            header(Kind::Welcome, 0, &body)
        }
        Frame::Want { from, id, fresh } => {
            let mut body = id.to_le_bytes().to_vec();
            body.push(u8::from(*fresh));
            header(Kind::Want, *from, &body)
        }
        Frame::PastAck { id, parts } => {
            let mut body = id.to_le_bytes().to_vec();
            body.extend_from_slice(&parts.to_le_bytes());
            header(Kind::PastAck, 0, &body)
        }
    }
}

pub fn decode(bytes: &[u8]) -> Result<Frame, String> {
    if bytes.len() < 9 {
        return Err("frame shorter than its header".to_owned());
    }
    let kind = Kind::from_byte(bytes[0]).ok_or_else(|| format!("unknown frame kind {}", bytes[0]))?;
    let tick = u64::from_le_bytes(bytes[1..9].try_into().map_err(|_| "tick".to_owned())?);
    let body = &bytes[9..];
    Ok(match kind {
        Kind::Hello => {
            if body.len() != 13 {
                return Err("hello has the wrong length".to_owned());
            }
            Frame::Hello { role: body[0], seed: u64::from_le_bytes(body[1..9].try_into().unwrap()), protocol: u32::from_le_bytes(body[9..13].try_into().unwrap()) }
        }
        Kind::Orders => Frame::Orders { tick, orders: read_orders(body)? },
        Kind::Hash => {
            if body.len() != 8 {
                return Err("hash frame has the wrong length".to_owned());
            }
            Frame::Hash { tick, hash: u64::from_le_bytes(body.try_into().unwrap()) }
        }
        Kind::Snapshot => Frame::Snapshot { tick, body: body.to_vec() },
        Kind::Delta => Frame::Delta { tick, body: body.to_vec() },
        Kind::Lobby => Frame::Lobby { body: body.to_vec() },
        Kind::Chat => Frame::Chat { body: body.to_vec() },
        Kind::Ticks => Frame::Ticks { body: body.to_vec() },
        Kind::TicksAck => Frame::TicksAck { at_ms: tick, body: body.to_vec() },
        Kind::Asks => {
            let (&count, mut rest) = body.split_first().ok_or_else(|| "asks have no count".to_owned())?;
            let mut newest = Vec::with_capacity(usize::from(count));
            for _ in 0..count {
                let (unit, after) = rest.split_first_chunk::<4>().ok_or_else(|| "asks are cut short".to_owned())?;
                let (asked_ms, after) = after.split_first_chunk::<8>().ok_or_else(|| "asks are cut short".to_owned())?;
                newest.push((u32::from_le_bytes(*unit), u64::from_le_bytes(*asked_ms)));
                rest = after;
            }
            Frame::Asks { at_ms: tick, newest, body: rest.to_vec() }
        }
        Kind::Dropped => Frame::Dropped { orders: u32::from_le_bytes(<[u8; 4]>::try_from(body).map_err(|_| "dropped has the wrong length".to_owned())?) },
        Kind::AsksAck => Frame::AsksAck { body: body.to_vec() },
        Kind::Welcome => match *body {
            [a, b, c, d, ref session @ .., live @ (0 | 1)] => {
                let session = <[u8; 8]>::try_from(session).map_err(|_| "welcome has the wrong length".to_owned())?;
                Frame::Welcome { peer: u32::from_le_bytes([a, b, c, d]), session: u64::from_le_bytes(session), live: live == 1 }
            }
            _ => return Err("welcome has the wrong shape".to_owned()),
        },
        Kind::Want => match *body {
            [a, b, c, d, fresh @ (0 | 1)] => Frame::Want { from: tick, id: u32::from_le_bytes([a, b, c, d]), fresh: fresh == 1 },
            _ => return Err("want has the wrong shape".to_owned()),
        },
        Kind::PastAck => match *body {
            [a, b, c, d, e, f, g, h] => Frame::PastAck { id: u32::from_le_bytes([a, b, c, d]), parts: u32::from_le_bytes([e, f, g, h]) },
            _ => return Err("past ack has the wrong length".to_owned()),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_round_trips() {
        let frames = vec![
            Frame::Hello { role: 2, seed: 20261130, protocol: PROTOCOL },
            Frame::Orders { tick: 96, orders: vec![WireOrder { player: 1, cmd: 0, unit: 9, x: -65536, y: 131072, aux: -7 }] },
            Frame::Hash { tick: 97, hash: 0xdead_beef_0102_0304 },
            Frame::Snapshot { tick: 100, body: vec![1, 2, 3] },
            Frame::Delta { tick: 101, body: vec![] },
            Frame::Lobby { body: vec![10, 0, 0, 0, 0, 0] },
            Frame::Chat { body: vec![3, 1, 103, 103] },
            Frame::Ticks { body: vec![4, 5] },
            Frame::TicksAck { at_ms: 88, body: vec![6] },
            Frame::Asks { at_ms: 1 << 40, newest: vec![(3, 1 << 39), (9, 4)], body: vec![7, 8, 9] },
            Frame::Asks { at_ms: 0, newest: vec![], body: vec![] },
            Frame::Dropped { orders: 4 },
            Frame::AsksAck { body: vec![] },
            Frame::Welcome { peer: 7, session: 0x0102_0304_0506_0708, live: true },
            Frame::Want { from: 1 << 33, id: 3, fresh: false },
            Frame::PastAck { id: 3, parts: 900 },
        ];
        for f in frames {
            assert_eq!(decode(&encode(&f)).unwrap(), f);
        }
    }

    #[test]
    fn a_hello_is_the_bridge_layout() {
        let bytes = encode(&Frame::Hello { role: 1, seed: 2, protocol: 1 });
        assert_eq!(bytes[0], 1);
        assert_eq!(bytes.len(), 9 + 13);
        assert_eq!(bytes[9], 1);
    }

    #[test]
    fn a_short_orders_frame_is_refused() {
        let mut bytes = encode(&Frame::Orders { tick: 1, orders: vec![WireOrder { player: 0, cmd: 0, unit: 0, x: 0, y: 0, aux: 0 }] });
        bytes.pop();
        assert!(decode(&bytes).is_err());
    }
}
