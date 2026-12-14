use bevy::prelude::{Local, Res, ResMut, Time};

use super::lobby::Lobby;
use super::seam::PlayerId;
use crate::games::moba::draft_random::{RandomDraft, RD_STAGE_TICKS, START_TICKS};
use crate::games::moba::draft_single::{SingleDraft, SD_WINDOW_TICKS};

pub const DRAFT_SEED: u64 = 0x5EED_D12A_F700_0001;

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
    pub fn from_code(code: u8) -> Mode {
        match code {
            1 => Mode::Random,
            2 => Mode::Single,
            3 => Mode::Captains,
            4 => Mode::Vote,
            5 => Mode::Cards,
            _ => Mode::Default,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Mode::Default => 0,
            Mode::Random => 1,
            Mode::Single => 2,
            Mode::Captains => 3,
            Mode::Vote => 4,
            Mode::Cards => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Default => "random pool",
            Mode::Random => "random draft (rd)",
            Mode::Single => "single draft (sd)",
            Mode::Captains => "captains (cm)",
            Mode::Vote => "random vote (rv)",
            Mode::Cards => "captains draft (cd)",
        }
    }

    pub fn needs_picks(self) -> bool {
        matches!(self, Mode::Captains | Mode::Vote | Mode::Cards)
    }
}

use std::collections::BTreeMap;

use crate::engine::draft_data::HEROES;
use crate::games::moba::draft_captains::{captain_seat, Captains};
use crate::games::moba::draft_cd::CardDraft;
use crate::games::moba::draft_vote::Vote;

pub const CAPTAIN_TURN_TICKS: i64 = 30 * 16;
pub const VOTE_TICKS: i64 = 30 * 16;
pub const CARD_TICKS: i64 = 16;
const HALF_SEATS: usize = 5;

pub enum Session {
    Random { draft: RandomDraft, rng: u64, clock: i64 },
    Single { draft: SingleDraft, rng: u64, clock: i64 },
    Captains { draft: Captains, rng: u64, clock: i64, turn_at: i64 },
    Vote { draft: Vote, rng: u64, clock: i64, outcome: Vec<(PlayerId, &'static str)> },
    Cards { draft: CardDraft, rng: u64, clock: i64, next_second: i64 },
}

fn model_seat(seat: PlayerId) -> usize {
    usize::from(seat) + 1
}

fn lobby_seat(seat: usize) -> PlayerId {
    (seat - 1) as PlayerId
}

fn hero_named(hero: &str) -> Option<&'static str> {
    HEROES.iter().copied().find(|&h| h == hero)
}

fn side_present(seats: &[PlayerId]) -> [bool; 2] {
    let mut present = [false; 2];
    for &seat in seats {
        present[usize::from(seat) / HALF_SEATS] = true;
    }
    present
}

fn side_assignments(picks: &[Vec<&'static str>; 2], seats: &[PlayerId]) -> Vec<(PlayerId, &'static str)> {
    let mut out = Vec::new();
    for (side, side_picks) in picks.iter().enumerate() {
        let members = seats.iter().copied().filter(|&seat| usize::from(seat) / HALF_SEATS == side);
        out.extend(members.zip(side_picks.iter().copied()));
    }
    out
}

impl Session {
    pub fn start(mode: Mode, seats: &[PlayerId], seed: u64) -> Option<Session> {
        let mut rng = seed.max(1);
        let model_seats: Vec<usize> = seats.iter().map(|&seat| model_seat(seat)).collect();
        Some(match mode {
            Mode::Default => return None,
            Mode::Random => Session::Random { draft: RandomDraft::setup(&mut rng), rng, clock: 0 },
            Mode::Single => Session::Single { draft: SingleDraft::setup(&model_seats, &mut rng), rng, clock: 0 },
            Mode::Captains => Session::Captains { draft: Captains::setup(&mut rng), rng, clock: 0, turn_at: 0 },
            Mode::Vote => Session::Vote {
                draft: Vote { picked: BTreeMap::new(), used: Vec::new(), closed: false },
                rng,
                clock: 0,
                outcome: Vec::new(),
            },
            Mode::Cards => {
                let mut draft = CardDraft::setup(false, &HEROES, &mut rng).ok()?;
                draft.open(side_present(seats), &mut rng);
                Session::Cards { draft, rng, clock: 0, next_second: CARD_TICKS }
            }
        })
    }

    pub fn finished(&self) -> bool {
        match self {
            Session::Random { draft, .. } => draft.finished,
            Session::Single { draft, .. } => draft.finished,
            Session::Captains { draft, .. } => draft.done,
            Session::Vote { draft, .. } => draft.closed,
            Session::Cards { draft, .. } => draft.done,
        }
    }

    pub fn step(&mut self, clock: i64, seats: &[PlayerId]) {
        let present_seats = |seat: usize| seats.contains(&lobby_seat(seat));
        match self {
            Session::Random { draft, rng, clock: now } => {
                *now = clock;
                draft.tick(clock, rng, &present_seats);
            }
            Session::Single { draft, clock: now, .. } => {
                *now = clock;
                draft.tick(clock);
            }
            Session::Captains { draft, rng, clock: now, turn_at } => {
                *now = clock;
                if !draft.done && clock - *turn_at >= CAPTAIN_TURN_TICKS {
                    draft.auto_turn(&HEROES, rng);
                    *turn_at = clock;
                }
            }
            Session::Vote { draft, rng, clock: now, outcome } => {
                *now = clock;
                if !draft.closed && clock >= VOTE_TICKS {
                    let seated: Vec<usize> = seats.iter().map(|&seat| model_seat(seat)).collect();
                    let mut settle = *rng;
                    outcome.extend(draft.finish(&seated, &HEROES, &mut settle).into_iter().map(|(seat, hero)| (lobby_seat(seat), hero)));
                    draft.closed = true;
                }
            }
            Session::Cards { draft, rng, clock: now, next_second } => {
                *now = clock;
                while !draft.done && clock >= *next_second {
                    draft.second(side_present(seats), rng);
                    *next_second += CARD_TICKS;
                }
            }
        }
    }

    pub fn turn(&self) -> Option<PlayerId> {
        match self {
            Session::Random { draft, .. } => draft.pickers.first().map(|&seat| lobby_seat(seat)),
            Session::Captains { draft, .. } => draft.current().map(|(_, side)| lobby_seat(captain_seat(side))),
            Session::Cards { draft, .. } if !draft.done && draft.left > 0 => Some(lobby_seat(captain_seat(draft.side))),
            _ => None,
        }
    }

    pub fn offers(&self, seat: PlayerId) -> Vec<&'static str> {
        match self {
            Session::Single { draft, .. } => draft.offers.get(&model_seat(seat)).cloned().unwrap_or_default(),
            Session::Captains { draft, .. } => HEROES.iter().copied().filter(|h| !draft.taken.contains(h)).collect(),
            Session::Vote { draft, .. } => HEROES.iter().copied().filter(|h| !draft.used.contains(h)).collect(),
            Session::Cards { draft, .. } => draft.cards.iter().copied().filter(|h| !draft.taken.contains(h)).collect(),
            Session::Random { draft, .. } => HEROES.iter().copied().filter(|h| !draft.taken.contains_key(h)).collect(),
        }
    }

    pub fn press(&mut self, seat: PlayerId, hero: &str, seats: &[PlayerId]) -> Result<(), &'static str> {
        let hero = hero_named(hero).ok_or("unknown hero")?;
        let m = model_seat(seat);
        match self {
            Session::Random { draft, .. } => draft.press(m, hero).map(|_| ()),
            Session::Single { draft, .. } => draft.press(m, hero).map(|_| ()),
            Session::Captains { draft, clock, turn_at, .. } => {
                draft.press(m, hero, &HEROES)?;
                *turn_at = *clock;
                Ok(())
            }
            Session::Vote { draft, .. } => {
                let seated: Vec<usize> = seats.iter().map(|&s| model_seat(s)).collect();
                draft.press(m, hero, &HEROES, &seated)
            }
            Session::Cards { draft, .. } => draft.press(m, hero),
        }
    }

    pub fn assignments(&self, seats: &[PlayerId]) -> Vec<(PlayerId, &'static str)> {
        match self {
            Session::Random { draft, .. } => draft.picked.iter().map(|(&seat, &hero)| (lobby_seat(seat), hero)).collect(),
            Session::Single { draft, .. } => draft.picked.iter().map(|(&seat, &hero)| (lobby_seat(seat), hero)).collect(),
            Session::Captains { draft, .. } => side_assignments(&draft.picks, seats),
            Session::Vote { outcome, .. } => outcome.clone(),
            Session::Cards { draft, .. } => side_assignments(&draft.picks, seats),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_codes_round_trip_and_unknown_codes_fall_back_to_the_default_pool() {
        for mode in [Mode::Default, Mode::Random, Mode::Single, Mode::Captains, Mode::Vote, Mode::Cards] {
            assert_eq!(Mode::from_code(mode.code()), mode);
        }
        assert_eq!(Mode::from_code(99), Mode::Default);
        assert!(Mode::Captains.needs_picks() && Mode::Vote.needs_picks() && Mode::Cards.needs_picks());
        assert!(!Mode::Random.needs_picks() && !Mode::Single.needs_picks());
    }

    fn distinct(heroes: &[(PlayerId, &'static str)]) -> bool {
        let mut names: Vec<&str> = heroes.iter().map(|(_, hero)| *hero).collect();
        names.sort();
        names.dedup();
        names.len() == heroes.len()
    }

    #[test]
    fn a_session_random_draft_settles_on_its_own_stages() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let mut session = Session::start(Mode::Random, &seats, DRAFT_SEED).expect("random draft starts");
        let end = START_TICKS + 6 * RD_STAGE_TICKS;
        for clock in 0..=end {
            session.step(clock, &seats);
            if session.finished() {
                break;
            }
        }
        assert!(session.finished(), "the random draft closes by its last stage");
        assert!(!session.assignments(&seats).is_empty());
        assert!(distinct(&session.assignments(&seats)));
    }

    #[test]
    fn a_session_single_draft_settles_when_its_window_closes_and_gives_every_seat_a_hero() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let mut session = Session::start(Mode::Single, &seats, DRAFT_SEED).expect("single draft starts");
        assert!(!session.offers(0).is_empty(), "each seat is offered heroes");
        session.step(SD_WINDOW_TICKS, &seats);
        assert!(session.finished());
        let assigned = session.assignments(&seats);
        assert_eq!(assigned.len(), seats.len());
        assert!(distinct(&assigned));
    }

    #[test]
    fn a_session_captains_draft_is_played_by_the_captain_on_turn_and_settles() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let mut session = Session::start(Mode::Captains, &seats, DRAFT_SEED).expect("captains draft starts");
        let mut clock = 0;
        for _ in 0..500 {
            if session.finished() {
                break;
            }
            if let Some(captain) = session.turn() {
                let hero = session.offers(captain)[0];
                session.press(captain, hero, &seats).expect("the captain on turn may pick");
            }
            clock += 1;
            session.step(clock, &seats);
        }
        assert!(session.finished(), "the captains draft settles");
        assert!(distinct(&session.assignments(&seats)));
    }

    #[test]
    fn a_session_random_vote_takes_one_pick_per_seat_and_settles_at_its_close() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let mut session = Session::start(Mode::Vote, &seats, DRAFT_SEED).expect("vote starts");
        for &seat in &seats {
            let hero = session.offers(seat)[0];
            session.press(seat, hero, &seats).expect("a seated partner allows the pick");
        }
        assert!(!session.finished());
        session.step(VOTE_TICKS, &seats);
        assert!(session.finished());
        let assigned = session.assignments(&seats);
        assert!(!assigned.is_empty());
        assert!(distinct(&assigned));
    }

    #[test]
    fn a_session_card_draft_settles_through_its_turns_and_gives_distinct_heroes() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let mut session = Session::start(Mode::Cards, &seats, DRAFT_SEED).expect("card draft starts");
        let mut clock = 0;
        for _ in 0..2000 {
            if session.finished() {
                break;
            }
            if let Some(captain) = session.turn() {
                let hero = session.offers(captain)[0];
                session.press(captain, hero, &seats).expect("the captain on turn may pick");
            }
            clock += CARD_TICKS;
            session.step(clock, &seats);
        }
        assert!(session.finished(), "the card draft settles");
        assert!(distinct(&session.assignments(&seats)));
    }

    #[test]
    fn a_pick_for_a_hero_outside_the_pool_is_refused() {
        let seats: Vec<PlayerId> = (0..10).collect();
        let mut session = Session::start(Mode::Random, &seats, DRAFT_SEED).expect("random draft starts");
        assert_eq!(session.press(0, "not-a-hero", &seats), Err("unknown hero"));
    }
}

pub fn drive_draft(time: Res<Time>, mut lobby: ResMut<Lobby>, mut accum: Local<f32>) {
    if !lobby.drafting {
        *accum = 0.0;
        return;
    }
    *accum += time.delta_secs();
    while *accum >= 1.0 / 16.0 && lobby.drafting {
        *accum -= 1.0 / 16.0;
        lobby.draft_clock += 1;
        let clock = lobby.draft_clock;
        lobby.advance_draft(clock);
    }
}
