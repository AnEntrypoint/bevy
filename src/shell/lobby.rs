use super::seam::{PlayerId, Seat, SeatKind, MAX_SEATS};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Claim(PlayerId),
    Mode(u8),
    FillBots,
    Remove(PlayerId),
    Start,
}

impl Action {
    pub fn encode(&self) -> Vec<u8> {
        match *self {
            Action::Claim(s) => vec![0, s],
            Action::Mode(m) => vec![1, m],
            Action::FillBots => vec![2],
            Action::Remove(s) => vec![3, s],
            Action::Start => vec![4],
        }
    }

    pub fn decode(b: &[u8]) -> Result<Action, &'static str> {
        match b {
            [0, s] => Ok(Action::Claim(*s)),
            [1, m] => Ok(Action::Mode(*m)),
            [2] => Ok(Action::FillBots),
            [3, s] => Ok(Action::Remove(*s)),
            [4] => Ok(Action::Start),
            [] => Err("empty lobby action"),
            _ => Err("unknown lobby action"),
        }
    }
}

#[derive(bevy::prelude::Resource, Clone, Debug)]
pub struct Lobby {
    pub seats: [Seat; MAX_SEATS],
    pub server: bool,
    pub local_seat: Option<PlayerId>,
    pub started: bool,
    pub world_ready: bool,
    pub mode: u8,
    pub outbox: Vec<Action>,
}

impl Lobby {
    pub fn server() -> Self {
        Self::with_role(true)
    }

    pub fn joiner() -> Self {
        Self::with_role(false)
    }

    fn with_role(server: bool) -> Self {
        Self { seats: [Seat::EMPTY; MAX_SEATS], server, local_seat: None, started: false, world_ready: false, mode: 0, outbox: Vec::new() }
    }

    pub fn is_server(&self) -> bool {
        self.server
    }

    pub fn mark_world_ready(&mut self) {
        self.world_ready = true;
    }

    pub fn act(&mut self, from: u32, action: Action) -> Result<(), &'static str> {
        if self.server {
            self.apply(from, action)
        } else {
            self.outbox.push(action);
            Ok(())
        }
    }

    pub fn take_outbox(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.outbox)
    }

    pub fn receive(&mut self, from: u32, bytes: &[u8]) -> Result<(), &'static str> {
        if !self.server {
            return Err("only the server page applies lobby actions");
        }
        let action = Action::decode(bytes)?;
        self.apply(from, action)
    }

    fn apply(&mut self, from: u32, action: Action) -> Result<(), &'static str> {
        match action {
            Action::Claim(seat) => {
                if self.human_seat_of(from).is_some() {
                    return Err("this player already has a seat");
                }
                let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
                if slot.kind != SeatKind::Empty {
                    return Err("seat is taken");
                }
                *slot = Seat { kind: SeatKind::Human, peer: from };
                Ok(())
            }
            Action::Mode(mode) => {
                self.require_seated(from)?;
                self.mode = mode;
                Ok(())
            }
            Action::FillBots => {
                self.require_seated(from)?;
                for slot in self.seats.iter_mut().filter(|s| s.kind == SeatKind::Empty) {
                    *slot = Seat { kind: SeatKind::Bot, peer: 0 };
                }
                Ok(())
            }
            Action::Remove(seat) => {
                self.require_seated(from)?;
                let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
                if slot.kind == SeatKind::Empty {
                    return Err("seat is already empty");
                }
                *slot = Seat::EMPTY;
                Ok(())
            }
            Action::Start => {
                self.require_seated(from)?;
                if !self.world_ready {
                    return Err("the world is not ready");
                }
                self.started = true;
                Ok(())
            }
        }
    }

    pub fn bot_seats(&self) -> Vec<PlayerId> {
        self.seats.iter().enumerate().filter(|(_, s)| s.kind == SeatKind::Bot).map(|(i, _)| i as PlayerId).collect()
    }

    pub fn human_seat_of(&self, peer: u32) -> Option<PlayerId> {
        self.seats.iter().position(|s| s.kind == SeatKind::Human && s.peer == peer).map(|i| i as PlayerId)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + MAX_SEATS * 5 + 2);
        out.push(MAX_SEATS as u8);
        for s in &self.seats {
            out.push(match s.kind { SeatKind::Empty => 0, SeatKind::Human => 1, SeatKind::Bot => 2 });
            out.extend_from_slice(&s.peer.to_le_bytes());
        }
        out.push(self.mode);
        out.push(u8::from(self.started));
        out
    }

    pub fn adopt(&mut self, body: &[u8]) -> Result<(), &'static str> {
        if body.len() != 1 + MAX_SEATS * 5 + 2 || usize::from(body[0]) != MAX_SEATS {
            return Err("lobby frame has the wrong shape");
        }
        for (i, slot) in self.seats.iter_mut().enumerate() {
            let at = 1 + i * 5;
            let kind = match body[at] { 0 => SeatKind::Empty, 1 => SeatKind::Human, 2 => SeatKind::Bot, _ => return Err("unknown seat kind") };
            let peer = u32::from_le_bytes([body[at + 1], body[at + 2], body[at + 3], body[at + 4]]);
            *slot = Seat { kind, peer };
        }
        self.mode = body[1 + MAX_SEATS * 5];
        self.started = body[2 + MAX_SEATS * 5] != 0;
        Ok(())
    }



    fn require_seated(&self, from: u32) -> Result<(), &'static str> {
        if self.human_seat_of(from).is_some() { Ok(()) } else { Err("claim a seat first") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server_with_seat(peer: u32, seat: PlayerId) -> Lobby {
        let mut server = Lobby::server();
        server.act(peer, Action::Claim(seat)).unwrap();
        server
    }

    #[test]
    fn a_joiner_relays_its_actions_and_does_not_apply_them() {
        let mut joiner = Lobby::joiner();
        joiner.act(9, Action::Claim(2)).unwrap();
        joiner.act(9, Action::Start).unwrap();
        assert!(!joiner.started);
        assert_eq!(joiner.seats[2].kind, SeatKind::Empty);
        let relayed = joiner.take_outbox();
        assert_eq!(relayed, vec![Action::Claim(2), Action::Start]);
        assert!(joiner.receive(9, &[4]).is_err(), "only the server page applies actions");
    }

    #[test]
    fn the_server_applies_a_relayed_claim_from_the_sender_identity() {
        let mut server = Lobby::server();
        let mut joiner = Lobby::joiner();
        joiner.act(9, Action::Claim(2)).unwrap();
        for action in joiner.take_outbox() {
            server.receive(9, &action.encode()).unwrap();
        }
        assert_eq!(server.human_seat_of(9), Some(2));
        assert!(server.is_server());
        assert!(!joiner.is_server());
    }

    #[test]
    fn any_seated_joiner_can_fill_set_mode_remove_and_start_once_the_world_is_ready() {
        let mut server = server_with_seat(9, 2);
        server.act(9, Action::FillBots).unwrap();
        server.act(9, Action::Mode(3)).unwrap();
        assert_eq!(server.mode, 3);
        server.act(9, Action::Remove(4)).unwrap();
        assert_eq!(server.seats[4].kind, SeatKind::Empty);
        assert!(server.act(9, Action::Start).is_err(), "the world is not ready");
        server.mark_world_ready();
        server.act(9, Action::Start).unwrap();
        assert!(server.started);
    }

    #[test]
    fn an_unseated_joiner_is_refused_and_one_seat_per_joiner() {
        let mut server = server_with_seat(9, 0);
        assert!(server.act(4, Action::FillBots).is_err());
        assert!(server.act(4, Action::Mode(1)).is_err());
        assert!(server.act(9, Action::Claim(1)).is_err(), "a second seat for one joiner is refused");
        assert!(server.act(4, Action::Claim(0)).is_err(), "a taken seat is refused");
        let refusal = server.act(4, Action::FillBots).unwrap_err();
        assert!(!refusal.contains("host"));
    }

    #[test]
    fn actions_encode_and_decode_and_unknown_bytes_are_refused() {
        for action in [Action::Claim(3), Action::Mode(2), Action::FillBots, Action::Remove(5), Action::Start] {
            assert_eq!(Action::decode(&action.encode()), Ok(action));
        }
        assert!(Action::decode(&[9]).is_err());
        assert!(Action::decode(&[]).is_err());
    }

    #[test]
    fn the_lobby_frame_round_trips() {
        let mut host = server_with_seat(42, 3);
        host.act(42, Action::FillBots).unwrap();
        let mut client = Lobby::joiner();
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.seats, host.seats);
        host.act(42, Action::Mode(2)).unwrap();
        host.mark_world_ready();
        host.act(42, Action::Start).unwrap();
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.mode, 2);
        assert!(client.started);
    }
}
