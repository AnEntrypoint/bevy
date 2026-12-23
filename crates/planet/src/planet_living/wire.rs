use super::chart::Fine;
use jayzee_world::bodies;
use jayzee_world::place::{Place, Spot};
use jayzee_world::state::Refusal;
use jayzee_world::stream;

pub const NAME_BYTES_MAX: usize = 24;
const CARD: u8 = 3;
const HOST_CARD: u8 = 5;
const REFUSALS: [Refusal; 10] = [
    Refusal::Absurd,
    Refusal::Forged,
    Refusal::HostOnly,
    Refusal::Unknown,
    Refusal::TooFar,
    Refusal::TooFast,
    Refusal::Crowded,
    Refusal::Full,
    Refusal::TooManyFires,
    Refusal::Missed,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    pub life: u32,
    pub epoch: u32,
    pub next_tick: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub room_ms: f64,
    pub spot: Spot,
    pub velocity: [i16; 3],
    pub yaw_q16: u16,
    pub pitch_deg: i8,
    pub grounded: bool,
    pub tool: u8,
    pub works: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    pub actor: u16,
    pub seq: u32,
    pub why: Refusal,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Letter {
    Hello(Hello),
    Pose(Pose),
    Card { name: String, hosts: bool },
    Stream(stream::PacketKind),
    Bodies,
}

impl Pose {
    pub fn fine(&self) -> Fine {
        Fine::of(self.spot)
    }
}

pub fn take<const N: usize>(input: &mut &[u8]) -> Option<[u8; N]> {
    let (head, tail) = input.split_first_chunk::<N>()?;
    *input = tail;
    Some(*head)
}

pub fn take_block<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let length = u32::from_le_bytes(take(input)?) as usize;
    let (head, tail) = input.split_at_checked(length)?;
    *input = tail;
    Some(head)
}

pub fn put_block(out: &mut Vec<u8>, block: &[u8]) {
    out.extend_from_slice(&(block.len() as u32).to_le_bytes());
    out.extend_from_slice(block);
}

pub fn hello(hello: Hello) -> Vec<u8> {
    let mut out = vec![1];
    out.extend_from_slice(&hello.life.to_le_bytes());
    out.extend_from_slice(&hello.epoch.to_le_bytes());
    out.extend_from_slice(&hello.next_tick.to_le_bytes());
    out
}

pub fn pose(pose: &Pose) -> Vec<u8> {
    let mut out = vec![2];
    out.extend_from_slice(&pose.room_ms.to_le_bytes());
    out.push(pose.spot.place.face);
    for value in [pose.spot.place.u, pose.spot.place.v, pose.spot.height_mm] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for value in pose.velocity {
        out.extend_from_slice(&value.to_le_bytes());
    }
    out.extend_from_slice(&pose.yaw_q16.to_le_bytes());
    out.extend_from_slice(&[pose.pitch_deg as u8, u8::from(pose.grounded), pose.tool, pose.works]);
    out
}

pub fn card(name: &str, hosts: bool) -> Vec<u8> {
    let mut end = name.len().min(NAME_BYTES_MAX);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let mut out = vec![if hosts { HOST_CARD } else { CARD }];
    out.extend_from_slice(&name.as_bytes()[..end]);
    out
}

pub fn put_refused(out: &mut Vec<u8>, refused: Refused) {
    out.extend_from_slice(&refused.actor.to_le_bytes());
    out.extend_from_slice(&refused.seq.to_le_bytes());
    out.push(REFUSALS.iter().position(|known| *known == refused.why).unwrap_or(0) as u8);
}

pub fn take_refused(input: &mut &[u8]) -> Option<Refused> {
    let actor = u16::from_le_bytes(take(input)?);
    let seq = u32::from_le_bytes(take(input)?);
    let [why] = take(input)?;
    Some(Refused { actor, seq, why: *REFUSALS.get(usize::from(why))? })
}

fn read_pose(input: &mut &[u8]) -> Option<Pose> {
    let room_ms = f64::from_le_bytes(take(input)?);
    let [face] = take(input)?;
    let place = Place { face, u: i32::from_le_bytes(take(input)?), v: i32::from_le_bytes(take(input)?) };
    let height_mm = i32::from_le_bytes(take(input)?);
    let velocity = [i16::from_le_bytes(take(input)?), i16::from_le_bytes(take(input)?), i16::from_le_bytes(take(input)?)];
    let yaw_q16 = u16::from_le_bytes(take(input)?);
    let [pitch, grounded, tool, works] = take(input)?;
    room_ms.is_finite().then_some(Pose { room_ms, spot: Spot { place, height_mm }, velocity, yaw_q16, pitch_deg: (pitch as i8).clamp(-90, 90), grounded: grounded != 0, tool, works })
}

pub fn read(bytes: &[u8]) -> Option<Letter> {
    if let Some(kind) = stream::kind(bytes) {
        return Some(Letter::Stream(kind));
    }
    if bodies::is_packet(bytes) {
        return Some(Letter::Bodies);
    }
    let mut input = bytes;
    let [tag] = take(&mut input)?;
    let letter = match tag {
        1 => Letter::Hello(Hello { life: u32::from_le_bytes(take(&mut input)?), epoch: u32::from_le_bytes(take(&mut input)?), next_tick: u64::from_le_bytes(take(&mut input)?) }),
        2 => Letter::Pose(read_pose(&mut input)?),
        CARD | HOST_CARD if input.len() <= NAME_BYTES_MAX => {
            let name = std::str::from_utf8(std::mem::take(&mut input)).ok()?;
            Letter::Card { name: name.chars().filter(|letter| !letter.is_control()).collect(), hosts: tag == HOST_CARD }
        }
        _ => return None,
    };
    input.is_empty().then_some(letter)
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSE: Pose = Pose {
        room_ms: 1234.5,
        spot: Spot { place: Place { face: 5, u: 9, v: 99_000_000 }, height_mm: -30 },
        velocity: [-4000, 12, 5000],
        yaw_q16: 40_000,
        pitch_deg: -35,
        grounded: true,
        tool: 2,
        works: 9,
    };

    #[test]
    fn every_letter_round_trips_and_a_cut_one_is_refused() {
        let greeting = Hello { life: 7, epoch: 9, next_tick: 1 << 40 };
        for (bytes, letter) in [(hello(greeting), Letter::Hello(greeting)), (pose(&POSE), Letter::Pose(POSE))] {
            assert_eq!(read(&bytes), Some(letter));
            assert_eq!(read(&bytes[..bytes.len() - 1]), None);
        }
    }

    #[test]
    fn a_long_name_is_cut_between_letters_and_control_letters_are_dropped() {
        let Some(Letter::Card { name, hosts: false }) = read(&card(&"é".repeat(20), false)) else { panic!("a card") };
        assert_eq!(name, "é".repeat(12));
        for hosts in [false, true] {
            assert_eq!(read(&card("a\u{7}b\n", hosts)), Some(Letter::Card { name: "ab".into(), hosts }));
        }
        assert_eq!(read(&[&[3][..], &[b'x'; NAME_BYTES_MAX + 1]].concat()), None);
    }

    #[test]
    fn every_reason_for_a_refusal_crosses_the_wire() {
        for why in REFUSALS {
            let refused = Refused { actor: 2, seq: 3, why };
            let mut bytes = Vec::new();
            put_refused(&mut bytes, refused);
            assert_eq!(take_refused(&mut bytes.as_slice()), Some(refused));
            assert_eq!(take_refused(&mut &bytes[..bytes.len() - 1]), None);
        }
        assert_eq!(take_refused(&mut [0, 0, 0, 0, 0, 0, 200].as_slice()), None);
    }

    #[test]
    fn a_pose_without_a_time_is_refused() {
        assert_eq!(read(&pose(&Pose { room_ms: f64::NAN, ..POSE })), None);
    }

    #[test]
    fn packets_of_loose_bodies_are_known_by_their_tag() {
        assert_eq!(read(&[&[bodies::TAG][..], &[0; 9]].concat()), Some(Letter::Bodies));
        assert_eq!(read(&[bodies::TAG]), None);
    }

    #[test]
    fn stream_packets_are_told_apart_from_letters() {
        let mut sender = stream::TickSender::with_epoch(3, 0);
        sender.join(1, 0);
        sender.push(0, vec![1]);
        assert_eq!(read(&sender.packet(1, 0.0).unwrap()), Some(Letter::Stream(stream::PacketKind::Ticks)));
        assert_eq!(read(&[]), None);
    }
}
