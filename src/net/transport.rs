use super::frames::{decode, encode, Frame};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerChange {
    Open(u32),
    Closed(u32),
}

pub trait Transport: Send + Sync + 'static {
    fn send_all(&mut self, bytes: &[u8]);
    fn send_to(&mut self, peer: u32, bytes: &[u8]);
    fn drain(&mut self) -> Vec<(u32, Vec<u8>)>;
    fn send_unreliable(&mut self, peer: u32, bytes: &[u8]) {
        self.send_to(peer, bytes);
    }
    fn changes(&mut self) -> Vec<PeerChange> {
        Vec::new()
    }
}

#[derive(bevy::prelude::Resource)]
pub struct Net(pub Box<dyn Transport>);

impl Net {
    pub fn send_frame_all(&mut self, frame: &Frame) {
        self.0.send_all(&encode(frame));
    }

    pub fn send_frame_to(&mut self, peer: u32, frame: &Frame) {
        self.0.send_to(peer, &encode(frame));
    }

    pub fn send_frame_unreliable(&mut self, peer: u32, frame: &Frame) {
        self.0.send_unreliable(peer, &encode(frame));
    }

    pub fn drain_frames(&mut self) -> Vec<(u32, Result<Frame, String>)> {
        self.0.drain().into_iter().map(|(peer, bytes)| (peer, decode(&bytes))).collect()
    }
}

#[derive(Default)]
pub struct Loopback {
    pub sent: Vec<(Option<u32>, Vec<u8>)>,
    pub inbox: Vec<(u32, Vec<u8>)>,
}

impl Transport for Loopback {
    fn send_all(&mut self, bytes: &[u8]) {
        self.sent.push((None, bytes.to_vec()));
    }

    fn send_to(&mut self, peer: u32, bytes: &[u8]) {
        self.sent.push((Some(peer), bytes.to_vec()));
    }

    fn drain(&mut self) -> Vec<(u32, Vec<u8>)> {
        std::mem::take(&mut self.inbox)
    }
}

#[cfg(test)]
pub mod room {
    use super::{PeerChange, Transport};
    use jayzee_world::lossy::{LossyLink, Profile, ReliableLink};
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Arc, Mutex, MutexGuard};

    struct Lane {
        steady: ReliableLink,
        loose: LossyLink,
    }

    pub struct Wire {
        profile: Profile,
        seed: u64,
        now_ms: f64,
        members: BTreeSet<u32>,
        lanes: BTreeMap<(u32, u32), Lane>,
        changes: BTreeMap<u32, Vec<PeerChange>>,
    }

    impl Wire {
        fn open(&mut self, a: u32, b: u32) {
            for (from, to) in [(a, b), (b, a)] {
                self.seed += 2;
                self.lanes.insert((from, to), Lane { steady: ReliableLink::new(self.seed, self.profile), loose: LossyLink::new(self.seed + 1, self.profile) });
                self.changes.entry(to).or_default().push(PeerChange::Open(from));
            }
        }

        fn close(&mut self, a: u32, b: u32) {
            for (from, to) in [(a, b), (b, a)] {
                if self.lanes.remove(&(from, to)).is_some() {
                    self.changes.entry(to).or_default().push(PeerChange::Closed(from));
                }
            }
        }
    }

    #[derive(Clone)]
    pub struct Room(Arc<Mutex<Wire>>);

    impl Room {
        pub fn new(seed: u64, profile: Profile) -> Room {
            Room(Arc::new(Mutex::new(Wire { profile, seed, now_ms: 0.0, members: BTreeSet::new(), lanes: BTreeMap::new(), changes: BTreeMap::new() })))
        }

        fn wire(&self) -> MutexGuard<'_, Wire> {
            self.0.lock().expect("the room is not poisoned")
        }

        pub fn enter(&self, me: u32) -> LossyEnd {
            let mut wire = self.wire();
            let others: Vec<u32> = wire.members.iter().copied().collect();
            wire.members.insert(me);
            for other in others {
                wire.open(me, other);
            }
            LossyEnd { me, room: self.clone() }
        }

        pub fn leave(&self, me: u32) {
            let mut wire = self.wire();
            wire.members.remove(&me);
            let others: Vec<u32> = wire.members.iter().copied().collect();
            for other in others {
                wire.close(me, other);
            }
            wire.changes.remove(&me);
        }

        pub fn cut(&self, a: u32, b: u32) {
            self.wire().close(a, b);
        }

        pub fn mend(&self, a: u32, b: u32) {
            self.wire().open(a, b);
        }

        pub fn at(&self, now_ms: f64) {
            self.wire().now_ms = now_ms;
        }
    }

    pub struct LossyEnd {
        me: u32,
        room: Room,
    }

    impl Transport for LossyEnd {
        fn send_all(&mut self, bytes: &[u8]) {
            let mut wire = self.room.wire();
            let now = wire.now_ms;
            for (_, lane) in wire.lanes.iter_mut().filter(|((from, _), _)| *from == self.me) {
                lane.steady.send(now, bytes.to_vec());
            }
        }

        fn send_to(&mut self, peer: u32, bytes: &[u8]) {
            let mut wire = self.room.wire();
            let now = wire.now_ms;
            if let Some(lane) = wire.lanes.get_mut(&(self.me, peer)) {
                lane.steady.send(now, bytes.to_vec());
            }
        }

        fn send_unreliable(&mut self, peer: u32, bytes: &[u8]) {
            let mut wire = self.room.wire();
            let now = wire.now_ms;
            if let Some(lane) = wire.lanes.get_mut(&(self.me, peer)) {
                lane.loose.send(now, bytes.to_vec());
            }
        }

        fn drain(&mut self) -> Vec<(u32, Vec<u8>)> {
            let mut wire = self.room.wire();
            let now = wire.now_ms;
            let mut out = Vec::new();
            for (&(from, _), lane) in wire.lanes.iter_mut().filter(|((_, to), _)| *to == self.me) {
                out.extend(lane.steady.arrive(now).into_iter().chain(lane.loose.arrive(now)).map(|bytes| (from, bytes)));
            }
            out
        }

        fn changes(&mut self) -> Vec<PeerChange> {
            self.room.wire().changes.remove(&self.me).unwrap_or_default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::room::Room;
    use crate::net::frames::{decode, encode, Frame, PROTOCOL};
    use jayzee_world::lossy::{Profile, GOOD};

    #[test]
    fn a_hello_sent_to_all_is_recorded_as_one_broadcast_frame() {
        let mut lb = Loopback::default();
        lb.send_all(&encode(&Frame::Hello { role: 0, seed: 1, protocol: PROTOCOL }));
        assert_eq!(lb.sent.len(), 1);
        assert_eq!(lb.sent[0].0, None);
        assert!(matches!(decode(&lb.sent[0].1), Ok(Frame::Hello { .. })));
    }

    #[test]
    fn an_unreliable_send_falls_back_to_the_reliable_one() {
        let mut lb = Loopback::default();
        lb.send_unreliable(4, &[1, 2]);
        assert_eq!(lb.sent, vec![(Some(4), vec![1, 2])]);
        assert!(lb.changes().is_empty());
    }

    #[test]
    fn a_lossy_room_loses_only_unreliable_sends_and_reports_who_comes_and_goes() {
        let room = Room::new(1, Profile { loss: 0.5, ..GOOD });
        let (mut a, mut b) = (room.enter(1), room.enter(2));
        assert_eq!((a.changes(), b.changes()), (vec![PeerChange::Open(2)], vec![PeerChange::Open(1)]));
        for id in 0..100u8 {
            a.send_to(2, &[0, id]);
            a.send_unreliable(2, &[1, id]);
        }
        room.at(1e9);
        let heard = b.drain();
        let steady: Vec<u8> = heard.iter().filter(|(_, bytes)| bytes[0] == 0).map(|(_, bytes)| bytes[1]).collect();
        let loose = heard.iter().filter(|(_, bytes)| bytes[0] == 1).count();
        assert_eq!(steady, (0..100).collect::<Vec<u8>>());
        assert!((10..90).contains(&loose), "{loose} of 100 crossed");
        room.cut(1, 2);
        assert_eq!((a.changes(), b.changes()), (vec![PeerChange::Closed(2)], vec![PeerChange::Closed(1)]));
        a.send_to(2, &[9]);
        room.at(2e9);
        assert!(b.drain().is_empty());
    }
}
