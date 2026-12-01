use super::frames::{decode, encode, Frame};

pub trait Transport: Send + Sync + 'static {
    fn send_all(&mut self, bytes: &[u8]);
    fn send_to(&mut self, peer: u32, bytes: &[u8]);
    fn drain(&mut self) -> Vec<(u32, Vec<u8>)>;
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
mod tests {
    use super::*;
    use crate::net::frames::{decode, encode, Frame, PROTOCOL};

    #[test]
    fn a_hello_sent_to_all_is_recorded_as_one_broadcast_frame() {
        let mut lb = Loopback::default();
        lb.send_all(&encode(&Frame::Hello { role: 0, seed: 1, protocol: PROTOCOL }));
        assert_eq!(lb.sent.len(), 1);
        assert_eq!(lb.sent[0].0, None);
        assert!(matches!(decode(&lb.sent[0].1), Ok(Frame::Hello { .. })));
    }
}
