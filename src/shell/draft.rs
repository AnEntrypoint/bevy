use bevy::prelude::{Local, MessageWriter, Res, ResMut, Time};

use super::lobby::{hero_index, Lobby, Reader};
use super::plugin::GameOut;
use super::seam::{OutEvent, PlayerId, Seat, SeatKind, MAX_SEATS};
use crate::games::moba::draft_flow::{self, Audience, Event, Flow, Options, Phase};
use crate::games::moba::rules::Pack;
use crate::games::moba::{modes, scoreboard, seat_colours, ui_fill};

const TICK_SECONDS: f32 = 1.0 / 16.0;
const FRESH_DRAFT_TICKS: u32 = 3 * 16;
pub const TEAM_SEATS: usize = MAX_SEATS / 2;
const PRESS_TAG: u8 = 0;
const HELD_TAG: u8 = 1;
const EXCHANGE_TAG: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Default,
    Random,
    Single,
    Captains,
    Vote,
    Cards,
}

impl Mode {
    pub const ALL: [Mode; 6] = [Mode::Default, Mode::Random, Mode::Single, Mode::Captains, Mode::Vote, Mode::Cards];

    pub fn from_code(code: u8) -> Mode {
        Mode::ALL.get(usize::from(code)).copied().unwrap_or(Mode::Default)
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn game_mode(self) -> Option<&'static str> {
        match self {
            Mode::Default => None,
            Mode::Random => Some("rd"),
            Mode::Single => Some("sd"),
            Mode::Captains => Some("cm"),
            Mode::Vote => Some("rv"),
            Mode::Cards => Some("cd"),
        }
    }

    pub fn of_codes(codes: &[&str]) -> Mode {
        Mode::ALL.into_iter().find(|mode| mode.game_mode().is_some_and(|code| codes.contains(&code))).unwrap_or(Mode::Default)
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Default => "random pool",
            Mode::Random => "random draft (rd)",
            Mode::Single => "single draft (sd)",
            Mode::Captains => "captains (cm)",
            Mode::Vote => "reverse (rv)",
            Mode::Cards => "captains draft (cd)",
        }
    }
}

pub fn hero_title(pack: Pack, kind: &str) -> String {
    ui_fill::hero_name(pack, kind)
}

fn moba_title(kind: &str) -> String {
    hero_title(Pack::Moba, kind)
}

fn bota_title(kind: &str) -> String {
    hero_title(Pack::Bota, kind)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Press(u8),
    Held(Seat),
    Exchange(PlayerId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub clock: u32,
    pub seat: PlayerId,
    pub step: Step,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub pack: Pack,
    pub seed: u64,
    pub codes: Vec<&'static str>,
    pub seats: [Seat; MAX_SEATS],
    pub clock: u32,
    pub log: Vec<Entry>,
}

impl Script {
    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.seed.to_le_bytes());
        for &seat in &self.seats {
            put_seat(out, seat);
        }
        out.extend_from_slice(&self.clock.to_le_bytes());
        out.extend_from_slice(&(self.log.len() as u32).to_le_bytes());
        for entry in &self.log {
            out.extend_from_slice(&entry.clock.to_le_bytes());
            out.push(entry.seat);
            match entry.step {
                Step::Press(hero) => out.extend_from_slice(&[PRESS_TAG, hero]),
                Step::Held(held) => {
                    out.push(HELD_TAG);
                    put_seat(out, held);
                }
                Step::Exchange(other) => out.extend_from_slice(&[EXCHANGE_TAG, other]),
            }
        }
    }

    pub(super) fn decode(reader: &mut Reader<'_>, pack: Pack, codes: &[&'static str]) -> Result<Script, &'static str> {
        let seed = u64::from_le_bytes(reader.array()?);
        let mut seats = [Seat::EMPTY; MAX_SEATS];
        for slot in &mut seats {
            *slot = reader.seat()?;
        }
        let clock = reader.u32()?;
        let entries = reader.u32()?;
        let mut log = Vec::new();
        for _ in 0..entries {
            let (at, seat) = (reader.u32()?, reader.u8()?);
            let step = match reader.u8()? {
                PRESS_TAG => Step::Press(reader.u8()?),
                HELD_TAG => Step::Held(reader.seat()?),
                EXCHANGE_TAG => Step::Exchange(reader.u8()?),
                _ => return Err("unknown draft step"),
            };
            log.push(Entry { clock: at, seat, step });
        }
        Ok(Script { pack, seed, codes: codes.to_vec(), seats, clock, log })
    }
}

pub(super) fn put_seat(out: &mut Vec<u8>, seat: Seat) {
    out.push(match seat.kind {
        SeatKind::Empty => 0,
        SeatKind::Human => 1,
        SeatKind::Bot => 2,
    });
    out.extend_from_slice(&seat.peer.to_le_bytes());
}

pub struct Session {
    script: Script,
    seats: [Seat; MAX_SEATS],
    flow: Flow,
    caught_up_late: bool,
}

pub fn team_seats(team: u8) -> Vec<PlayerId> {
    (0..MAX_SEATS as PlayerId).filter(|&seat| modes::side_of_player(seat) == Some(team)).collect()
}

pub fn place_in_team(seat: PlayerId) -> Option<(u8, usize)> {
    let team = modes::side_of_player(seat)?;
    team_seats(team).iter().position(|&held| held == seat).map(|at| (team, at + 1))
}

pub fn flow_seat(seat: PlayerId) -> usize {
    place_in_team(seat).map_or(0, |(team, place)| usize::from(team) * TEAM_SEATS + place)
}

fn lobby_seat(flow_seat: usize) -> Option<PlayerId> {
    let at = flow_seat.checked_sub(1)?;
    team_seats(u8::try_from(at / TEAM_SEATS).ok()?).get(at % TEAM_SEATS).copied()
}

fn flow_held(seat: PlayerId, held: Seat) -> draft_flow::Seat {
    draft_flow::Seat {
        owner: (held.kind != SeatKind::Empty).then_some(held.peer),
        bot: held.kind == SeatKind::Bot,
        name: seat_colours::name_of(seat),
    }
}

impl Session {
    pub fn begin(pack: Pack, codes: &[&'static str], seats: &[Seat; MAX_SEATS], seed: u64) -> Option<Session> {
        let mode = draft_flow::Mode::from_codes(codes)?;
        let options = Options { extended: codes.contains(&"x"), duplicates: codes.contains(&"du") || codes.contains(&"sh") };
        let held = (1..=MAX_SEATS).filter_map(lobby_seat).map(|seat| flow_held(seat, seats[usize::from(seat)])).collect();
        let title_of: fn(&str) -> String = match pack {
            Pack::Moba => moba_title,
            Pack::Bota => bota_title,
        };
        Some(Session {
            script: Script { pack, seed, codes: codes.to_vec(), seats: *seats, clock: 0, log: Vec::new() },
            seats: *seats,
            flow: Flow::begin_with(pack.roster(), mode, options, held, seed, title_of),
            caught_up_late: false,
        })
    }

    pub fn follow(current: Option<Session>, script: &Script) -> Result<Session, &'static str> {
        let mut session = match current.filter(|session| session.leads_to(script)) {
            Some(session) => session,
            None => {
                let mut fresh = Session::begin(script.pack, &script.codes, &script.seats, script.seed).ok_or("the draft names no draft mode")?;
                fresh.caught_up_late = script.clock > FRESH_DRAFT_TICKS;
                fresh
            }
        };
        for entry in &script.log[session.script.log.len()..] {
            session.advance_to(entry.clock)?;
            session.enter(entry.seat, entry.step)?;
        }
        session.advance_to(script.clock)?;
        Ok(session)
    }

    fn leads_to(&self, script: &Script) -> bool {
        let own = &self.script;
        own.pack == script.pack
            && own.seed == script.seed
            && own.codes == script.codes
            && own.seats == script.seats
            && own.clock <= script.clock
            && script.log.starts_with(&own.log)
            && script.log.get(own.log.len()).is_none_or(|next| next.clock >= own.clock)
    }

    fn advance_to(&mut self, clock: u32) -> Result<(), &'static str> {
        if clock < self.script.clock {
            return Err("the draft steps are out of order");
        }
        while self.script.clock < clock {
            if self.flow.repick_closed() {
                return Err("the draft clock runs past its end");
            }
            self.tick();
        }
        Ok(())
    }

    pub fn tick(&mut self) {
        if !self.flow.repick_closed() {
            self.flow.tick();
            self.script.clock += 1;
        }
    }

    pub fn enter(&mut self, seat: PlayerId, step: Step) -> Result<(), &'static str> {
        let held = *self.seats.get(usize::from(seat)).ok_or("no such seat")?;
        match step {
            Step::Press(hero) => {
                let name = *self.script.pack.roster().heroes.get(usize::from(hero)).ok_or("unknown-hero")?;
                self.flow.press(held.peer, flow_seat(seat), name)?;
            }
            Step::Held(next) => {
                self.seats[usize::from(seat)] = next;
                self.flow.set_seat(flow_seat(seat), flow_held(seat, next));
            }
            Step::Exchange(other) => {
                if usize::from(other) >= MAX_SEATS {
                    return Err("no such seat");
                }
                self.seats.swap(usize::from(seat), usize::from(other));
                self.flow.exchange(flow_seat(seat), flow_seat(other));
            }
        }
        self.script.log.push(Entry { clock: self.script.clock, seat, step });
        Ok(())
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    pub fn phase(&self) -> Phase {
        self.flow.phase()
    }

    pub fn finished(&self) -> bool {
        self.flow.finished()
    }

    pub fn repick_closed(&self) -> bool {
        self.flow.repick_closed()
    }

    pub fn turn(&self) -> Option<PlayerId> {
        self.flow.turn().and_then(lobby_seat)
    }

    pub fn offers(&self, seat: PlayerId) -> Vec<u8> {
        self.flow.offers(flow_seat(seat)).into_iter().filter_map(|hero| hero_index(self.script.pack, hero)).collect()
    }

    pub fn assigned(&self) -> [u8; MAX_SEATS] {
        let mut out = [0; MAX_SEATS];
        for (seat, hero) in self.flow.assignments() {
            if let (Some(seat), Some(index)) = (lobby_seat(seat), hero_index(self.script.pack, hero)) {
                out[usize::from(seat)] = index + 1;
            }
        }
        out
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        let events = self.flow.take_events();
        if std::mem::take(&mut self.caught_up_late) {
            return self.flow.shown().into_iter().map(Event::Panel).collect();
        }
        events
    }

    pub fn close(mut self) -> Vec<Event> {
        self.flow.close();
        self.flow.take_events().into_iter().filter(|event| matches!(event, Event::ClosePanel(_))).collect()
    }
}

pub fn reaches(event: &Event, seat: Option<PlayerId>) -> bool {
    match event {
        Event::Message { to: Audience::Everyone, .. } | Event::ClosePanel(_) => true,
        Event::Message { to: Audience::Seat(to), .. } | Event::Sound { seat: to, .. } => seat.map(flow_seat) == Some(*to),
        Event::Message { to: Audience::Side(side), .. } => seat.and_then(modes::side_of_player).map(usize::from) == Some(*side),
        Event::Panel(panel) => panel.seat.is_none_or(|to| seat.map(flow_seat) == Some(to)),
    }
}

fn shown_event(event: Event) -> OutEvent {
    let panel_event = |name: &str, text: String| OutEvent::Event { name: name.to_owned(), player: None, x: 0, y: 0, text };
    match event {
        Event::Message { text, seconds, .. } => OutEvent::Message { to: None, text, seconds: seconds as f64 },
        Event::Sound { name, .. } => OutEvent::Sound { to: None, name: name.to_owned(), at: None },
        Event::ClosePanel(id) => panel_event(scoreboard::PANEL_CLOSED_EVENT, id.to_owned()),
        Event::Panel(panel) => {
            let shown = scoreboard::Panel {
                id: panel.id.to_owned(),
                title: panel.title,
                text: panel.text,
                columns: panel.columns.into_iter().map(str::to_owned).collect(),
                rows: panel.rows,
            };
            panel_event(scoreboard::PANEL_EVENT, shown.encode())
        }
    }
}

pub fn drive_draft(time: Res<Time>, mut lobby: ResMut<Lobby>, mut accum: Local<f32>, mut out: MessageWriter<GameOut>) {
    *accum += time.delta_secs();
    while *accum >= TICK_SECONDS {
        *accum -= TICK_SECONDS;
        lobby.tick();
    }
    let events = lobby.take_events();
    if !events.is_empty() {
        out.write_batch(events.into_iter().map(|event| GameOut(shown_event(event))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::units::fixture;
    use jayzee_engine::bots::BotWorld;

    const SEED: u64 = 0x5EED;
    const LONGEST_DRAFT_TICKS: usize = 40 * 60 * 16;

    fn seated() -> [Seat; MAX_SEATS] {
        std::array::from_fn(|seat| Seat { kind: SeatKind::Human, peer: 100 + seat as u32 })
    }

    fn session(code: &'static str) -> Session {
        session_of(Pack::Moba, code)
    }

    fn session_of(pack: Pack, code: &'static str) -> Session {
        Session::begin(pack, &[code], &seated(), SEED).expect("a draft mode")
    }

    fn play_a_step(session: &mut Session) {
        for seat in 0..MAX_SEATS as PlayerId {
            let may_press = match session.phase() {
                Phase::Turns => session.turn().is_none_or(|turn| turn == seat),
                Phase::Claim => true,
                _ => false,
            };
            if let Some(&hero) = session.offers(seat).first().filter(|_| may_press) {
                let _ = session.enter(seat, Step::Press(hero));
            }
        }
    }

    fn same_state(a: &Session, b: &Session) -> bool {
        a.script == b.script
            && a.assigned() == b.assigned()
            && a.turn() == b.turn()
            && a.finished() == b.finished()
            && a.flow.shown() == b.flow.shown()
            && (0..MAX_SEATS as PlayerId).all(|seat| a.offers(seat) == b.offers(seat))
    }

    #[test]
    fn mode_codes_round_trip_and_unknown_codes_fall_back_to_the_default_pool() {
        for mode in Mode::ALL {
            assert_eq!(Mode::from_code(mode.code()), mode);
            assert_eq!(Mode::of_codes(&mode.game_mode().into_iter().collect::<Vec<_>>()), mode);
        }
        assert_eq!(Mode::from_code(99), Mode::Default);
        assert_eq!(Mode::of_codes(&["em", "cd", "x"]), Mode::Cards);
    }

    #[test]
    fn every_draft_mode_settles_and_gives_each_seat_its_own_hero() {
        for (pack, code) in [Pack::Moba, Pack::Bota].into_iter().flat_map(|pack| ["rd", "sd", "cm", "rv", "cd"].map(|code| (pack, code))) {
            let mut session = session_of(pack, code);
            for _ in 0..LONGEST_DRAFT_TICKS {
                if session.finished() {
                    break;
                }
                session.tick();
                play_a_step(&mut session);
            }
            assert!(session.finished(), "{pack:?} {code} settles");
            let mut heroes = session.assigned().to_vec();
            assert!(heroes.iter().all(|&hero| hero != 0 && usize::from(hero) <= pack.roster().heroes.len()), "{pack:?} {code} fills every seat from its own list");
            heroes.sort_unstable();
            heroes.dedup();
            assert_eq!(heroes.len(), MAX_SEATS, "{pack:?} {code} repeats no hero");
        }
    }

    #[test]
    fn a_follower_and_a_late_joiner_reach_the_hosts_draft_state() {
        for code in ["rd", "sd", "cm", "rv", "cd"] {
            let mut host = session(code);
            let mut follower = None;
            for tick in 0..LONGEST_DRAFT_TICKS {
                if host.repick_closed() {
                    break;
                }
                host.tick();
                if tick % 7 == 0 {
                    play_a_step(&mut host);
                }
                if tick == 40 {
                    host.enter(3, Step::Held(Seat::EMPTY)).expect("a seat may empty");
                    host.enter(1, Step::Exchange(2)).expect("two seats may trade places");
                }
                if tick % 10 == 0 {
                    let next = Session::follow(follower.take(), host.script()).expect("the log replays");
                    assert!(same_state(&next, &host), "{code} at tick {tick}");
                    follower = Some(next);
                }
            }
            assert!(host.finished(), "{code} settles");
            let late = Session::follow(None, host.script()).expect("the whole log replays");
            assert!(same_state(&late, &host), "{code} for a late joiner");
        }
    }

    #[test]
    fn a_late_joiner_sees_the_panels_and_none_of_the_old_messages() {
        let mut host = session("cm");
        for _ in 0..30 * 16 {
            host.tick();
        }
        let mut late = Session::follow(None, host.script()).expect("the log replays");
        let events = late.take_events();
        assert!(!events.is_empty() && events.iter().all(|event| matches!(event, Event::Panel(_))));
        host.tick();
        let mut next = Session::follow(Some(late), host.script()).expect("one more tick");
        assert!(next.take_events().len() <= 1);
        assert!(next.close().iter().all(|event| matches!(event, Event::ClosePanel(_))));
    }

    #[test]
    fn flow_seats_number_the_maps_first_team_and_then_the_second() {
        let world = fixture::loaded();
        for seat in 0..MAX_SEATS as PlayerId {
            let at = flow_seat(seat);
            assert_eq!(lobby_seat(at), Some(seat));
            assert_eq!(usize::from(world.team(seat)), (at - 1) / TEAM_SEATS, "seat {seat}");
        }
        assert_eq!((flow_seat(MAX_SEATS as PlayerId), lobby_seat(0), lobby_seat(MAX_SEATS + 1)), (0, None, None));
    }

    #[test]
    fn a_captains_picks_all_land_on_that_captains_match_team() {
        let world = fixture::loaded();
        for code in ["cm", "cd"] {
            let mut session = session(code);
            let mut pressed = Vec::new();
            for _ in 0..LONGEST_DRAFT_TICKS {
                if session.finished() {
                    break;
                }
                session.tick();
                if let Some(captain) = session.turn() {
                    let hero = session.offers(captain)[0];
                    session.enter(captain, Step::Press(hero)).expect("the captain on turn may press");
                    pressed.push((captain, hero));
                }
            }
            let assigned = session.assigned();
            for (seat, &hero) in assigned.iter().enumerate() {
                let captain = pressed.iter().find(|(_, chosen)| chosen + 1 == hero).map(|&(captain, _)| captain).expect("a captain chose every hero");
                assert_eq!(world.team(captain), world.team(seat as PlayerId), "{code}: seat {seat} and captain {captain}");
            }
        }
    }

    #[test]
    fn a_draft_script_survives_the_wire() {
        let mut host = session("sd");
        host.tick();
        let hero = host.offers(4)[0];
        host.enter(4, Step::Press(hero)).expect("an offered hero");
        host.enter(5, Step::Held(Seat::EMPTY)).expect("a seat may empty");
        host.enter(0, Step::Exchange(9)).expect("two seats may trade places");
        let mut bytes = Vec::new();
        host.script().encode(&mut bytes);
        let mut reader = Reader::new(&bytes);
        assert_eq!(Script::decode(&mut reader, Pack::Moba, &["sd"]).as_ref(), Ok(host.script()));
        assert!(Script::decode(&mut Reader::new(&bytes[..bytes.len() - 1]), Pack::Moba, &["sd"]).is_err());
    }

    #[test]
    fn a_log_that_runs_backwards_or_past_the_end_is_refused() {
        let host = session("sd");
        let mut backwards = host.script().clone();
        backwards.clock = 5;
        backwards.log = vec![Entry { clock: 4, seat: 0, step: Step::Held(Seat::EMPTY) }, Entry { clock: 3, seat: 0, step: Step::Held(Seat::EMPTY) }];
        assert!(Session::follow(None, &backwards).is_err());
        let endless = Script { clock: u32::MAX, ..host.script().clone() };
        assert!(Session::follow(None, &endless).is_err());
    }

    #[test]
    fn a_bota_draft_takes_no_index_of_a_moba_hero_and_never_goes_on_as_a_moba_draft() {
        let mut host = session_of(Pack::Bota, "sd");
        assert_eq!(host.enter(0, Step::Press(24)), Err("unknown-hero"));
        host.tick();
        let moba = Script { pack: Pack::Moba, ..host.script().clone() };
        let bota_offers: Vec<Vec<u8>> = (0..MAX_SEATS as PlayerId).map(|seat| host.offers(seat)).collect();
        assert!(bota_offers.iter().flatten().all(|&hero| hero < 24));
        let other = Session::follow(Some(host), &moba).expect("the same steps replay for the other game");
        let fresh = Session::follow(None, &moba).expect("the same steps replay from the start");
        assert!(same_state(&other, &fresh), "nothing of the bota draft is kept");
    }

    #[test]
    fn a_hero_outside_the_list_and_a_seat_outside_the_lobby_are_refused() {
        let mut host = session("sd");
        assert_eq!(host.enter(0, Step::Press(u8::MAX)), Err("unknown-hero"));
        assert_eq!(host.enter(MAX_SEATS as PlayerId, Step::Held(Seat::EMPTY)), Err("no such seat"));
        assert!(host.script().log.is_empty());
    }

    #[test]
    fn events_reach_only_the_seats_they_name() {
        let to = |to: Audience| Event::Message { to, text: String::new(), seconds: 1 };
        assert!(reaches(&to(Audience::Everyone), None));
        assert!(reaches(&to(Audience::Seat(3)), Some(4)) && !reaches(&to(Audience::Seat(3)), Some(2)));
        assert!(reaches(&to(Audience::Side(1)), Some(5)) && !reaches(&to(Audience::Side(1)), Some(4)));
        assert!(!reaches(&Event::Sound { name: "ui_error", seat: 1 }, None));
    }
}
