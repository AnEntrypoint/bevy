use std::collections::BTreeMap;

use jayzee_engine::combat::credit::rand_below;
use jayzee_engine::draft_data::{Roster, MOBA_ROSTER};

use super::draft_captains::{captain_seat, Captains, Kind};
use super::draft_cd::{CardDraft, EXTENDED_BANS, EXTENDED_POOL, EXTENDED_RESERVE, EXTENDED_TURNS, STANDARD_BANS, STANDARD_POOL, STANDARD_RESERVE, STANDARD_TURNS};
use super::draft_random::{RandomDraft, RD_POOL};
use super::draft_single::{SingleDraft, SD_WINDOW_TICKS};
use super::draft_vote::{partner, Vote};
use super::game::Game;
use super::rules::Pack;
use super::{modes, ui_fill};

pub const SEATS: usize = 10;
const HALF: usize = 5;
const TPS: i64 = 16;
const START_S: i64 = 15;
const CAPTAIN_BANK_S: i64 = 110;
const BAN_BASE_S: i64 = 30;
const PICK_BASE_S: i64 = 40;
const CAPTAIN_STEPS: usize = 20;
const VOTE_CLOSE_S: i64 = 57;
const VOTE_WINDOW_S: i64 = 60;
const SINGLE_WINDOW_S: i64 = SD_WINDOW_TICKS / TPS;
const CLAIM_WINDOW_S: i64 = 90;
const CARDS_CLAIM_DELAY_S: i64 = 6;
const CAPTAINS_CLAIM_DELAY_S: i64 = 1;
const REPICK_WINDOW_TICKS: i64 = 20 * TPS;
const MAX_CLOCK_TICKS: i64 = 4 * TPS;
const POOL_COLUMNS: usize = 4;
const BLUE: &str = "|c006699CC";
const SIDES: [&str; 2] = ["The Sentinel", "The Scourge"];
const MAIN_PANEL: &str = "draft";
const POOL_PANEL: &str = "draft_pool";
const CALLS_DURING_A_DRAFT: [&str; 4] = ["pick", "world_ready", "release", "remove"];
const RANDOM_ROUNDS: [(bool, &[usize]); 6] = [(true, &[1]), (false, &[1, 2]), (true, &[2, 3]), (false, &[3, 4]), (true, &[4, 5]), (false, &[5])];

const TEXT_BEGIN: &str = "will now begin the 1-2-2-2-2-1 draft";
const TEXT_CAPTAIN: &str = "has been randomly selected to begin the draft";
const TEXT_BAN_TURN: &str = "Your turn to ban 1 hero";
const TEXT_PICK_ONE: &str = "Your turn to pick 1 hero";
const TEXT_PICK_TWO: &str = "Your turn to pick 2 heroes";
const TEXT_OVER: &str = "The drafting phase is over. The heroes will be available for picking shortly.";
const TEXT_SECONDS: &str = "has 20 seconds to pick a hero";
const TEXT_SELECT: &str = "|c006699CCSelect a hero and accept him with the|r |c00ff0303Select Hero|r |c00ff0303button|r";
const TEXT_CIRCLE: &str = "Three hero choices are now available at your Circle of Power";
const TEXT_REVERSE: &str = "You pick a hero for your opponent.";
const TEXT_WAIT: &str = "Wait";
const TEXT_DONE: &str = "Done";
const TEXT_ACTIVE: &str = "Active";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Captains,
    Cards,
    Random,
    Single,
    Reverse,
}

const MODE_CODES: [(&str, Mode); 5] =
    [("cm", Mode::Captains), ("cd", Mode::Cards), ("rd", Mode::Random), ("sd", Mode::Single), ("rv", Mode::Reverse)];

impl Mode {
    pub fn from_codes(codes: &[&str]) -> Option<Mode> {
        MODE_CODES.iter().find(|(code, _)| codes.contains(code)).map(|&(_, mode)| mode)
    }

    pub fn title(self) -> &'static str {
        match self {
            Mode::Captains => "Captains Mode",
            Mode::Cards => "Captains Draft",
            Mode::Random => "Random Draft",
            Mode::Single => "Single Draft",
            Mode::Reverse => "Reverse",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Wait,
    Turns,
    Claim,
    Done,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    pub owner: Option<u32>,
    pub bot: bool,
    pub name: String,
}

impl Seat {
    fn present(&self) -> bool {
        self.owner.is_some() && !self.bot
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub extended: bool,
    pub duplicates: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audience {
    Everyone,
    Seat(usize),
    Side(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Panel {
    pub id: &'static str,
    pub seat: Option<usize>,
    pub title: String,
    pub text: String,
    pub columns: Vec<&'static str>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Message { to: Audience, text: String, seconds: i64 },
    Panel(Panel),
    ClosePanel(&'static str),
    Sound { name: &'static str, seat: usize },
}

pub fn open_match(g: &mut Game, codes: &[&str], calls: i64, debts: &[(u8, i64)]) -> Result<(), &'static str> {
    let chosen = modes::set_codes(g, codes);
    modes::reseed(g, calls);
    for &(player, gold) in debts {
        if gold > 0 {
            g.cmd_add_gold(player, -gold);
        }
    }
    chosen
}

struct Step {
    hero: Option<&'static str>,
    auto: bool,
}

struct CaptainTurns {
    draft: Captains,
    banks: [i64; 2],
    entered: i64,
    log: Vec<Step>,
}

enum Model {
    Captains(CaptainTurns),
    Cards(CardDraft),
    Random(RandomDraft),
    Single(SingleDraft),
    Reverse(Vote),
}

pub struct Flow {
    roster: &'static Roster,
    mode: Mode,
    options: Options,
    seats: Vec<Seat>,
    title_of: fn(&str) -> String,
    rng: u64,
    clock: i64,
    host_clock: i64,
    finished_at: Option<i64>,
    phase: Phase,
    model: Model,
    heroes: BTreeMap<usize, &'static str>,
    claimed: BTreeMap<&'static str, usize>,
    claim_start: i64,
    sent: BTreeMap<(&'static str, Option<usize>), Panel>,
    events: Vec<Event>,
}

fn side_of(seat: usize) -> usize {
    modes::side_of_seat(seat).map_or(0, usize::from)
}

fn random_index(rng: &mut u64, span: usize) -> usize {
    rand_below(rng, span.max(1) as u32) as usize
}

fn draw_hero(roster: &Roster, rng: &mut u64) -> &'static str {
    let split = roster.sentinel_last;
    let at = if random_index(rng, 2) == 0 { random_index(rng, split) } else { split + random_index(rng, roster.drafted().len() - split) };
    roster.drafted()[at]
}

fn deal(roster: &Roster, rng: &mut u64, want: usize, barred: Option<&str>) -> Vec<&'static str> {
    let want = want.min(roster.drafted().iter().filter(|&&hero| Some(hero) != barred).count());
    let mut cards = Vec::with_capacity(want);
    while cards.len() < want {
        let hero = draw_hero(roster, rng);
        if Some(hero) != barred && !cards.contains(&hero) {
            cards.push(hero);
        }
    }
    cards
}

fn deal_cards(roster: &Roster, rng: &mut u64, extended: bool) -> CardDraft {
    let (turns, ban_turns, size, reserve) = if extended {
        (EXTENDED_TURNS.to_vec(), EXTENDED_BANS, EXTENDED_POOL, EXTENDED_RESERVE)
    } else {
        (STANDARD_TURNS.to_vec(), STANDARD_BANS, STANDARD_POOL, STANDARD_RESERVE)
    };
    CardDraft {
        cards: deal(roster, rng, size, None),
        taken: Vec::new(),
        picks: [Vec::new(), Vec::new()],
        bans: [Vec::new(), Vec::new()],
        turns,
        ban_turns,
        first: 0,
        turn: 0,
        side: 0,
        left: 0,
        reserve: [reserve, reserve],
        done: false,
    }
}

fn deal_offers(roster: &Roster, rng: &mut u64, seated: &[usize], duplicates: bool) -> SingleDraft {
    if !duplicates {
        return SingleDraft::setup(roster, seated, rng);
    }
    let mut draft = SingleDraft::default();
    for j in 1..=HALF {
        for seat in [j, HALF + j] {
            if seated.contains(&seat) {
                draft.offers.append(&mut SingleDraft::setup(roster, &[seat], rng).offers);
            }
        }
    }
    draft
}

fn seconds_left(from: i64, window_s: i64, clock: i64) -> i64 {
    let ticks = from + window_s * TPS - clock;
    (ticks + TPS - 1).div_euclid(TPS).max(0)
}

fn step_phase(step: usize) -> Option<&'static str> {
    match step {
        0 => Some("First ban phase has begun"),
        4 => Some("First pick phase has begun"),
        8 => Some("Second ban phase has begun"),
        12 => Some("Second pick phase has begun"),
        16 => Some("Third ban phase has begun"),
        18 => Some("Third pick phase has begun"),
        _ => None,
    }
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Ban => "ban",
        Kind::Pick => "pick",
    }
}

fn step_side_and_kind(first: usize, step: usize) -> (usize, Kind) {
    let probe = Captains { first, step, picks: [Vec::new(), Vec::new()], bans: [Vec::new(), Vec::new()], taken: Vec::new(), done: false };
    probe.current().map_or((first, Kind::Ban), |(kind, side)| (side, kind))
}

impl CaptainTurns {
    fn base_s(kind: Kind) -> i64 {
        match kind {
            Kind::Ban => BAN_BASE_S,
            Kind::Pick => PICK_BASE_S,
        }
    }

    fn auto(&mut self, roster: &Roster, rng: &mut u64) {
        let before = self.draft.taken.len();
        self.draft.auto_turn(roster.drafted(), rng);
        self.log.push(Step { hero: self.draft.taken.get(before).copied(), auto: true });
    }
}

impl Flow {
    pub fn begin(mode: Mode, options: Options, seats: Vec<Seat>, seed: u64, title_of: fn(&str) -> String) -> Flow {
        Flow::begin_with(&MOBA_ROSTER, mode, options, seats, seed, title_of)
    }

    pub fn begin_with(roster: &'static Roster, mode: Mode, options: Options, seats: Vec<Seat>, seed: u64, title_of: fn(&str) -> String) -> Flow {
        let mut rng = seed.max(1);
        let mut seats = seats;
        seats.resize(SEATS, Seat::default());
        let seated: Vec<usize> = (1..=SEATS).filter(|&i| seats[i - 1].owner.is_some()).collect();
        let model = match mode {
            Mode::Captains => {
                Model::Captains(CaptainTurns { draft: Captains::setup(&mut rng), banks: [CAPTAIN_BANK_S; 2], entered: 0, log: Vec::new() })
            }
            Mode::Cards => Model::Cards(deal_cards(roster, &mut rng, options.extended)),
            Mode::Random => Model::Random(RandomDraft { cards: deal(roster, &mut rng, RD_POOL, roster.barred_from_random()), stage: -1, ..RandomDraft::default() }),
            Mode::Single => Model::Single(deal_offers(roster, &mut rng, &seated, options.duplicates)),
            Mode::Reverse => Model::Reverse(Vote::default()),
        };
        let mut flow = Flow {
            roster,
            mode,
            options,
            seats,
            title_of,
            rng,
            clock: 0,
            host_clock: 0,
            finished_at: None,
            phase: if matches!(mode, Mode::Single | Mode::Reverse) { Phase::Turns } else { Phase::Wait },
            model,
            heroes: BTreeMap::new(),
            claimed: BTreeMap::new(),
            claim_start: 0,
            sent: BTreeMap::new(),
            events: Vec::new(),
        };
        match mode {
            Mode::Single => {
                for seat in seated {
                    flow.message(Audience::Seat(seat), format!("{BLUE}{TEXT_CIRCLE}|r"), 15);
                }
            }
            Mode::Reverse => flow.say(format!("{BLUE}{TEXT_REVERSE}|r")),
            _ => {}
        }
        flow.publish();
        flow
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn finished(&self) -> bool {
        self.phase == Phase::Done
    }

    pub fn hero_of(&self, seat: usize) -> Option<&'static str> {
        self.heroes.get(&seat).copied()
    }

    pub fn assignments(&self) -> Vec<(usize, &'static str)> {
        self.heroes.iter().filter(|(seat, _)| self.seated(**seat)).map(|(&seat, &hero)| (seat, hero)).collect()
    }

    pub fn exchange(&mut self, a: usize, b: usize) {
        if a == b || !(1..=SEATS).contains(&a) || !(1..=SEATS).contains(&b) {
            return;
        }
        self.seats.swap(a - 1, b - 1);
        let name = std::mem::take(&mut self.seats[a - 1].name);
        let other = std::mem::replace(&mut self.seats[b - 1].name, name);
        self.seats[a - 1].name = other;
        for (seat, hero) in [(b, self.heroes.remove(&a)), (a, self.heroes.remove(&b))] {
            if let Some(hero) = hero {
                self.heroes.insert(seat, hero);
            }
        }
        self.publish();
    }

    pub fn shown(&self) -> Vec<Panel> {
        self.sent.values().cloned().collect()
    }

    pub fn set_seat(&mut self, seat: usize, held: Seat) {
        if let Some(slot) = seat.checked_sub(1).and_then(|i| self.seats.get_mut(i)) {
            *slot = held;
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn blocks(&self, call: &str) -> bool {
        !self.finished() && !CALLS_DURING_A_DRAFT.contains(&call)
    }

    pub fn repick_closed(&self) -> bool {
        self.finished_at.is_some_and(|at| self.host_clock - at >= REPICK_WINDOW_TICKS)
    }

    pub fn close(&mut self) {
        let mut shown: Vec<&'static str> = self.sent.keys().map(|&(id, _)| id).collect();
        shown.dedup();
        self.events.extend(shown.into_iter().map(Event::ClosePanel));
        self.sent.clear();
    }

    pub fn advance(&mut self, ticks: i64) {
        for _ in 0..ticks {
            self.tick();
        }
    }

    pub fn clock(&mut self, by_host: bool, ticks: i64) -> Result<(), &'static str> {
        if self.finished() {
            return Err("draft-over");
        }
        if !by_host {
            return Err("not-host");
        }
        if !(1..=MAX_CLOCK_TICKS).contains(&ticks) {
            return Err("bad-slot");
        }
        self.advance(ticks);
        Ok(())
    }

    pub fn tick(&mut self) {
        self.host_clock += 1;
        if self.finished() {
            return;
        }
        self.clock += 1;
        match self.mode {
            Mode::Captains => self.captains_tick(),
            Mode::Cards => self.cards_tick(),
            Mode::Random => self.random_tick(),
            Mode::Single => self.single_tick(),
            Mode::Reverse => self.reverse_tick(),
        }
        if self.phase == Phase::Claim {
            self.claim_tick();
        }
        if self.clock % TPS == 0 || self.finished() {
            self.publish();
        }
    }

    pub fn press(&mut self, owner: u32, seat: usize, hero: &str) -> Result<(), &'static str> {
        if self.finished() {
            return Err("draft-over");
        }
        let held = seat.checked_sub(1).and_then(|i| self.seats.get(i)).ok_or("bad-slot")?;
        if held.owner != Some(owner) {
            return Err("not-owner");
        }
        if hero.is_empty() {
            return Err("unknown-hero");
        }
        let outcome = self.route_press(seat, hero);
        self.publish();
        let name = if outcome.is_ok() { "ui_confirm" } else { "ui_error" };
        self.events.push(Event::Sound { name, seat });
        outcome
    }

    pub fn allows(&self, hero: &str) -> bool {
        if self.finished() {
            return true;
        }
        if self.phase == Phase::Claim {
            return self.side_picks(0).contains(&hero) || self.side_picks(1).contains(&hero);
        }
        match &self.model {
            Model::Captains(turns) => self.roster.find_drafted(hero).is_some() && !turns.draft.taken.contains(&hero),
            Model::Cards(draft) => draft.cards.contains(&hero) && !draft.taken.contains(&hero),
            Model::Random(draft) => draft.cards.contains(&hero) && !draft.taken.contains_key(hero),
            Model::Single(draft) => draft.offers.values().any(|offered| offered.contains(&hero)),
            Model::Reverse(vote) => self.roster.find_drafted(hero).is_some() && (self.options.duplicates || !vote.used.contains(&hero)),
        }
    }

    pub fn turn(&self) -> Option<usize> {
        if self.phase != Phase::Turns {
            return None;
        }
        match &self.model {
            Model::Captains(turns) => turns.draft.current().map(|(_, side)| captain_seat(side)),
            Model::Cards(draft) if draft.left > 0 => Some(captain_seat(draft.side)),
            Model::Random(draft) => draft.pickers.iter().copied().find(|seat| !draft.picked.contains_key(seat)),
            _ => None,
        }
    }

    pub fn offers(&self, seat: usize) -> Vec<&'static str> {
        if self.finished() || self.phase == Phase::Wait {
            return Vec::new();
        }
        if self.phase == Phase::Claim {
            return if self.heroes.contains_key(&seat) { Vec::new() } else { self.claim_pool(seat) };
        }
        match &self.model {
            Model::Single(draft) => draft.offers.get(&seat).cloned().unwrap_or_default(),
            Model::Cards(draft) => draft.cards.iter().copied().filter(|&hero| self.allows(hero)).collect(),
            Model::Random(draft) => draft.cards.iter().copied().filter(|&hero| self.allows(hero)).collect(),
            _ => self.roster.drafted().iter().copied().filter(|&hero| self.allows(hero)).collect(),
        }
    }

    fn seated(&self, seat: usize) -> bool {
        self.seats[seat - 1].owner.is_some()
    }

    fn present(&self, seat: usize) -> bool {
        self.seats[seat - 1].present()
    }

    fn seat_name(&self, seat: usize) -> &str {
        &self.seats[seat - 1].name
    }

    fn captains_present(&self) -> [bool; 2] {
        [self.present(captain_seat(0)), self.present(captain_seat(1))]
    }

    fn message(&mut self, to: Audience, text: String, seconds: i64) {
        self.events.push(Event::Message { to, text, seconds });
    }

    fn say(&mut self, text: String) {
        self.message(Audience::Everyone, text, 15);
    }

    fn finish(&mut self) {
        self.phase = Phase::Done;
        self.finished_at = Some(self.host_clock);
    }

    fn route_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        match self.phase {
            Phase::Wait => return Err("draft-wait"),
            Phase::Claim => return self.claim_press(seat, hero),
            _ => {}
        }
        match self.mode {
            Mode::Captains => self.captains_press(seat, hero),
            Mode::Cards => self.cards_press(seat, hero),
            Mode::Random => self.random_press(seat, hero),
            Mode::Single => self.single_press(seat, hero),
            Mode::Reverse => self.reverse_press(seat, hero),
        }
    }

    fn side_picks(&self, side: usize) -> &[&'static str] {
        match &self.model {
            Model::Captains(turns) => &turns.draft.picks[side],
            Model::Cards(draft) => &draft.picks[side],
            _ => &[],
        }
    }

    fn claim_pool(&self, seat: usize) -> Vec<&'static str> {
        self.side_picks(side_of(seat)).iter().copied().filter(|hero| !self.claimed.contains_key(hero)).collect()
    }

    fn claim_begin(&mut self, delay_s: i64) {
        self.phase = Phase::Claim;
        self.claimed.clear();
        self.claim_start = self.clock + delay_s * TPS;
    }

    fn claim_first_free(&mut self, takes: impl Fn(&Seat) -> bool) {
        for seat in 1..=SEATS {
            if self.heroes.contains_key(&seat) || !takes(&self.seats[seat - 1]) {
                continue;
            }
            if let Some(&hero) = self.claim_pool(seat).first() {
                self.claimed.insert(hero, seat);
                self.heroes.insert(seat, hero);
            }
        }
    }

    fn every_seat_holds_a_hero(&self) -> bool {
        (1..=SEATS).all(|seat| !self.seated(seat) || self.heroes.contains_key(&seat))
    }

    fn claim_tick(&mut self) {
        if self.clock < self.claim_start {
            return;
        }
        if self.clock == self.claim_start {
            self.claim_first_free(|seat| seat.owner.is_some() && seat.bot);
        }
        if self.every_seat_holds_a_hero() || self.clock >= self.claim_start + CLAIM_WINDOW_S * TPS {
            self.claim_first_free(|seat| seat.owner.is_some());
            self.finish();
        }
    }

    fn claim_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        if self.clock < self.claim_start {
            return Err("draft-wait");
        }
        if self.heroes.contains_key(&seat) {
            return Err("draft-picked");
        }
        let hero = self.claim_pool(seat).into_iter().find(|&h| h == hero).ok_or("draft-taken")?;
        self.claimed.insert(hero, seat);
        self.heroes.insert(seat, hero);
        if self.every_seat_holds_a_hero() {
            self.finish();
        }
        Ok(())
    }

    fn captains_enter(&mut self) {
        loop {
            let Model::Captains(turns) = &mut self.model else { return };
            let Some((_, side)) = turns.draft.current() else {
                self.claim_begin(CAPTAINS_CLAIM_DELAY_S);
                return;
            };
            turns.entered = self.clock;
            let step = turns.draft.step;
            self.phase = Phase::Turns;
            let seat = captain_seat(side);
            if step == 0 {
                let text = format!("{} {TEXT_CAPTAIN}", self.seat_name(seat));
                self.say(text);
            }
            if let Some(text) = step_phase(step) {
                self.say(format!("{BLUE}{text}|r"));
            }
            if self.present(seat) {
                return;
            }
            self.captains_auto();
        }
    }

    fn captains_auto(&mut self) {
        if let Model::Captains(turns) = &mut self.model {
            turns.auto(self.roster, &mut self.rng);
        }
    }

    fn captains_tick(&mut self) {
        if self.phase == Phase::Wait {
            if self.clock == START_S * TPS {
                self.captains_enter();
            }
            return;
        }
        if self.phase != Phase::Turns {
            return;
        }
        let Model::Captains(turns) = &mut self.model else { return };
        let Some((kind, side)) = turns.draft.current() else { return };
        let spent = self.clock - turns.entered;
        if spent <= 0 || spent % TPS != 0 || spent / TPS <= CaptainTurns::base_s(kind) {
            return;
        }
        if turns.banks[side] > 0 {
            turns.banks[side] -= 1;
            return;
        }
        self.captains_auto();
        self.captains_enter();
    }

    fn captains_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        let roster = self.roster;
        let Model::Captains(turns) = &mut self.model else { return Err("draft-wait") };
        let (_, side) = turns.draft.current().ok_or("draft-wait")?;
        if seat != captain_seat(side) {
            return Err("draft-turn");
        }
        let hero = roster.find_drafted(hero).ok_or("draft-taken")?;
        turns.draft.press(seat, hero, roster.drafted())?;
        turns.log.push(Step { hero: Some(hero), auto: false });
        self.captains_enter();
        Ok(())
    }

    fn cards_announce(&mut self) {
        let Model::Cards(draft) = &self.model else { return };
        let side = draft.side;
        let text = match (draft.turn <= draft.ban_turns, draft.turns[draft.turn - 1]) {
            (true, _) => TEXT_BAN_TURN,
            (false, 2) => TEXT_PICK_TWO,
            (false, _) => TEXT_PICK_ONE,
        };
        self.message(Audience::Side(side), format!("{BLUE}{text}|r"), 15);
    }

    fn cards_report(&mut self, from: usize, auto: bool) {
        let Model::Cards(draft) = &self.model else { return };
        let bans: usize = draft.turns[..draft.ban_turns].iter().sum();
        let mut lines = Vec::new();
        for (at, hero) in draft.taken.iter().enumerate().skip(from) {
            let verb = match (at < bans, auto) {
                (true, true) => "has randomly banned",
                (true, false) => "has banned",
                (false, true) => "has randomly picked",
                (false, false) => "has picked",
            };
            lines.push(format!("{} {verb} {}", self.seat_name(captain_seat(draft.side)), (self.title_of)(hero)));
        }
        for line in lines {
            self.message(Audience::Everyone, line, 10);
        }
    }

    fn cards_open(&mut self) {
        let present = self.captains_present();
        let Model::Cards(draft) = &mut self.model else { return };
        draft.open(present, &mut self.rng);
        let first = draft.first;
        self.phase = Phase::Turns;
        self.say(format!("{} {TEXT_BEGIN}", SIDES[first]));
        self.cards_announce();
        self.cards_report(0, true);
    }

    fn cards_second(&mut self) {
        let present = self.captains_present();
        let Model::Cards(draft) = &mut self.model else { return };
        let (turn, taken) = (draft.turn, draft.taken.len());
        draft.second(present, &mut self.rng);
        let (turned, done) = (draft.turn != turn, draft.done);
        if done {
            self.say(format!("{BLUE}{TEXT_OVER}|r"));
            self.claim_begin(CARDS_CLAIM_DELAY_S);
            return;
        }
        if turned {
            self.cards_announce();
        }
        self.cards_report(taken, true);
    }

    fn cards_tick(&mut self) {
        let since = self.clock - START_S * TPS;
        match self.phase {
            Phase::Wait if since == 0 => self.cards_open(),
            Phase::Turns if since > 0 && since % TPS == 0 => self.cards_second(),
            _ => {}
        }
    }

    fn cards_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        let Model::Cards(draft) = &mut self.model else { return Err("draft-wait") };
        if draft.left < 1 || seat != captain_seat(draft.side) {
            return Err("draft-turn");
        }
        let hero = draft.cards.iter().copied().find(|&h| h == hero).ok_or("draft-taken")?;
        let taken = draft.taken.len();
        draft.press(seat, hero)?;
        self.cards_report(taken, false);
        Ok(())
    }

    fn random_tick(&mut self) {
        let present: Vec<bool> = (1..=SEATS).map(|seat| self.present(seat)).collect();
        let Model::Random(draft) = &mut self.model else { return };
        let stage = draft.stage;
        let assigned = draft.tick(self.clock, &mut self.rng, &|seat| present[seat - 1]);
        if draft.stage == stage {
            return;
        }
        let (opened, first, finished, pickers) = (draft.stage == 0, draft.first, draft.finished, draft.pickers.clone());
        self.phase = Phase::Turns;
        self.heroes.extend(assigned);
        if opened {
            self.say(format!("{} {TEXT_BEGIN}", SIDES[first]));
        }
        if finished {
            self.finish();
            return;
        }
        for seat in pickers {
            let text = format!("{} {TEXT_SECONDS}", self.seat_name(seat));
            self.say(text);
            self.message(Audience::Seat(seat), TEXT_SELECT.to_owned(), 10);
        }
    }

    fn random_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        let Model::Random(draft) = &mut self.model else { return Err("draft-wait") };
        let assigned = draft.press(seat, hero)?;
        self.heroes.extend(assigned);
        Ok(())
    }

    fn single_tick(&mut self) {
        let Model::Single(draft) = &mut self.model else { return };
        let settled = draft.tick(self.clock);
        let finished = draft.finished;
        self.heroes.extend(settled);
        if finished {
            self.finish();
        }
    }

    fn single_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        let Model::Single(draft) = &mut self.model else { return Err("draft-wait") };
        let assigned = draft.press(seat, hero)?;
        let finished = draft.finished;
        self.heroes.extend(assigned);
        if finished {
            self.finish();
        }
        Ok(())
    }

    fn reverse_tick(&mut self) {
        let seated: Vec<usize> = (1..=SEATS).filter(|&seat| self.seated(seat)).collect();
        let Model::Reverse(vote) = &mut self.model else { return };
        if self.clock == VOTE_CLOSE_S * TPS {
            vote.closed = true;
        }
        if self.clock >= VOTE_WINDOW_S * TPS {
            self.heroes = vote.finish(&seated, self.roster.drafted(), self.roster.sentinel_last, &mut self.rng);
            self.finish();
        }
    }

    fn reverse_press(&mut self, seat: usize, hero: &str) -> Result<(), &'static str> {
        let seated: Vec<usize> = (1..=SEATS).filter(|&i| self.seated(i)).collect();
        let duplicates = self.options.duplicates;
        let roster = self.roster;
        let Model::Reverse(vote) = &mut self.model else { return Err("draft-wait") };
        if vote.closed {
            return Err("draft-closed");
        }
        if vote.picked.contains_key(&seat) {
            return Err("draft-picked");
        }
        let hero = roster.find_drafted(hero).ok_or("draft-taken")?;
        if !seated.contains(&partner(seat)) {
            return Err("draft-taken");
        }
        vote.press(seat, hero, roster.drafted(), &seated)?;
        if duplicates {
            vote.used.clear();
        }
        Ok(())
    }

    pub fn status_text(&self) -> String {
        match self.phase {
            Phase::Done => return TEXT_DONE.to_owned(),
            Phase::Wait => return format!("Draft starts in {} s", (START_S - self.clock / TPS).max(0)),
            Phase::Claim => return format!("Pick your hero from your team's picks: {} s", seconds_left(self.claim_start, CLAIM_WINDOW_S, self.clock)),
            Phase::Turns => {}
        }
        let reserves = |held: &[i64; 2]| format!("{} {} s, {} {} s", SIDES[0], held[0], SIDES[1], held[1]);
        match &self.model {
            Model::Captains(turns) => {
                let Some((kind, side)) = turns.draft.current() else { return String::new() };
                let left = (CaptainTurns::base_s(kind) - (self.clock - turns.entered) / TPS).max(0);
                format!("{} captain {}: {} | {left} s | bonus {}", SIDES[side], self.seat_name(captain_seat(side)), kind_name(kind), reserves(&turns.banks))
            }
            Model::Cards(draft) => {
                let kind = if draft.turn <= draft.ban_turns { "ban" } else { "pick" };
                format!("{} captain {}: {kind} {} | reserve {}", SIDES[draft.side], self.seat_name(captain_seat(draft.side)), draft.left, reserves(&draft.reserve))
            }
            Model::Random(draft) => {
                let names: Vec<&str> = draft.pickers.iter().map(|&seat| self.seat_name(seat)).collect();
                format!("{} {TEXT_SECONDS}", names.join(", "))
            }
            Model::Single(_) => format!("Pick one of your three heroes: {} s", seconds_left(0, SINGLE_WINDOW_S, self.clock)),
            Model::Reverse(_) => format!("{TEXT_REVERSE} {} s", seconds_left(0, VOTE_WINDOW_S, self.clock)),
        }
    }

    fn captain_rows(&self, turns: &CaptainTurns) -> Vec<Vec<String>> {
        (0..CAPTAIN_STEPS)
            .map(|step| {
                let (side, kind) = step_side_and_kind(turns.draft.first, step);
                let mark = if self.phase == Phase::Turns && step == turns.draft.step { "> " } else { "" };
                let hero = turns.log.get(step).map_or_else(
                    || "-".to_owned(),
                    |entry| {
                        let name = entry.hero.map_or_else(|| "(none)".to_owned(), |hero| (self.title_of)(hero));
                        if entry.auto { format!("{name} (auto)") } else { name }
                    },
                );
                vec![format!("{mark}{}", step + 1), SIDES[side].to_owned(), kind_name(kind).to_owned(), hero]
            })
            .collect()
    }

    fn card_rows(&self, draft: &CardDraft) -> Vec<Vec<String>> {
        let mut start = 0;
        let mut rows = Vec::with_capacity(draft.turns.len());
        for (at, &count) in draft.turns.iter().enumerate() {
            let turn = at + 1;
            let side = if draft.turn == 0 { "-" } else { SIDES[if at % 2 == 0 { draft.first } else { 1 - draft.first }] };
            let kind = if turn <= draft.ban_turns { "ban" } else { "pick" };
            let mark = if self.phase == Phase::Turns && turn == draft.turn { "> " } else { "" };
            let names: Vec<String> = draft.taken.iter().skip(start).take(count).map(|hero| (self.title_of)(hero)).collect();
            rows.push(vec![format!("{mark}{turn}"), side.to_owned(), format!("{kind} {count}"), names.join(", ")]);
            start += count;
        }
        rows
    }

    fn round_rows(&self, draft: &RandomDraft) -> Vec<Vec<String>> {
        let begun = draft.stage >= 0;
        RANDOM_ROUNDS
            .iter()
            .enumerate()
            .map(|(at, &(by_first, members))| {
                if !begun {
                    return vec![format!("{}", at + 1), "-".to_owned(), String::new(), TEXT_WAIT.to_owned()];
                }
                let side = if by_first { draft.first } else { 1 - draft.first };
                let seats: Vec<usize> = members.iter().map(|j| side * HALF + j).collect();
                let names: Vec<&str> = seats.iter().map(|&seat| self.seat_name(seat)).collect();
                let state = if seats.iter().all(|seat| draft.picked.contains_key(seat)) {
                    TEXT_DONE
                } else if draft.stage == at as i64 {
                    TEXT_ACTIVE
                } else {
                    TEXT_WAIT
                };
                vec![format!("{}", at + 1), SIDES[side].to_owned(), names.join(", "), state.to_owned()]
            })
            .collect()
    }

    fn pool_rows(&self, cards: &[&'static str], mark: impl Fn(&str, String) -> String) -> Vec<Vec<String>> {
        cards
            .chunks(POOL_COLUMNS)
            .map(|chunk| {
                let mut row: Vec<String> = chunk.iter().map(|hero| mark(hero, (self.title_of)(hero))).collect();
                row.resize(POOL_COLUMNS, String::new());
                row
            })
            .collect()
    }

    fn vote_rows(&self, vote: &Vote, viewer: usize) -> Vec<Vec<String>> {
        (1..=SEATS)
            .filter(|&seat| self.seated(seat))
            .map(|seat| {
                let shown = match vote.picked.get(&seat) {
                    Some(hero) if seat == viewer => (self.title_of)(hero),
                    Some(_) => TEXT_DONE.to_owned(),
                    None => TEXT_WAIT.to_owned(),
                };
                vec![self.seat_name(seat).to_owned(), SIDES[side_of(seat)].to_owned(), shown]
            })
            .collect()
    }

    fn panels(&self) -> Vec<Panel> {
        let main = |seat: Option<usize>, columns: Vec<&'static str>, rows: Vec<Vec<String>>| Panel {
            id: MAIN_PANEL,
            seat,
            title: self.mode.title().to_owned(),
            text: self.status_text(),
            columns,
            rows,
        };
        let pool = |rows: Vec<Vec<String>>| Panel {
            id: POOL_PANEL,
            seat: None,
            title: format!("{} pool", self.mode.title()),
            text: String::new(),
            columns: Vec::new(),
            rows,
        };
        match &self.model {
            Model::Captains(turns) => vec![main(None, vec!["#", "Team", "Action", "Hero"], self.captain_rows(turns))],
            Model::Cards(draft) => {
                let marked = self.pool_rows(&draft.cards, |hero, name| {
                    if draft.bans.iter().any(|side| side.contains(&hero)) {
                        format!("|cff777777{name} (ban)|r")
                    } else if draft.picks.iter().any(|side| side.contains(&hero)) {
                        format!("|cff66cc66{name} (pick)|r")
                    } else {
                        name
                    }
                });
                vec![main(None, vec!["#", "Team", "Action", "Heroes"], self.card_rows(draft)), pool(marked)]
            }
            Model::Random(draft) => {
                let marked = self.pool_rows(&draft.cards, |hero, name| match draft.taken.get(hero) {
                    Some(&seat) => format!("|cff66cc66{name} ({})|r", self.seat_name(seat)),
                    None => name,
                });
                vec![main(None, vec!["#", "Team", "Players", "Status"], self.round_rows(draft)), pool(marked)]
            }
            Model::Single(draft) => draft
                .offers
                .iter()
                .map(|(&seat, offered)| {
                    let rows = offered
                        .iter()
                        .map(|hero| {
                            let group = ui_fill::hero_group(Pack::of_roster(self.roster), hero, None);
                            let attribute = ui_fill::ATTRIBUTE_NAMES[usize::from(group) - 1];
                            let state = if draft.picked.get(&seat) == Some(hero) { TEXT_DONE } else { "" };
                            vec![(self.title_of)(hero), attribute.to_owned(), state.to_owned()]
                        })
                        .collect();
                    main(Some(seat), vec!["Hero", "Attribute", "Status"], rows)
                })
                .collect(),
            Model::Reverse(vote) => (1..=SEATS)
                .filter(|&seat| self.seated(seat))
                .map(|seat| main(Some(seat), vec!["Player", "Team", "Pick"], self.vote_rows(vote, seat)))
                .collect(),
        }
    }

    fn publish(&mut self) {
        for panel in self.panels() {
            let key = (panel.id, panel.seat);
            if self.sent.get(&key) != Some(&panel) {
                self.sent.insert(key, panel.clone());
                self.events.push(Event::Panel(panel));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jayzee_engine::draft_data::{BOTA_ROSTER, HEROES};

    const HOST: u32 = 7;

    fn title(hero: &str) -> String {
        hero.to_uppercase()
    }

    fn seats(bots: &[usize]) -> Vec<Seat> {
        (1..=SEATS).map(|i| Seat { owner: Some(HOST), bot: bots.contains(&i), name: format!("P{i}") }).collect()
    }

    fn flow(mode: Mode, bots: &[usize]) -> Flow {
        Flow::begin(mode, Options::default(), seats(bots), 0xD1CE, title)
    }

    fn all_distinct(flow: &Flow) -> bool {
        let mut names: Vec<&str> = flow.assignments().into_iter().map(|(_, hero)| hero).collect();
        names.sort_unstable();
        names.dedup();
        names.len() == SEATS
    }

    #[test]
    fn a_captain_spends_the_base_time_and_then_the_bank_before_the_step_is_played_for_them() {
        let mut flow = flow(Mode::Captains, &[]);
        assert_eq!(flow.press(HOST, 1, HEROES[0]), Err("draft-wait"));
        flow.advance(START_S * TPS);
        let captain = flow.turn().expect("a captain is on turn");
        flow.advance((BAN_BASE_S + CAPTAIN_BANK_S) * TPS);
        assert_eq!(flow.turn(), Some(captain));
        let Model::Captains(turns) = &flow.model else { panic!("captains mode") };
        assert_eq!(turns.banks[side_of(captain)], 0);
        flow.advance(TPS);
        assert_ne!(flow.turn(), Some(captain));
        let Model::Captains(turns) = &flow.model else { panic!("captains mode") };
        assert!(turns.log[0].auto && turns.log[0].hero.is_none());
    }

    #[test]
    fn captains_picks_are_claimed_by_their_own_side_and_the_leftovers_are_handed_out() {
        let mut flow = flow(Mode::Captains, &[2, 3, 4, 5, 7, 8, 9, 10]);
        flow.advance(START_S * TPS);
        while flow.phase() == Phase::Turns {
            let captain = flow.turn().expect("a captain is on turn");
            let hero = flow.offers(captain)[0];
            assert_eq!(flow.press(HOST, SEATS + 1 - captain, hero), Err("draft-turn"));
            assert_eq!(flow.press(HOST, captain, hero), Ok(()));
        }
        assert_eq!(flow.phase(), Phase::Claim);
        assert_eq!(flow.press(HOST, 1, flow.side_picks(0)[0]), Err("draft-wait"));
        flow.advance(CAPTAINS_CLAIM_DELAY_S * TPS);
        assert!(flow.hero_of(2).is_some() && flow.hero_of(1).is_none());
        let foreign = flow.side_picks(1)[0];
        assert_eq!(flow.press(HOST, 1, foreign), Err("draft-taken"));
        let own = flow.offers(1)[0];
        assert_eq!(flow.press(HOST, 1, own), Ok(()));
        assert_eq!(flow.press(HOST, 1, own), Err("draft-picked"));
        assert!(!flow.finished());
        flow.advance(CLAIM_WINDOW_S * TPS);
        assert!(flow.finished() && all_distinct(&flow));
        assert_eq!(flow.press(HOST, 6, own), Err("draft-over"));
    }

    #[test]
    fn a_card_draft_with_no_captains_runs_to_the_claim_phase_and_gives_every_bot_a_hero() {
        let mut flow = flow(Mode::Cards, &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);
        flow.advance((START_S + STANDARD_TURNS.len() as i64) * TPS);
        assert_eq!(flow.phase(), Phase::Claim);
        flow.advance(CARDS_CLAIM_DELAY_S * TPS);
        assert!(flow.finished() && all_distinct(&flow));
    }

    #[test]
    fn a_random_draft_and_a_single_draft_settle_every_seat_on_their_own_clocks() {
        let mut random = flow(Mode::Random, &[]);
        random.advance((START_S + 20 * RANDOM_ROUNDS.len() as i64) * TPS - 1);
        assert!(!random.finished());
        random.advance(1);
        assert!(random.finished() && all_distinct(&random));
        let mut single = flow(Mode::Single, &[]);
        assert_eq!(single.press(HOST, 1, "not a hero"), Err("draft-taken"));
        single.advance(SINGLE_WINDOW_S * TPS);
        assert!(single.finished() && all_distinct(&single));
    }

    #[test]
    fn every_draft_mode_ends_with_ten_different_heroes_of_the_bota_roster() {
        for mode in [Mode::Captains, Mode::Cards, Mode::Random, Mode::Single, Mode::Reverse] {
            for extended in [false, true] {
                let bots: Vec<usize> = (1..=SEATS).collect();
                let options = Options { extended, ..Options::default() };
                let mut flow = Flow::begin_with(&BOTA_ROSTER, mode, options, seats(&bots), 0xD1CE, title);
                flow.advance(600 * TPS);
                assert!(flow.finished() && all_distinct(&flow), "{mode:?}");
                assert!(flow.assignments().iter().all(|(_, hero)| BOTA_ROSTER.heroes.contains(hero)), "{mode:?}");
            }
        }
    }

    #[test]
    fn a_single_draft_names_the_attribute_of_each_offered_hero() {
        let shown = |roster: &'static Roster, seed: u64| -> Vec<(String, String)> {
            let flow = Flow::begin_with(roster, Mode::Single, Options::default(), seats(&[]), seed, |hero| hero.to_owned());
            flow.panels().iter().filter(|panel| panel.seat.is_some()).flat_map(|panel| panel.rows.iter().map(|row| (row[0].clone(), row[1].clone()))).collect()
        };
        let bota: BTreeMap<String, String> = (1..=64).flat_map(|seed| shown(&BOTA_ROSTER, seed)).collect();
        for (hero, attribute) in [("neckbeard", "Strength"), ("wojak", "Agility"), ("howard", "Intelligence")] {
            assert_eq!(bota.get(hero).map(String::as_str), Some(attribute), "{hero}");
        }
        for offers in shown(&MOBA_ROSTER, 3).chunks(3) {
            assert_eq!(offers.iter().map(|(_, attribute)| attribute.as_str()).collect::<Vec<_>>(), ["Agility", "Strength", "Intelligence"], "{offers:?}");
        }
    }

    #[test]
    fn a_reverse_draft_closes_before_it_ends_and_hands_the_pick_to_the_opponent() {
        let mut flow = flow(Mode::Reverse, &[]);
        assert_eq!(flow.press(HOST, 1, HEROES[3]), Ok(()));
        assert_eq!(flow.press(HOST, 2, HEROES[3]), Err("draft-taken"));
        flow.advance(VOTE_CLOSE_S * TPS);
        assert_eq!(flow.press(HOST, 2, HEROES[4]), Err("draft-closed"));
        flow.advance((VOTE_WINDOW_S - VOTE_CLOSE_S) * TPS);
        assert!(flow.finished() && all_distinct(&flow));
        assert_eq!(flow.hero_of(6), Some(HEROES[3]));
    }

    #[test]
    fn duplicates_let_two_seats_reverse_pick_the_same_hero() {
        let options = Options { duplicates: true, ..Options::default() };
        let mut flow = Flow::begin(Mode::Reverse, options, seats(&[]), 5, title);
        assert_eq!(flow.press(HOST, 1, HEROES[3]), Ok(()));
        assert_eq!(flow.press(HOST, 2, HEROES[3]), Ok(()));
    }

    #[test]
    fn the_host_alone_moves_the_clock_and_repicks_close_twenty_seconds_after_the_draft() {
        let mut flow = flow(Mode::Single, &[]);
        assert_eq!(flow.clock(false, 1), Err("not-host"));
        assert_eq!(flow.clock(true, MAX_CLOCK_TICKS + 1), Err("bad-slot"));
        assert!(flow.blocks("start") && !flow.blocks("pick"));
        flow.advance(SINGLE_WINDOW_S * TPS);
        assert_eq!(flow.clock(true, 1), Err("draft-over"));
        assert!(!flow.blocks("start"));
        flow.advance(REPICK_WINDOW_TICKS - 1);
        assert!(!flow.repick_closed());
        flow.advance(1);
        assert!(flow.repick_closed());
    }

    #[test]
    fn exchanged_seats_trade_owners_and_heroes_and_keep_their_names() {
        let mut held = seats(&[]);
        held[1].owner = Some(9);
        let mut flow = Flow::begin(Mode::Single, Options::default(), held, 3, title);
        let hero = flow.offers(1)[0];
        assert_eq!(flow.press(HOST, 1, hero), Ok(()));
        flow.exchange(1, 2);
        assert_eq!((flow.hero_of(1), flow.hero_of(2)), (None, Some(hero)));
        assert_eq!((flow.seats[0].owner, flow.seats[1].owner), (Some(9), Some(HOST)));
        assert_eq!((flow.seat_name(1), flow.seat_name(2)), ("P1", "P2"));
    }

    #[test]
    fn a_match_opens_with_the_lobbys_modes_and_queues_each_debt() {
        let mut w = super::super::units::fixture::loaded();
        let mut r = super::super::rules::MobaRules::default();
        let mut g = Game { w: &mut w, r: &mut r };
        assert_eq!(open_match(&mut g, &["em", "fr"], 4, &[(0, 150), (3, 0)]), Ok(()));
        assert_eq!(modes::codes(&g), ["em", "fr"]);
        assert_eq!(g.r.queued.len(), 1);
    }

    #[test]
    fn a_panel_is_sent_again_only_when_it_changed() {
        let mut flow = flow(Mode::Captains, &[]);
        let first = flow.take_events().into_iter().filter(|event| matches!(event, Event::Panel(_))).count();
        assert_eq!(first, 1);
        flow.advance(TPS - 1);
        assert!(flow.take_events().is_empty());
        flow.advance(1);
        assert_eq!(flow.take_events().len(), 1);
    }
}
