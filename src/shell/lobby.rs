use super::seam::{PlayerId, Seat, SeatKind, MAX_SEATS};

#[derive(bevy::prelude::Resource, Clone, Debug)]
pub struct Lobby {
    pub seats: [Seat; MAX_SEATS],
    pub is_host: bool,
    pub local_seat: Option<PlayerId>,
    pub started: bool,
}

impl Lobby {
    pub fn new(is_host: bool) -> Self {
        Self { seats: [Seat::EMPTY; MAX_SEATS], is_host, local_seat: None, started: false }
    }

    pub fn claim(&mut self, seat: PlayerId, peer: u32) -> Result<(), &'static str> {
        let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
        if slot.kind != SeatKind::Empty {
            return Err("seat is taken");
        }
        *slot = Seat { kind: SeatKind::Human, peer };
        Ok(())
    }

    pub fn fill_with_bots(&mut self) -> Result<usize, &'static str> {
        self.require_host()?;
        let mut filled = 0;
        for slot in self.seats.iter_mut().filter(|s| s.kind == SeatKind::Empty) {
            *slot = Seat { kind: SeatKind::Bot, peer: 0 };
            filled += 1;
        }
        Ok(filled)
    }

    pub fn remove_bot(&mut self, seat: PlayerId) -> Result<(), &'static str> {
        self.require_host()?;
        let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
        if slot.kind != SeatKind::Bot {
            return Err("only a bot seat can be removed");
        }
        *slot = Seat::EMPTY;
        Ok(())
    }

    pub fn start(&mut self) -> Result<(), &'static str> {
        self.require_host()?;
        if self.seats.iter().all(|s| s.kind == SeatKind::Empty) {
            return Err("no seat is taken");
        }
        self.started = true;
        Ok(())
    }

    pub fn bot_seats(&self) -> Vec<PlayerId> {
        self.seats.iter().enumerate().filter(|(_, s)| s.kind == SeatKind::Bot).map(|(i, _)| i as PlayerId).collect()
    }

    pub fn human_seat_of(&self, peer: u32) -> Option<PlayerId> {
        self.seats.iter().position(|s| s.kind == SeatKind::Human && s.peer == peer).map(|i| i as PlayerId)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(1 + MAX_SEATS * 5);
        out.push(MAX_SEATS as u8);
        for s in &self.seats {
            out.push(match s.kind { SeatKind::Empty => 0, SeatKind::Human => 1, SeatKind::Bot => 2 });
            out.extend_from_slice(&s.peer.to_le_bytes());
        }
        out
    }

    pub fn adopt(&mut self, body: &[u8]) -> Result<(), &'static str> {
        if body.len() != 1 + MAX_SEATS * 5 || usize::from(body[0]) != MAX_SEATS {
            return Err("lobby frame has the wrong shape");
        }
        for (i, slot) in self.seats.iter_mut().enumerate() {
            let at = 1 + i * 5;
            let kind = match body[at] { 0 => SeatKind::Empty, 1 => SeatKind::Human, 2 => SeatKind::Bot, _ => return Err("unknown seat kind") };
            let peer = u32::from_le_bytes([body[at + 1], body[at + 2], body[at + 3], body[at + 4]]);
            *slot = Seat { kind, peer };
        }
        Ok(())
    }

    fn require_host(&self) -> Result<(), &'static str> {
        if self.is_host { Ok(()) } else { Err("only the host can change the lobby") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_turns_empty_seats_into_bots_and_keeps_humans() {
        let mut lobby = Lobby::new(true);
        lobby.claim(0, 7).unwrap();
        assert_eq!(lobby.fill_with_bots().unwrap(), MAX_SEATS - 1);
        assert_eq!(lobby.seats[0].kind, SeatKind::Human);
        assert_eq!(lobby.bot_seats().len(), MAX_SEATS - 1);
    }

    #[test]
    fn only_the_host_fills_or_removes_and_only_bots_are_removed() {
        let mut client = Lobby::new(false);
        assert!(client.fill_with_bots().is_err());
        let mut host = Lobby::new(true);
        host.claim(0, 7).unwrap();
        host.fill_with_bots().unwrap();
        assert!(host.remove_bot(0).is_err());
        host.remove_bot(1).unwrap();
        assert_eq!(host.seats[1].kind, SeatKind::Empty);
    }

    #[test]
    fn the_lobby_frame_round_trips() {
        let mut host = Lobby::new(true);
        host.claim(3, 42).unwrap();
        host.fill_with_bots().unwrap();
        let mut client = Lobby::new(false);
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.seats, host.seats);
    }

    #[test]
    fn start_needs_a_seat() {
        let mut host = Lobby::new(true);
        assert!(host.start().is_err());
        host.fill_with_bots().unwrap();
        host.start().unwrap();
        assert!(host.started);
    }
}
