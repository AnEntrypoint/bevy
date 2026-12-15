use super::draft::{Mode, Session, DRAFT_SEED};
use super::seam::{PlayerId, Seat, SeatKind, MAX_SEATS};
use jayzee_engine::draft_data::HEROES;

pub const OFFERS: usize = 3;
pub const CHAT_PHRASES: [&str; 4] = ["gg", "hi", "wait", "nice"];
pub const FRAME_LEN: usize = 1 + MAX_SEATS * 5 + 3 + MAX_SEATS + MAX_SEATS * OFFERS + 1 + 3;
const NO_TURN: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Claim(PlayerId),
    Mode(u8),
    FillBots,
    Remove(PlayerId),
    Start,
    Pick(u8),
    Chat(u8),
}

impl Action {
    pub fn encode(&self) -> Vec<u8> {
        match *self {
            Action::Claim(s) => vec![0, s],
            Action::Mode(m) => vec![1, m],
            Action::FillBots => vec![2],
            Action::Remove(s) => vec![3, s],
            Action::Start => vec![4],
            Action::Pick(h) => vec![5, h],
            Action::Chat(p) => vec![6, p],
        }
    }

    pub fn decode(b: &[u8]) -> Result<Action, &'static str> {
        match b {
            [0, s] => Ok(Action::Claim(*s)),
            [1, m] => Ok(Action::Mode(*m)),
            [2] => Ok(Action::FillBots),
            [3, s] => Ok(Action::Remove(*s)),
            [4] => Ok(Action::Start),
            [5, h] => Ok(Action::Pick(*h)),
            [6, p] => Ok(Action::Chat(*p)),
            [] => Err("empty lobby action"),
            _ => Err("unknown lobby action"),
        }
    }
}

pub fn hero_index(name: &str) -> Option<u8> {
    HEROES.iter().position(|&hero| hero == name).map(|i| i as u8)
}

#[derive(bevy::prelude::Resource)]
pub struct Lobby {
    pub seats: [Seat; MAX_SEATS],
    pub server: bool,
    pub local_seat: Option<PlayerId>,
    pub started: bool,
    pub world_ready: bool,
    pub mode: u8,
    pub outbox: Vec<Action>,
    pub drafting: bool,
    pub draft_clock: i64,
    pub turn: Option<PlayerId>,
    pub assigned: [u8; MAX_SEATS],
    pub offers: [[u8; OFFERS]; MAX_SEATS],
    pub chat_seq: u8,
    pub chat_from: u8,
    pub chat_phrase: u8,
    pub pending_claim: Option<PlayerId>,
    pub host_seen: bool,
    session: Option<Session>,
}

impl Lobby {
    pub fn server() -> Self {
        Self::with_role(true)
    }

    pub fn joiner() -> Self {
        Self::with_role(false)
    }

    fn with_role(server: bool) -> Self {
        Self {
            seats: [Seat::EMPTY; MAX_SEATS],
            server,
            local_seat: None,
            started: false,
            world_ready: false,
            mode: 0,
            outbox: Vec::new(),
            drafting: false,
            draft_clock: 0,
            turn: None,
            assigned: [0; MAX_SEATS],
            offers: [[0; OFFERS]; MAX_SEATS],
            chat_seq: 0,
            chat_from: 0,
            chat_phrase: 0,
            pending_claim: None,
            host_seen: false,
            session: None,
        }
    }

    pub fn is_server(&self) -> bool {
        self.server
    }

    pub fn mark_world_ready(&mut self) {
        self.world_ready = true;
    }

    pub fn act(&mut self, from: u32, action: Action) -> Result<(), &'static str> {
        if self.server {
            return self.apply(from, action);
        }
        if let Action::Claim(seat) = action {
            self.pending_claim = Some(seat);
            if self.host_seen {
                self.outbox.push(action);
            }
        } else {
            self.outbox.push(action);
        }
        Ok(())
    }

    pub fn resend_claim(&mut self) {
        if self.server || !self.host_seen {
            return;
        }
        if let Some(seat) = self.pending_claim {
            self.outbox.push(Action::Claim(seat));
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
                if let Some(held) = self.human_seat_of(from) {
                    return if held == seat { Ok(()) } else { Err("this player already has a seat") };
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
                if self.drafting {
                    return Err("the draft is running");
                }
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
                if self.drafting {
                    return Err("the draft is running");
                }
                if self.mode == 0 {
                    self.started = true;
                    Ok(())
                } else {
                    self.begin_draft()
                }
            }
            Action::Chat(phrase) => {
                self.require_seated(from)?;
                let seat = self.human_seat_of(from).ok_or("claim a seat first")?;
                if usize::from(phrase) >= CHAT_PHRASES.len() {
                    return Err("no such phrase");
                }
                self.chat_seq = self.chat_seq.wrapping_add(1);
                self.chat_from = seat;
                self.chat_phrase = phrase + 1;
                Ok(())
            }
            Action::Pick(hero) => {
                self.require_seated(from)?;
                let seat = self.human_seat_of(from).ok_or("claim a seat first")?;
                let name = *HEROES.get(usize::from(hero)).ok_or("no such hero")?;
                let seats = self.seated_list();
                let session = self.session.as_mut().ok_or("no draft is running")?;
                session.press(seat, name, &seats)?;
                self.refresh_draft();
                Ok(())
            }
        }
    }

    fn begin_draft(&mut self) -> Result<(), &'static str> {
        let seats = self.seated_list();
        let session = Session::start(Mode::from_code(self.mode), &seats, DRAFT_SEED).ok_or("no draft for this mode")?;
        self.session = Some(session);
        self.drafting = true;
        self.draft_clock = 0;
        self.refresh_draft();
        Ok(())
    }

    fn refresh_draft(&mut self) {
        let seats = self.seated_list();
        let Some(session) = self.session.as_ref() else { return };
        self.assigned = [0; MAX_SEATS];
        for (seat, hero) in session.assignments(&seats) {
            if let Some(index) = hero_index(hero) {
                self.assigned[usize::from(seat)] = index + 1;
            }
        }
        self.offers = [[0; OFFERS]; MAX_SEATS];
        for &seat in &seats {
            for (slot, hero) in session.offers(seat).iter().take(OFFERS).enumerate() {
                if let Some(index) = hero_index(hero) {
                    self.offers[usize::from(seat)][slot] = index + 1;
                }
            }
        }
        self.turn = session.turn();
    }

    pub fn advance_draft(&mut self, clock: i64) {
        if !self.drafting {
            return;
        }
        let seats = self.seated_list();
        let Some(session) = self.session.as_mut() else { return };
        session.step(clock, &seats);
        let done = session.finished();
        self.refresh_draft();
        if done {
            self.drafting = false;
            self.started = true;
        }
    }

    pub fn seated_list(&self) -> Vec<PlayerId> {
        (0..MAX_SEATS).filter(|&i| self.seats[i].kind != SeatKind::Empty).map(|i| i as PlayerId).collect()
    }

    pub fn bot_seats(&self) -> Vec<PlayerId> {
        self.seats.iter().enumerate().filter(|(_, s)| s.kind == SeatKind::Bot).map(|(i, _)| i as PlayerId).collect()
    }

    pub fn human_seat_of(&self, peer: u32) -> Option<PlayerId> {
        self.seats.iter().position(|s| s.kind == SeatKind::Human && s.peer == peer).map(|i| i as PlayerId)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(FRAME_LEN);
        out.push(MAX_SEATS as u8);
        for s in &self.seats {
            out.push(match s.kind { SeatKind::Empty => 0, SeatKind::Human => 1, SeatKind::Bot => 2 });
            out.extend_from_slice(&s.peer.to_le_bytes());
        }
        out.push(self.mode);
        out.push(u8::from(self.started));
        out.push(u8::from(self.drafting));
        out.extend_from_slice(&self.assigned);
        for seat in &self.offers {
            out.extend_from_slice(seat);
        }
        out.push(self.turn.unwrap_or(NO_TURN));
        out.push(self.chat_from);
        out.push(self.chat_phrase);
        out.push(self.chat_seq);
        out
    }

    pub fn adopt(&mut self, body: &[u8]) -> Result<(), &'static str> {
        if body.len() != FRAME_LEN || usize::from(body[0]) != MAX_SEATS {
            return Err("lobby frame has the wrong shape");
        }
        for (i, slot) in self.seats.iter_mut().enumerate() {
            let at = 1 + i * 5;
            let kind = match body[at] { 0 => SeatKind::Empty, 1 => SeatKind::Human, 2 => SeatKind::Bot, _ => return Err("unknown seat kind") };
            let peer = u32::from_le_bytes([body[at + 1], body[at + 2], body[at + 3], body[at + 4]]);
            *slot = Seat { kind, peer };
        }
        self.host_seen = true;
        if let Some(seat) = self.pending_claim {
            if self.seats[usize::from(seat)].kind == SeatKind::Human {
                self.pending_claim = None;
            } else {
                self.outbox.push(Action::Claim(seat));
            }
        }
        let mut at = 1 + MAX_SEATS * 5;
        self.mode = body[at];
        self.started = body[at + 1] != 0;
        self.drafting = body[at + 2] != 0;
        at += 3;
        self.assigned.copy_from_slice(&body[at..at + MAX_SEATS]);
        at += MAX_SEATS;
        for seat in self.offers.iter_mut() {
            seat.copy_from_slice(&body[at..at + OFFERS]);
            at += OFFERS;
        }
        self.turn = match body[at] { NO_TURN => None, seat => Some(seat) };
        self.chat_from = body[at + 1];
        self.chat_phrase = body[at + 2];
        self.chat_seq = body[at + 3];
        Ok(())
    }

    fn require_seated(&self, from: u32) -> Result<(), &'static str> {
        if self.human_seat_of(from).is_some() { Ok(()) } else { Err("claim a seat first") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_joiner_claim_waits_for_the_host_and_clears_only_on_the_ack() {
        let mut joiner = Lobby::joiner();
        joiner.act(0, Action::Claim(1)).unwrap();
        assert!(joiner.take_outbox().is_empty(), "nothing is sent before the host is seen");
        joiner.adopt(&Lobby::server().encode()).unwrap();
        assert_eq!(joiner.take_outbox(), vec![Action::Claim(1)], "the first host state sends the claim");
        joiner.resend_claim();
        assert_eq!(joiner.take_outbox(), vec![Action::Claim(1)], "an unacked claim is sent again");
        joiner.adopt(&server_with_seat(7, 1).encode()).unwrap();
        assert_eq!(joiner.pending_claim, None, "the host showing the seat human is the ack");
        joiner.resend_claim();
        assert!(joiner.take_outbox().is_empty(), "an acked claim is not sent again");
    }

    #[test]
    fn a_repeated_claim_for_the_same_seat_from_the_same_peer_is_accepted() {
        let mut server = server_with_seat(7, 1);
        assert!(server.act(7, Action::Claim(1)).is_ok());
        assert_eq!(server.seats[1].kind, SeatKind::Human);
        assert!(server.act(7, Action::Claim(2)).is_err(), "a second seat for the same player is refused");
    }

    fn server_with_seat(peer: u32, seat: PlayerId) -> Lobby {
        let mut server = Lobby::server();
        server.act(peer, Action::Claim(seat)).unwrap();
        server
    }

    #[test]
    fn a_joiner_relays_its_actions_and_does_not_apply_them() {
        let mut joiner = Lobby::joiner();
        joiner.adopt(&Lobby::server().encode()).unwrap();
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
        joiner.adopt(&Lobby::server().encode()).unwrap();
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
        server.act(9, Action::Mode(0)).unwrap();
        assert_eq!(server.mode, 0);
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
        for action in [Action::Claim(3), Action::Mode(2), Action::FillBots, Action::Remove(5), Action::Start, Action::Pick(7), Action::Chat(1)] {
            assert_eq!(Action::decode(&action.encode()), Ok(action));
        }
        assert!(Action::decode(&[9]).is_err());
        assert!(Action::decode(&[]).is_err());
    }

    #[test]
    fn the_lobby_frame_round_trips_with_the_draft_state() {
        let mut host = server_with_seat(42, 3);
        host.act(42, Action::FillBots).unwrap();
        let mut client = Lobby::joiner();
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.seats, host.seats);
        host.act(42, Action::Mode(2)).unwrap();
        host.mark_world_ready();
        host.act(42, Action::Start).unwrap();
        assert!(host.drafting && !host.started, "a single draft runs before the match");
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.mode, 2);
        assert!(client.drafting);
        assert!(!client.started);
        assert_eq!(client.turn, host.turn);
        assert_eq!(client.offers, host.offers);
    }

    #[test]
    fn a_chat_phrase_reaches_every_page_in_the_lobby_frame() {
        let mut host = server_with_seat(42, 2);
        host.act(42, Action::Chat(1)).unwrap();
        let mut client = Lobby::joiner();
        client.adopt(&host.encode()).unwrap();
        assert_eq!(CHAT_PHRASES[usize::from(client.chat_phrase - 1)], "hi");
        assert_eq!(client.chat_from, 2);
        assert_eq!(client.chat_seq, 1);
        assert!(host.act(42, Action::Chat(9)).is_err(), "an unknown phrase is refused");
        assert!(host.act(7, Action::Chat(0)).is_err(), "an unseated page cannot speak");
    }

    #[test]
    fn a_single_draft_settles_on_its_window_and_each_seat_gets_a_hero() {
        let mut host = server_with_seat(42, 0);
        host.act(42, Action::FillBots).unwrap();
        host.act(42, Action::Mode(2)).unwrap();
        host.mark_world_ready();
        host.act(42, Action::Start).unwrap();
        let first_offer = host.offers[0][0];
        assert_ne!(first_offer, 0, "seat 0 is offered heroes");
        host.act(42, Action::Pick(first_offer - 1)).unwrap();
        host.advance_draft(crate::games::moba::draft_single::SD_WINDOW_TICKS);
        assert!(host.started && !host.drafting);
        let assigned: Vec<u8> = host.assigned.iter().copied().filter(|&a| a != 0).collect();
        assert_eq!(assigned.len(), host.seated_list().len());
        let mut client = Lobby::joiner();
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.assigned, host.assigned);
        assert!(client.started);
    }

    #[test]
    fn a_pick_from_a_seat_that_is_not_on_turn_is_refused_in_the_captains_draft() {
        let mut host = server_with_seat(42, 1);
        host.act(42, Action::FillBots).unwrap();
        host.act(42, Action::Mode(3)).unwrap();
        host.mark_world_ready();
        host.act(42, Action::Start).unwrap();
        assert!(host.drafting);
        let turn = host.turn.expect("the captains draft has a turn");
        let mut other = Lobby::server();
        assert!(other.act(7, Action::Pick(0)).is_err(), "an unseated page cannot pick");
        if turn != host.human_seat_of(42).unwrap() {
            assert!(host.act(42, Action::Pick(host.offers[usize::from(host.human_seat_of(42).unwrap())][0] - 1)).is_err());
        }
    }
}