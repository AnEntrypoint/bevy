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
}

impl Kind {
    fn from_byte(b: u8) -> Option<Kind> {
        Some(match b { 1 => Kind::Hello, 2 => Kind::Orders, 3 => Kind::Hash, 4 => Kind::Snapshot, 5 => Kind::Delta, 6 => Kind::Lobby, 7 => Kind::Chat, _ => return None })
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
            let mut body = Vec::with_capacity(2 + orders.len() * ORDER_BYTES);
            body.extend_from_slice(&(orders.len() as u16).to_le_bytes());
            for o in orders {
                body.push(o.player);
                body.push(o.cmd);
                body.extend_from_slice(&o.unit.to_le_bytes());
                body.extend_from_slice(&o.x.to_le_bytes());
                body.extend_from_slice(&o.y.to_le_bytes());
                body.extend_from_slice(&o.aux.to_le_bytes());
            }
            header(Kind::Orders, *tick, &body)
        }
        Frame::Hash { tick, hash } => header(Kind::Hash, *tick, &hash.to_le_bytes()),
        Frame::Snapshot { tick, body } => header(Kind::Snapshot, *tick, body),
        Frame::Delta { tick, body } => header(Kind::Delta, *tick, body),
        Frame::Lobby { body } => header(Kind::Lobby, 0, body),
        Frame::Chat { body } => header(Kind::Chat, 0, body),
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
        Kind::Orders => {
            if body.len() < 2 {
                return Err("orders frame has no count".to_owned());
            }
            let count = usize::from(u16::from_le_bytes([body[0], body[1]]));
            if body.len() != 2 + count * ORDER_BYTES {
                return Err("orders frame length does not match its count".to_owned());
            }
            let orders = (0..count)
                .map(|i| {
                    let at = 2 + i * ORDER_BYTES;
                    WireOrder {
                        player: body[at],
                        cmd: body[at + 1],
                        unit: u32::from_le_bytes(body[at + 2..at + 6].try_into().unwrap()),
                        x: i32::from_le_bytes(body[at + 6..at + 10].try_into().unwrap()),
                        y: i32::from_le_bytes(body[at + 10..at + 14].try_into().unwrap()),
                        aux: i32::from_le_bytes(body[at + 14..at + 18].try_into().unwrap()),
                    }
                })
                .collect();
            Frame::Orders { tick, orders }
        }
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
