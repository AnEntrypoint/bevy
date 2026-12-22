use super::place::{BodyKey, Place, Spot};

pub const EVENT_BYTES_MAX: usize = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Dig { at: Place, radius_mm: u16, depth_mm: i16 },
    Strike { body: BodyKey, point: [i16; 3], direction: [i8; 3], energy: u8 },
    Ignite { at: Spot, radius_mm: u16, power: u8 },
    Douse { at: Spot, radius_mm: u16 },
    Front { kind: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldEvent {
    pub tick: u64,
    pub actor: u16,
    pub seq: u32,
    pub act: Act,
}

impl WorldEvent {
    pub fn order(&self) -> (u64, u16, u32) {
        (self.tick, self.actor, self.seq)
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.extend_from_slice(&self.actor.to_le_bytes());
        out.extend_from_slice(&self.seq.to_le_bytes());
        match self.act {
            Act::Dig { at, radius_mm, depth_mm } => {
                out.push(0);
                put_place(out, at);
                out.extend_from_slice(&radius_mm.to_le_bytes());
                out.extend_from_slice(&depth_mm.to_le_bytes());
            }
            Act::Strike { body, point, direction, energy } => {
                out.push(1);
                out.extend_from_slice(&body.0.to_le_bytes());
                for p in point {
                    out.extend_from_slice(&p.to_le_bytes());
                }
                out.extend(direction.map(|d| d as u8));
                out.push(energy);
            }
            Act::Ignite { at, radius_mm, power } => {
                out.push(2);
                put_spot(out, at);
                out.extend_from_slice(&radius_mm.to_le_bytes());
                out.push(power);
            }
            Act::Douse { at, radius_mm } => {
                out.push(3);
                put_spot(out, at);
                out.extend_from_slice(&radius_mm.to_le_bytes());
            }
            Act::Front { kind } => out.extend_from_slice(&[4, kind]),
        }
    }

    pub fn decode(input: &mut &[u8]) -> Option<WorldEvent> {
        let tick = u64::from_le_bytes(take(input)?);
        let actor = u16::from_le_bytes(take(input)?);
        let seq = u32::from_le_bytes(take(input)?);
        let [kind] = take(input)?;
        let act = match kind {
            0 => Act::Dig { at: take_place(input)?, radius_mm: u16::from_le_bytes(take(input)?), depth_mm: i16::from_le_bytes(take(input)?) },
            1 => {
                let body = BodyKey(u64::from_le_bytes(take(input)?));
                let point = [i16::from_le_bytes(take(input)?), i16::from_le_bytes(take(input)?), i16::from_le_bytes(take(input)?)];
                let direction = take::<3>(input)?.map(|d| d as i8);
                let [energy] = take(input)?;
                Act::Strike { body, point, direction, energy }
            }
            2 => {
                let at = take_spot(input)?;
                let radius_mm = u16::from_le_bytes(take(input)?);
                let [power] = take(input)?;
                Act::Ignite { at, radius_mm, power }
            }
            3 => Act::Douse { at: take_spot(input)?, radius_mm: u16::from_le_bytes(take(input)?) },
            4 => {
                let [kind] = take(input)?;
                Act::Front { kind }
            }
            _ => return None,
        };
        Some(WorldEvent { tick, actor, seq, act })
    }
}

fn put_place(out: &mut Vec<u8>, at: Place) {
    out.push(at.face);
    out.extend_from_slice(&at.u.to_le_bytes());
    out.extend_from_slice(&at.v.to_le_bytes());
}

fn put_spot(out: &mut Vec<u8>, at: Spot) {
    put_place(out, at.place);
    out.extend_from_slice(&at.height_mm.to_le_bytes());
}

fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = input.split_first_chunk::<N>()?;
    *input = tail;
    Some(*head)
}

fn take_place(input: &mut &[u8]) -> Option<Place> {
    let [face] = take(input)?;
    Some(Place { face, u: i32::from_le_bytes(take(input)?), v: i32::from_le_bytes(take(input)?) })
}

fn take_spot(input: &mut &[u8]) -> Option<Spot> {
    Some(Spot { place: take_place(input)?, height_mm: i32::from_le_bytes(take(input)?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_act_round_trips_and_a_cut_buffer_is_refused() {
        let at = Place { face: 3, u: 41_000_123, v: -5 };
        let spot = Spot { place: at, height_mm: -1200 };
        let acts = [
            Act::Dig { at, radius_mm: 400, depth_mm: -150 },
            Act::Strike { body: BodyKey(u64::MAX - 3), point: [-900, 1200, 3], direction: [-127, 0, 90], energy: 200 },
            Act::Ignite { at: spot, radius_mm: 600, power: 255 },
            Act::Douse { at: spot, radius_mm: 900 },
            Act::Front { kind: 2 },
        ];
        for (seq, act) in acts.into_iter().enumerate() {
            let event = WorldEvent { tick: 1 << 40, actor: 7, seq: seq as u32, act };
            let mut bytes = Vec::new();
            event.encode(&mut bytes);
            assert!(bytes.len() <= EVENT_BYTES_MAX);
            assert_eq!(WorldEvent::decode(&mut bytes.as_slice()), Some(event));
            assert_eq!(WorldEvent::decode(&mut &bytes[..bytes.len() - 1]), None);
        }
    }
}
