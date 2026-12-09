use super::seam::{PlayerId, Seat, SeatKind, MAX_SEATS};

#[derive(bevy::prelude::Resource, Clone, Debug)]
pub struct Lobby {
    pub seats: [Seat; MAX_SEATS],
    pub local: u32,
    pub local_seat: Option<PlayerId>,
    pub started: bool,
    pub world_ready: bool,
    pub mode: u8,
}

impl Lobby {
    pub fn new(local: u32) -> Self {
        Self { seats: [Seat::EMPTY; MAX_SEATS], local, local_seat: None, started: false, world_ready: false, mode: 0 }
    }

    pub fn owner(&self) -> Option<u32> {
        self.seats.iter().find(|s| s.kind == SeatKind::Human).map(|s| s.peer)
    }

    pub fn is_host(&self) -> bool {
        self.owner() == Some(self.local)
    }

    pub fn seated(&self) -> bool {
        self.human_seat_of(self.local).is_some()
    }

    pub fn mark_world_ready(&mut self) {
        self.world_ready = true;
    }

    pub fn claim(&mut self, seat: PlayerId, peer: u32) -> Result<(), &'static str> {
        let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
        if slot.kind != SeatKind::Empty {
            return Err("seat is taken");
        }
        *slot = Seat { kind: SeatKind::Human, peer };
        Ok(())
    }

    pub fn set_mode(&mut self, mode: u8) -> Result<(), &'static str> {
        self.require_seated()?;
        self.mode = mode;
        Ok(())
    }

    pub fn fill_with_bots(&mut self) -> Result<usize, &'static str> {
        self.require_seated()?;
        let mut filled = 0;
        for slot in self.seats.iter_mut().filter(|s| s.kind == SeatKind::Empty) {
            *slot = Seat { kind: SeatKind::Bot, peer: 0 };
            filled += 1;
        }
        Ok(filled)
    }

    pub fn remove_seat(&mut self, seat: PlayerId) -> Result<(), &'static str> {
        self.require_seated()?;
        let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
        if slot.kind == SeatKind::Empty {
            return Err("seat is already empty");
        }
        *slot = Seat::EMPTY;
        Ok(())
    }

    pub fn start(&mut self) -> Result<(), &'static str> {
        self.require_seated()?;
        if !self.world_ready {
            return Err("the world is not ready");
        }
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


    fn require_seated(&self) -> Result<(), &'static str> {
        if self.seated() { Ok(()) } else { Err("claim a seat first") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_turns_empty_seats_into_bots_and_keeps_humans() {
        let mut lobby = Lobby::new(7);
        lobby.claim(0, 7).unwrap();
        lobby.fill_with_bots().unwrap();
        assert_eq!(lobby.seats[0].kind, SeatKind::Human);
        assert_eq!(lobby.bot_seats().len(), MAX_SEATS - 1);
    }

    #[test]
    fn any_seated_player_fills_changes_the_mode_and_removes_a_seat() {
        let mut lobby = Lobby::new(7);
        lobby.claim(2, 7).unwrap();
        lobby.fill_with_bots().unwrap();
        lobby.set_mode(2).unwrap();
        assert_eq!(lobby.mode, 2);
        lobby.remove_seat(3).unwrap();
        assert_eq!(lobby.seats[3].kind, SeatKind::Empty);
        assert!(lobby.remove_seat(3).is_err());
        lobby.remove_seat(2).unwrap();
        assert_eq!(lobby.seats[2].kind, SeatKind::Empty);
    }

    #[test]
    fn an_unseated_player_cannot_change_the_lobby() {
        let mut lobby = Lobby::new(9);
        lobby.claim(0, 7).unwrap();
        assert!(lobby.fill_with_bots().is_err());
        assert!(lobby.set_mode(1).is_err());
        assert!(lobby.remove_seat(0).is_err());
        assert!(lobby.start().is_err());
    }

    #[test]
    fn the_first_seated_player_is_the_host_and_no_refusal_mentions_a_host() {
        let mut lobby = Lobby::new(7);
        lobby.claim(2, 7).unwrap();
        assert!(lobby.is_host());
        lobby.claim(0, 9).unwrap();
        assert_eq!(lobby.owner(), Some(9));
        assert!(!lobby.is_host());
        let refusal = Lobby::new(3).fill_with_bots().unwrap_err();
        assert!(!refusal.contains("host"));
    }

    #[test]
    fn start_needs_a_ready_world_and_a_seat() {
        let mut lobby = Lobby::new(7);
        lobby.claim(0, 7).unwrap();
        assert!(lobby.start().is_err());
        lobby.mark_world_ready();
        lobby.start().unwrap();
        assert!(lobby.started);
    }

    #[test]
    fn the_lobby_frame_round_trips() {
        let mut host = Lobby::new(42);
        host.claim(3, 42).unwrap();
        host.fill_with_bots().unwrap();
        let mut client = Lobby::new(5);
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.seats, host.seats);
    }
}
