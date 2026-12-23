use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::combat::credit::rand_below;
use jayzee_engine::draft_data::{BOTA_HEROES, HEROES};

use super::plugin::LOCAL_PEER;
use super::draft::{flow_seat, hero_title, place_in_team, put_seat, reaches, team_seats, Mode, Script, Session, Step, TEAM_SEATS};
use super::seam::{Engine, PlayerId, Seat, SeatKind, MAX_SEATS};
use crate::games::moba::action::ChatCommand;
use crate::games::moba::draft_flow::{Audience, Event};
use crate::games::moba::rules::Pack;
use crate::games::moba::{chat, hero_sides, modes, seat_colours, ui_fill};

pub const OFFERS: usize = 3;
pub const CHAT_PHRASES: [&str; 4] = ["gg", "hi", "wait", "nice"];
pub const RANDOM_PICK: u8 = u8::MAX;

const TICKS: u32 = 16;
const TO_EVERYONE: u8 = u8::MAX;
const TEXT_TAG: u8 = 0;
const SOUND_TAG: u8 = 1;
const NOTICE_TICKS: u32 = 4 * TICKS;
const MAX_NOTICES: usize = 64;
const FIRST_SEED: i64 = 12_345;
const SEED_STEP: i64 = 7_919;
const DRAFT_SEED: u64 = 0x5EED_D12A_F700_0001;
const ROLL_SEED: u64 = 0x5EED_2011_4E20_0001;

const RANDOM_COST: u32 = 50;
const RANDOM_ATTRIBUTE_COST: u32 = 100;
const REPICK_COST: u32 = 150;
const SWAP_NOTICE_SECONDS: u16 = 30;
const SWAP_LIST_SECONDS: u16 = 45;
const SWITCH_VOTE_TICKS: u32 = 60 * TICKS;
const SWITCH_SECONDS: u16 = 20;
const ROLL_GAP_TICKS: u32 = TICKS;

const PICK: &str = "|c006699CC";
const WARN: &str = "|c00ff0303";
const NOTICE: &str = "|cffffcc00";
const ASK: &str = "|cff99ccff";
const ERROR_SOUND: &str = "ui_error";
const FRAME_SHAPE: &str = "lobby frame has the wrong shape";
const DRAFT_RUNNING: &str = "the draft is running";
const NOT_READY: &str = "not every player is ready";
const LEAVE_CODE: u8 = 9;
const READY_CODE: u8 = 10;
const PICKED_FOR_THE_PLAYER: [&str; 7] = ["ar", "sh", "cm", "cd", "rd", "sd", "rv"];
const MOBA_MELEE: &[u8; HEROES.len()] = b"0000011110010110110011000000011111011010000011000101011011010111110010010100110011111000101110000110000001010011110011001110011";
const BOTA_MELEE: &[u8; BOTA_HEROES.len()] = b"111010100111111110001010";
const REFUSED_HOST_SECONDS: i64 = 30;
pub const OTHER_PACK: &str = "the other page plays another hero list";
const OTHER_ENGINE: &str = "the engine and the lobby use different hero lists";

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Claim(PlayerId),
    Mode(u8),
    FillBots,
    Remove(PlayerId),
    Start,
    Pick(u8),
    Chat(u8),
    Toggle(u8),
    Command(ChatCommand),
    Leave,
    Ready(bool),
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
            Action::Toggle(b) => vec![7, b],
            Action::Command(command) => {
                let (code, n) = command.code();
                let mut out = vec![8, code];
                out.extend_from_slice(&n.to_le_bytes());
                out
            }
            Action::Leave => vec![LEAVE_CODE],
            Action::Ready(ready) => vec![READY_CODE, u8::from(ready)],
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
            [7, b] => Ok(Action::Toggle(*b)),
            [8, code, a, b, c, d] => ChatCommand::from_code(*code, i32::from_le_bytes([*a, *b, *c, *d])).map(Action::Command).ok_or("unknown chat command"),
            [LEAVE_CODE] => Ok(Action::Leave),
            [READY_CODE, ready @ (0 | 1)] => Ok(Action::Ready(*ready == 1)),
            [] => Err("empty lobby action"),
            _ => Err("unknown lobby action"),
        }
    }
}

pub(super) struct Reader<'a> {
    left: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(super) fn new(left: &'a [u8]) -> Reader<'a> {
        Reader { left }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], &'static str> {
        if self.left.len() < count {
            return Err(FRAME_SHAPE);
        }
        let (head, rest) = self.left.split_at(count);
        self.left = rest;
        Ok(head)
    }

    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        <[u8; N]>::try_from(self.take(N)?).map_err(|_| FRAME_SHAPE)
    }

    pub(super) fn u8(&mut self) -> Result<u8, &'static str> {
        self.array::<1>().map(|[byte]| byte)
    }

    pub(super) fn u16(&mut self) -> Result<u16, &'static str> {
        self.array().map(u16::from_le_bytes)
    }

    pub(super) fn u32(&mut self) -> Result<u32, &'static str> {
        self.array().map(u32::from_le_bytes)
    }

    pub(super) fn seat(&mut self) -> Result<Seat, &'static str> {
        let kind = match self.u8()? {
            0 => SeatKind::Empty,
            1 => SeatKind::Human,
            2 => SeatKind::Bot,
            _ => return Err("unknown seat kind"),
        };
        Ok(Seat { kind, peer: self.u32()? })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Said {
    Text { text: String, seconds: u16 },
    Error,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Notice {
    seq: u32,
    born: u32,
    to: Option<PlayerId>,
    said: Said,
}

impl Notice {
    fn encode(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.seq.to_le_bytes());
        out.push(self.to.unwrap_or(TO_EVERYONE));
        match &self.said {
            Said::Text { text, seconds } => {
                out.push(TEXT_TAG);
                out.extend_from_slice(&seconds.to_le_bytes());
                out.extend_from_slice(&(text.len() as u16).to_le_bytes());
                out.extend_from_slice(text.as_bytes());
            }
            Said::Error => out.push(SOUND_TAG),
        }
    }

    fn decode(reader: &mut Reader<'_>) -> Result<Notice, &'static str> {
        let seq = reader.u32()?;
        let to = Some(reader.u8()?).filter(|&to| to != TO_EVERYONE);
        let said = match reader.u8()? {
            TEXT_TAG => {
                let seconds = reader.u16()?;
                let len = usize::from(reader.u16()?);
                let text = std::str::from_utf8(reader.take(len)?).map_err(|_| "lobby text is not utf-8")?;
                Said::Text { text: text.to_owned(), seconds }
            }
            SOUND_TAG => Said::Error,
            _ => return Err("unknown lobby notice"),
        };
        Ok(Notice { seq, born: 0, to, said })
    }

    fn event(&self) -> Event {
        let seat = self.to.map(flow_seat);
        match &self.said {
            Said::Text { text, seconds } => Event::Message { to: seat.map_or(Audience::Everyone, Audience::Seat), text: text.clone(), seconds: i64::from(*seconds) },
            Said::Error => Event::Sound { name: ERROR_SOUND, seat: seat.unwrap_or(0) },
        }
    }
}

struct Switch {
    from: PlayerId,
    to: PlayerId,
    accepted: BTreeSet<PlayerId>,
    until: u32,
}

pub fn hero_index(pack: Pack, name: &str) -> Option<u8> {
    pack.roster().heroes.iter().position(|&hero| hero == name).map(|i| i as u8)
}

pub fn hero_at(pack: Pack, code: u8) -> Option<&'static str> {
    pack.roster().heroes.get(usize::from(code.checked_sub(1)?)).copied()
}

fn code_title(pack: Pack, code: u8) -> String {
    hero_at(pack, code).map_or_else(String::new, |kind| hero_title(pack, kind))
}

fn melee_flags(pack: Pack) -> &'static [u8] {
    match pack {
        Pack::Moba => MOBA_MELEE,
        Pack::Bota => BOTA_MELEE,
    }
}

fn tint(seat: PlayerId) -> String {
    format!("|cff{:06x}", seat_colours::colour_of(seat))
}

fn coloured(seat: PlayerId) -> String {
    format!("{}{}|r", tint(seat), seat_colours::name_of(seat))
}

fn place_of(seat: PlayerId) -> usize {
    place_in_team(seat).map_or(0, |(_, place)| place)
}

fn member_at(team: u8, index: i32) -> Option<PlayerId> {
    team_seats(team).get(usize::try_from(index).ok()?.checked_sub(1)?).copied()
}

fn rival_at(seat: PlayerId, index: i32) -> Option<PlayerId> {
    member_at(1 - modes::side_of_player(seat)?, index)
}

fn pair_key(a: u8, b: u8) -> (u8, u8) {
    (a.min(b), a.max(b))
}

fn draft_seed(calls: u32, clock: u32) -> u64 {
    let mut z = DRAFT_SEED.wrapping_add(u64::from(calls) << 32 | u64::from(clock)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn permits(pack: Pack, codes: &[&str], hero: usize, side: Option<u8>) -> bool {
    let Some(&name) = pack.roster().heroes.get(hero) else { return false };
    if codes.iter().all(|&code| code == "ap") && hero_sides::side_of(name).is_some_and(|wanted| side != Some(wanted)) {
        return false;
    }
    let group = ui_fill::hero_group(pack, name, None);
    let melee = melee_flags(pack)[hero] == b'1';
    let forbids = |code: &str, fits: bool| codes.contains(&code) && !fits;
    !(forbids("aa", group == 2) || forbids("ai", group == 3) || forbids("as", group == 1) || forbids("ro", !melee) || forbids("mo", melee))
}

fn conflict_text(why: &str) -> &'static str {
    match why {
        "captains" => "captains mode does not go with another chosen mode",
        _ => "the chosen modes do not go together",
    }
}

#[derive(Clone, Copy, Default)]
struct NumberRolls {
    uses: i64,
    ready_at: u32,
}

#[derive(bevy::prelude::Resource)]
pub struct Lobby {
    pub seats: [Seat; MAX_SEATS],
    pub server: bool,
    pub local_seat: Option<PlayerId>,
    pub started: bool,
    pub world_ready: bool,
    pub mode: u8,
    pub codes: Vec<&'static str>,
    pub calls: u32,
    pub debts: [u32; MAX_SEATS],
    pub outbox: Vec<Action>,
    pub drafting: bool,
    pub draft_clock: i64,
    pub turn: Option<PlayerId>,
    pub assigned: [u8; MAX_SEATS],
    pub ready: [bool; MAX_SEATS],
    pub offers: [[u8; OFFERS]; MAX_SEATS],
    pub chat_seq: u8,
    pub chat_from: u8,
    pub chat_phrase: u8,
    pub pending_claim: Option<PlayerId>,
    pub host_seen: bool,
    pub refused_host: Option<String>,
    pub refused_pack: Option<Pack>,
    pack: Pack,
    session: Option<Session>,
    clock: u32,
    pick_seed: i64,
    roll_rng: u64,
    first_claimer: Option<u32>,
    own_peer: Option<u32>,
    costs: BTreeMap<u32, u32>,
    swaps: BTreeMap<u32, BTreeSet<(u8, u8)>>,
    switch: Option<Switch>,
    roll_ready: BTreeMap<PlayerId, u32>,
    number_rolls: BTreeMap<u32, NumberRolls>,
    away: BTreeSet<u32>,
    kept_seats: BTreeMap<u32, (PlayerId, u8)>,
    notices: Vec<Notice>,
    notice_seq: u32,
    pending: Vec<Event>,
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
            codes: Vec::new(),
            calls: 0,
            debts: [0; MAX_SEATS],
            outbox: Vec::new(),
            drafting: false,
            draft_clock: 0,
            turn: None,
            assigned: [0; MAX_SEATS],
            ready: [false; MAX_SEATS],
            offers: [[0; OFFERS]; MAX_SEATS],
            chat_seq: 0,
            chat_from: 0,
            chat_phrase: 0,
            pending_claim: None,
            host_seen: false,
            refused_host: None,
            refused_pack: None,
            pack: Pack::Moba,
            session: None,
            clock: 0,
            pick_seed: FIRST_SEED,
            roll_rng: ROLL_SEED,
            first_claimer: None,
            own_peer: None,
            costs: BTreeMap::new(),
            swaps: BTreeMap::new(),
            switch: None,
            roll_ready: BTreeMap::new(),
            number_rolls: BTreeMap::new(),
            away: BTreeSet::new(),
            kept_seats: BTreeMap::new(),
            notices: Vec::new(),
            notice_seq: 0,
            pending: Vec::new(),
        }
    }

    pub fn is_server(&self) -> bool {
        self.server
    }

    pub fn pack(&self) -> Pack {
        self.pack
    }

    pub fn start_opens_the_match(&self) -> bool {
        self.local_seat.is_some() && !self.drafting && (Mode::of_codes(&self.codes) == Mode::Default || self.session.is_some())
    }

    pub fn play_pack(&mut self, pack: Pack) {
        self.pack = pack;
        self.assigned = [0; MAX_SEATS];
        self.ready = [false; MAX_SEATS];
        self.refused_host = None;
        self.refused_pack = None;
        self.drop_draft();
    }

    pub fn playing(mut self, pack: Pack) -> Self {
        self.play_pack(pack);
        self
    }

    pub fn mark_world_ready(&mut self) {
        self.world_ready = true;
    }

    pub fn act(&mut self, from: u32, action: Action) -> Result<(), &'static str> {
        if self.server {
            return self.apply(from, action);
        }
        if self.refused_host.is_some() && !matches!(action, Action::Claim(_)) {
            return Err(OTHER_PACK);
        }
        if action == Action::Leave {
            self.pending_claim = None;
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

    pub fn typed(&mut self, from: u32, text: &str) -> Result<(), &'static str> {
        let command = chat::parse(text).ok_or("unknown chat command")?;
        self.act(from, Action::Command(command))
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
        let held = self.human_seat_of(from);
        if let (Action::Claim(seat), Some(held)) = (action, held) {
            return if held == seat { Ok(()) } else { Err("this player already has a seat") };
        }
        if self.started {
            return Err("the match has started");
        }
        if !matches!(action, Action::Chat(_) | Action::Command(_)) {
            self.calls = self.calls.wrapping_add(1);
        }
        match (action, held) {
            (Action::Claim(seat), _) => self.claim(from, seat),
            (_, None) => Err("claim a seat first"),
            (Action::Mode(mode), Some(_)) => self.choose_draft(mode),
            (Action::Toggle(button), Some(_)) => self.toggle(button),
            (Action::FillBots, Some(_)) => self.fill_bots(),
            (Action::Remove(seat), Some(_)) => self.remove(seat),
            (Action::Start, Some(own)) => self.ask_to_start(from, own),
            (Action::Leave, Some(own)) => self.remove(own),
            (Action::Ready(ready), Some(own)) => {
                self.ready[usize::from(own)] = ready;
                Ok(())
            }
            (Action::Pick(hero), Some(own)) => self.pick(own, hero),
            (Action::Command(command), Some(own)) => self.command(from, own, command),
            (Action::Chat(phrase), Some(own)) => {
                if usize::from(phrase) >= CHAT_PHRASES.len() {
                    return Err("no such phrase");
                }
                self.chat_seq = self.chat_seq.wrapping_add(1);
                self.chat_from = own;
                self.chat_phrase = phrase + 1;
                Ok(())
            }
        }
    }

    fn claim(&mut self, from: u32, seat: PlayerId) -> Result<(), &'static str> {
        let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
        if slot.kind == SeatKind::Human {
            return Err("seat is taken");
        }
        if self.drafting {
            return Err(DRAFT_RUNNING);
        }
        *slot = Seat { kind: SeatKind::Human, peer: from };
        self.ready[usize::from(seat)] = false;
        if self.session.is_none() {
            self.assigned[usize::from(seat)] = 0;
        }
        self.kept_seats.remove(&from);
        if from == LOCAL_PEER {
            self.first_claimer = Some(from);
            self.local_seat = Some(seat);
        }
        self.first_claimer.get_or_insert(from);
        self.refresh_debts();
        Ok(())
    }

    fn choose_draft(&mut self, mode: u8) -> Result<(), &'static str> {
        let mode = Mode::from_code(mode);
        let others = self.codes.iter().copied().filter(|&code| Mode::of_codes(&[code]) == Mode::Default);
        let codes = match mode.game_mode() {
            Some(draft) => others.filter(|&code| modes::compatible(&[code, draft]).is_none()).chain([draft]).collect(),
            None => others.filter(|&code| code != "x").collect(),
        };
        self.set_modes(codes)
    }

    fn toggle(&mut self, button: u8) -> Result<(), &'static str> {
        let code = *modes::BUTTONS.get(usize::from(button)).ok_or("no such mode")?;
        let mut codes: Vec<&'static str> = self.codes.iter().copied().filter(|&held| held != code).collect();
        if codes.len() == self.codes.len() {
            codes.push(code);
        }
        self.set_modes(codes)
    }

    fn set_modes(&mut self, codes: Vec<&'static str>) -> Result<(), &'static str> {
        if self.drafting {
            return Err(DRAFT_RUNNING);
        }
        if let Some(why) = modes::compatible(&codes) {
            return Err(conflict_text(why));
        }
        self.codes = codes;
        self.mode = Mode::of_codes(&self.codes).code();
        self.ready = [false; MAX_SEATS];
        self.drop_draft();
        for seat in 0..MAX_SEATS {
            let allowed = self.assigned[seat].checked_sub(1).is_some_and(|hero| permits(self.pack, &self.codes, usize::from(hero), modes::side_of_player(seat as PlayerId)));
            if !allowed {
                self.assigned[seat] = 0;
            }
        }
        Ok(())
    }

    fn fill_bots(&mut self) -> Result<(), &'static str> {
        if self.drafting {
            return Err(DRAFT_RUNNING);
        }
        for seat in 0..MAX_SEATS as PlayerId {
            let at = usize::from(seat);
            if self.seats[at].kind == SeatKind::Empty {
                let hero = self.free_heroes(seat, None).first().copied();
                self.seats[at] = Seat { kind: SeatKind::Bot, peer: 0 };
                self.assigned[at] = hero.map_or(0, |hero| hero + 1);
            }
        }
        Ok(())
    }

    fn remove(&mut self, seat: PlayerId) -> Result<(), &'static str> {
        let slot = self.seats.get_mut(usize::from(seat)).ok_or("no such seat")?;
        if slot.kind == SeatKind::Empty {
            return Err("seat is already empty");
        }
        let gone = std::mem::replace(slot, Seat::EMPTY);
        if gone.kind == SeatKind::Human && self.first_claimer == Some(gone.peer) {
            self.first_claimer = self.seats.iter().find(|held| held.kind == SeatKind::Human).map(|held| held.peer);
        }
        if gone.kind == SeatKind::Human {
            self.kept_seats.remove(&gone.peer);
            if gone.peer == LOCAL_PEER {
                self.local_seat = None;
            }
        }
        self.assigned[usize::from(seat)] = 0;
        self.ready[usize::from(seat)] = false;
        self.refresh_debts();
        if self.drafting {
            if let Some(session) = self.session.as_mut() {
                session.enter(seat, Step::Held(Seat::EMPTY))?;
            }
            self.refresh_draft();
        }
        Ok(())
    }

    pub fn peer_gone(&mut self, peer: u32) {
        if !self.started {
            self.away.insert(peer);
            self.free_away_seats();
        }
    }

    pub fn peer_back(&mut self, peer: u32) {
        self.away.remove(&peer);
        if self.started || self.drafting || self.human_seat_of(peer).is_some() {
            return;
        }
        let Some((seat, hero)) = self.kept_seats.remove(&peer) else { return };
        if self.claim(peer, seat).is_ok() && hero != 0 {
            let _ = self.pick(seat, hero - 1);
        }
    }

    fn free_away_seats(&mut self) {
        if self.drafting {
            return;
        }
        for peer in std::mem::take(&mut self.away) {
            let Some(seat) = self.human_seat_of(peer) else { continue };
            let hero = self.hero_of(seat);
            if self.remove(seat).is_ok() {
                self.kept_seats.insert(peer, (seat, hero));
            }
        }
    }

    pub fn ready_players(&self) -> (usize, usize) {
        let humans = self.human_seats();
        (humans.iter().filter(|&&seat| self.ready[usize::from(seat)]).count(), humans.len())
    }

    fn ask_to_start(&mut self, from: u32, own: PlayerId) -> Result<(), &'static str> {
        let hosts = from == LOCAL_PEER || self.first_claimer == Some(from);
        let others_ready = self.human_seats().iter().all(|&seat| seat == own || self.ready[usize::from(seat)]);
        if !hosts && !others_ready {
            self.tell(own, NOT_READY, 10);
            return Err(NOT_READY);
        }
        self.start()
    }

    fn start(&mut self) -> Result<(), &'static str> {
        if !self.world_ready {
            return Err("the world is not ready");
        }
        if self.drafting {
            return Err(DRAFT_RUNNING);
        }
        if Mode::of_codes(&self.codes) != Mode::Default && self.session.is_none() {
            return self.begin_draft();
        }
        self.settle_heroes();
        self.drop_draft();
        self.switch = None;
        self.started = true;
        Ok(())
    }

    fn pick(&mut self, seat: PlayerId, hero: u8) -> Result<(), &'static str> {
        if self.drafting {
            let session = self.session.as_mut().ok_or("no draft is running")?;
            if let Err(why) = session.enter(seat, Step::Press(hero)) {
                if self.local_seat != Some(seat) {
                    self.notice(Some(seat), Said::Error);
                }
                return Err(why);
            }
            self.refresh_draft();
            return Ok(());
        }
        let at = usize::from(seat);
        let hero = if hero == RANDOM_PICK { self.random_free(seat).ok_or("no hero is free")? } else { hero };
        if usize::from(hero) >= self.pack.roster().heroes.len() {
            return Err("no such hero");
        }
        if !permits(self.pack, &self.codes, usize::from(hero), modes::side_of_player(seat)) {
            return Err("the chosen modes do not allow this hero");
        }
        let taken = self.assigned.iter().enumerate().any(|(other, &code)| other != at && code == hero + 1);
        if taken && !self.duplicates() {
            return Err("another seat holds this hero");
        }
        self.assigned[at] = hero + 1;
        Ok(())
    }

    fn begin_draft(&mut self) -> Result<(), &'static str> {
        let session = Session::begin(self.pack, &self.codes, &self.seats, draft_seed(self.calls, self.clock)).ok_or("no draft for this mode")?;
        self.session = Some(session);
        self.drafting = true;
        self.refresh_draft();
        Ok(())
    }

    fn refresh_draft(&mut self) {
        let Some(session) = self.session.as_ref() else { return };
        self.drafting = !session.finished();
        self.assigned = session.assigned();
        self.derive_turns();
    }

    fn derive_turns(&mut self) {
        self.turn = None;
        self.offers = [[0; OFFERS]; MAX_SEATS];
        self.draft_clock = 0;
        let Some(session) = self.session.as_ref().filter(|_| self.drafting) else { return };
        self.turn = session.turn();
        self.draft_clock = i64::from(session.script().clock);
        for (seat, slots) in self.offers.iter_mut().enumerate() {
            for (slot, hero) in slots.iter_mut().zip(session.offers(seat as PlayerId)) {
                *slot = hero + 1;
            }
        }
    }

    fn drop_draft(&mut self) {
        if let Some(session) = self.session.take() {
            self.pending.extend(session.close());
        }
        self.drafting = false;
        self.derive_turns();
    }

    pub fn tick(&mut self) {
        if !self.server || self.started {
            return;
        }
        self.clock += 1;
        let clock = self.clock;
        self.notices.retain(|notice| clock - notice.born < NOTICE_TICKS);
        if self.switch.as_ref().is_some_and(|switch| clock >= switch.until) {
            self.switch = None;
            self.tell_all(format!("{WARN}Switch time has expired without enough votes|r"), SWITCH_SECONDS);
        }
        if let Some(session) = self.session.as_mut() {
            session.tick();
        }
        if self.drafting {
            self.refresh_draft();
        }
        self.free_away_seats();
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        let mut events = std::mem::take(&mut self.pending);
        if let Some(session) = self.session.as_mut() {
            events.extend(session.take_events());
        }
        events.retain(|event| reaches(event, self.local_seat));
        events
    }

    pub fn pickable(&self, seat: PlayerId) -> Vec<u8> {
        match self.session.as_ref().filter(|_| self.drafting) {
            Some(session) => session.offers(seat),
            None => self.free_heroes(seat, None),
        }
    }

    pub fn debt_list(&self) -> Vec<(PlayerId, i64)> {
        self.debts.iter().enumerate().filter(|(_, gold)| **gold > 0).map(|(seat, &gold)| (seat as PlayerId, i64::from(gold))).collect()
    }

    fn on(&self, code: &str) -> bool {
        self.codes.contains(&code)
    }

    fn duplicates(&self) -> bool {
        self.on("du") || self.on("sh")
    }

    fn free_heroes(&self, seat: PlayerId, group: Option<u8>) -> Vec<u8> {
        let side = modes::side_of_player(seat);
        let heroes = self.pack.roster().heroes;
        (0..heroes.len())
            .filter(|&hero| self.duplicates() || !self.assigned.contains(&(hero as u8 + 1)))
            .filter(|&hero| group.is_none_or(|wanted| ui_fill::hero_group(self.pack, heroes[hero], None) == wanted))
            .filter(|&hero| permits(self.pack, &self.codes, hero, side))
            .map(|hero| hero as u8)
            .collect()
    }

    fn draw(&mut self, from: &[u8]) -> Option<u8> {
        if from.is_empty() {
            return None;
        }
        self.pick_seed = self.pick_seed.wrapping_mul(1_103_515_245).wrapping_add(12_345).rem_euclid(1 << 31);
        from.get((self.pick_seed >> 16).rem_euclid(from.len() as i64) as usize).copied()
    }

    fn random_free(&mut self, seat: PlayerId) -> Option<u8> {
        let free = self.free_heroes(seat, None);
        self.draw(&free)
    }

    fn settle_heroes(&mut self) {
        self.pick_seed = FIRST_SEED + i64::from(self.calls) * SEED_STEP;
        let seated = self.seated_list();
        let pool: Vec<u8> = (0..self.pack.roster().heroes.len()).filter(|&hero| permits(self.pack, &self.codes, hero, None)).map(|hero| hero as u8).collect();
        if self.on("sh") {
            let host_choice = seated
                .iter()
                .map(|&seat| usize::from(seat))
                .rfind(|&at| self.seats[at].kind == SeatKind::Human && Some(self.seats[at].peer) == self.first_claimer && self.assigned[at] != 0)
                .map(|at| self.assigned[at]);
            if let Some(code) = host_choice.or_else(|| self.draw(&pool).map(|hero| hero + 1)) {
                for &seat in &seated {
                    self.assigned[usize::from(seat)] = code;
                }
            }
        } else if self.on("ar") {
            self.assigned = [0; MAX_SEATS];
            for &seat in &seated {
                let free: Vec<u8> = pool.iter().copied().filter(|&hero| !self.assigned.contains(&(hero + 1))).collect();
                let hero = self.draw(if free.is_empty() { &pool } else { &free });
                self.assigned[usize::from(seat)] = hero.map_or(0, |hero| hero + 1);
            }
        }
        for seat in seated {
            if self.assigned[usize::from(seat)] == 0 {
                let hero = self.random_free(seat).or_else(|| self.draw(&pool));
                self.assigned[usize::from(seat)] = hero.map_or(0, |hero| hero + 1);
            }
        }
    }

    fn refresh_debts(&mut self) {
        for (debt, seat) in self.debts.iter_mut().zip(&self.seats) {
            *debt = if seat.kind == SeatKind::Human { self.costs.get(&seat.peer).copied().unwrap_or(0) } else { 0 };
        }
    }

    fn charge(&mut self, peer: u32, gold: u32) {
        let owed = self.costs.entry(peer).or_insert(0);
        *owed = owed.saturating_add(gold);
        self.refresh_debts();
    }

    fn notice(&mut self, to: Option<PlayerId>, said: Said) {
        self.notice_seq = self.notice_seq.wrapping_add(1);
        let notice = Notice { seq: self.notice_seq, born: self.clock, to, said };
        self.pending.push(notice.event());
        self.notices.push(notice);
        if self.notices.len() > MAX_NOTICES {
            self.notices.remove(0);
        }
    }

    fn tell(&mut self, seat: PlayerId, text: impl Into<String>, seconds: u16) {
        self.notice(Some(seat), Said::Text { text: text.into(), seconds });
    }

    fn tell_all(&mut self, text: impl Into<String>, seconds: u16) {
        self.notice(None, Said::Text { text: text.into(), seconds });
    }

    fn command(&mut self, from: u32, seat: PlayerId, command: ChatCommand) -> Result<(), &'static str> {
        match command {
            ChatCommand::Random(kind) => self.random_command(from, seat, kind),
            ChatCommand::Repick => self.repick(from, seat),
            ChatCommand::RollHero => self.roll_hero(seat),
            ChatCommand::Roll(top) => self.roll_number(from, seat, i64::from(top)),
            ChatCommand::SwapList | ChatCommand::Swap(_) | ChatCommand::SwapAll | ChatCommand::SwapCancel => self.swap(from, seat, command),
            ChatCommand::SwitchList | ChatCommand::Switch(_) | ChatCommand::SwitchAccept | ChatCommand::SwitchReject => self.switch_command(seat, command),
            _ => return Err("this command works once the match has started"),
        }
        Ok(())
    }

    fn random_command(&mut self, from: u32, seat: PlayerId, kind: i32) {
        let group = u8::try_from(kind).ok().filter(|group| (1..=3).contains(group));
        let picked_for_them = PICKED_FOR_THE_PLAYER.iter().any(|code| self.on(code));
        let refused = self.assigned[usize::from(seat)] != 0 || picked_for_them || self.costs.contains_key(&from);
        let pool = if refused { Vec::new() } else { self.free_heroes(seat, group) };
        let Some(hero) = self.draw(&pool) else {
            return self.tell(seat, "You cannot be assigned a random hero.", 10);
        };
        self.tell(seat, "You will be given a random hero soon.", 10);
        self.assigned[usize::from(seat)] = hero + 1;
        self.charge(from, if group.is_none() { RANDOM_COST } else { RANDOM_ATTRIBUTE_COST });
    }

    fn repick(&mut self, from: u32, seat: PlayerId) {
        if self.drafting {
            return self.tell(seat, "Repicking has been disabled by the host", 10);
        }
        if self.assigned[usize::from(seat)] == 0 {
            return;
        }
        if self.session.as_ref().is_some_and(Session::repick_closed) {
            return self.tell(seat, "Too late to repick", 10);
        }
        self.assigned[usize::from(seat)] = 0;
        self.charge(from, REPICK_COST);
        self.tell(seat, "You can now pick a new hero", 60);
    }

    fn roll_hero(&mut self, seat: PlayerId) {
        if self.roll_ready.get(&seat).is_some_and(|&ready| ready > self.clock) {
            return self.tell(seat, chat::SPAM, 10);
        }
        self.roll_ready.insert(seat, self.clock + ROLL_GAP_TICKS);
        let heroes = self.pack.roster().heroes;
        let hero = heroes[rand_below(&mut self.roll_rng, heroes.len() as u32) as usize];
        self.tell(seat, format!("You randomly rolled {}", hero_title(self.pack, hero)), 10);
    }

    fn roll_number(&mut self, from: u32, seat: PlayerId, wanted: i64) {
        let mut rolls = self.number_rolls.get(&from).copied().unwrap_or_default();
        if rolls.ready_at > self.clock {
            return self.tell(seat, chat::SPAM, 10);
        }
        rolls = NumberRolls { uses: rolls.uses + 1, ready_at: self.clock + ROLL_GAP_TICKS };
        self.number_rolls.insert(from, rolls);
        if rolls.uses > chat::ROLL_USES {
            return self.tell(seat, chat::ROLLS_SPENT, 10);
        }
        let top = if wanted == 0 { chat::ROLL_DEFAULT } else { wanted };
        if !(1..=chat::ROLL_MAX).contains(&top) {
            return self.tell(seat, chat::ROLL_RANGE, 10);
        }
        let value = 1 + rand_below(&mut self.roll_rng, top as u32);
        self.tell_all(format!("{} has rolled {value} out of {top}", seat_colours::name_of(seat)), 5);
    }

    fn hero_of(&self, seat: PlayerId) -> u8 {
        self.assigned.get(usize::from(seat)).copied().unwrap_or(0)
    }

    fn swap_partners(&self, seat: PlayerId) -> Vec<PlayerId> {
        let team = modes::side_of_player(seat).map_or_else(Vec::new, team_seats);
        team.into_iter().filter(|&ally| ally != seat && self.seats[usize::from(ally)].kind != SeatKind::Empty && self.hero_of(ally) != 0).collect()
    }

    fn has_requested(&self, seat: PlayerId, pair: (u8, u8)) -> bool {
        let held = self.seats[usize::from(seat)];
        held.kind == SeatKind::Human && self.swaps.get(&held.peer).is_some_and(|pairs| pairs.contains(&pair))
    }

    fn swap(&mut self, from: u32, seat: PlayerId, command: ChatCommand) {
        if self.drafting {
            return self.tell(seat, "-swaphero has been disabled.", 10);
        }
        if self.hero_of(seat) == 0 {
            return self.tell(seat, "You must have a living hero in order to swap with someone.", 10);
        }
        let partners = self.swap_partners(seat);
        if partners.is_empty() {
            return self.tell(seat, "No hero available to swap with.", 10);
        }
        match command {
            ChatCommand::SwapCancel => {
                self.swaps.remove(&from);
            }
            ChatCommand::SwapAll => {
                for ally in partners {
                    if self.request_swap(from, seat, ally, false) {
                        return;
                    }
                }
            }
            ChatCommand::Swap(index) => {
                let ally = modes::side_of_player(seat).and_then(|team| member_at(team, index));
                match ally.filter(|ally| partners.contains(ally)) {
                    Some(ally) => {
                        self.request_swap(from, seat, ally, true);
                    }
                    None => self.tell(seat, format!("{NOTICE}Invalid swap selection|r"), 2),
                }
            }
            _ => self.list_swaps(seat, &partners),
        }
    }

    fn list_swaps(&mut self, seat: PlayerId, partners: &[PlayerId]) {
        let own = self.hero_of(seat);
        let mut lines = vec![format!("{ASK}Swap Hero Options:|r"), " ".to_owned()];
        for &ally in partners {
            let hero = self.hero_of(ally);
            let tail = if self.has_requested(ally, pair_key(own, hero)) { format!(" {WARN}(Requested Swap With You)|r") } else { " ".to_owned() };
            lines.push(format!("{}{}|r - {ASK}{}|r{tail}", tint(ally), place_of(ally), code_title(self.pack, hero)));
        }
        lines.push(" ".to_owned());
        lines.push(format!("{ASK}Type|r {WARN}-swap #|r {ASK}to make a choice or -swapcancel to cancel swap requests|r"));
        lines.push(" ".to_owned());
        for line in lines {
            self.tell(seat, line, SWAP_LIST_SECONDS);
        }
    }

    fn request_swap(&mut self, from: u32, seat: PlayerId, ally: PlayerId, announce: bool) -> bool {
        let (own, other) = (self.hero_of(seat), self.hero_of(ally));
        let pair = pair_key(own, other);
        self.swaps.entry(from).or_default().insert(pair);
        if self.has_requested(ally, pair) {
            self.assigned.swap(usize::from(seat), usize::from(ally));
            self.swaps.remove(&from);
            self.swaps.remove(&self.seats[usize::from(ally)].peer);
            return true;
        }
        let ask = format!(
            "{}{}{}|r {ASK}wants to swap with you. Type|r {WARN}-swap {}|r {ASK}to accept|r",
            "\t".repeat(12),
            tint(seat),
            code_title(self.pack, own),
            place_of(seat)
        );
        for line in [" ".to_owned(), ask, " ".to_owned()] {
            self.tell(ally, line, SWAP_NOTICE_SECONDS);
        }
        if announce {
            let asked = format!("{ASK}You have requested to swap with |r{}{}|r", tint(ally), code_title(self.pack, other));
            for line in [" ".to_owned(), asked, " ".to_owned()] {
                self.tell(seat, line, SWAP_NOTICE_SECONDS);
            }
        }
        false
    }

    fn human_seats(&self) -> Vec<PlayerId> {
        (0..MAX_SEATS as PlayerId).filter(|&seat| self.seats[usize::from(seat)].kind == SeatKind::Human).collect()
    }

    fn switch_command(&mut self, seat: PlayerId, command: ChatCommand) {
        if !self.on("so") {
            return self.tell(seat, "-switch has been disabled for this game.", 10);
        }
        let running = self.switch.is_some();
        match command {
            ChatCommand::SwitchAccept if running => self.accept_switch(seat),
            ChatCommand::SwitchReject if running => {
                self.switch = None;
                self.tell_all(format!("{} {WARN}has rejected the switch offer.", coloured(seat)), SWITCH_SECONDS);
            }
            ChatCommand::SwitchList if !running => self.list_switches(seat),
            ChatCommand::Switch(index) if !running => {
                if let Some(rival) = rival_at(seat, index) {
                    self.request_switch(seat, rival);
                }
            }
            _ => {}
        }
    }

    fn list_switches(&mut self, seat: PlayerId) {
        for index in 1..=TEAM_SEATS as i32 {
            let Some(rival) = rival_at(seat, index) else { continue };
            let hero = self.hero_of(rival);
            let held = if hero == 0 { String::new() } else { format!(" ({})", code_title(self.pack, hero)) };
            self.tell(seat, format!("Type{PICK} -switch {index}|r to switch with {}{held}|r ", coloured(rival)), 15);
        }
    }

    fn request_switch(&mut self, seat: PlayerId, rival: PlayerId) {
        self.switch = Some(Switch { from: seat, to: rival, accepted: BTreeSet::from([seat]), until: self.clock + SWITCH_VOTE_TICKS });
        let (own, other) = (coloured(seat), coloured(rival));
        let ask = format!("{PICK}Type|r {WARN}-switch accept|r {PICK}or|r {WARN}-ok|r {PICK}to allow|r {own} {PICK}to switch with|r {other}");
        let veto = format!("{PICK}If you want veto this, type |r{WARN}-no|r");
        for voter in self.human_seats() {
            if voter != seat {
                self.tell(voter, ask.clone(), SWITCH_SECONDS);
                self.tell(voter, veto.clone(), SWITCH_SECONDS);
            }
        }
        self.tell(seat, format!("{PICK}You have requested to switch places with|r {other}"), SWITCH_SECONDS);
    }

    fn accept_switch(&mut self, seat: PlayerId) {
        let humans = self.human_seats();
        let Some(switch) = self.switch.as_mut() else { return };
        if !switch.accepted.insert(seat) {
            return;
        }
        let total = humans.len();
        let accepted = humans.iter().filter(|voter| switch.accepted.contains(voter)).count();
        let (from, to) = (switch.from, switch.to);
        self.tell_all(format!("{}{PICK} has accepted the switch offer|r ({accepted}/{total})", coloured(seat)), SWITCH_SECONDS);
        if total - accepted < 2 && accepted >= total / 2 && (total != 2 || accepted > 1) {
            self.switch = None;
            self.exchange_seats(from, to);
            self.tell_all(" ", SWITCH_SECONDS);
            self.tell_all(format!("{PICK}The switch process between|r {} {PICK}and|r {} {PICK}has been completed successfully|r", coloured(from), coloured(to)), SWITCH_SECONDS);
            self.tell_all(" ", SWITCH_SECONDS);
        }
    }

    fn exchange_seats(&mut self, a: PlayerId, b: PlayerId) {
        self.seats.swap(usize::from(a), usize::from(b));
        self.assigned.swap(usize::from(a), usize::from(b));
        self.ready.swap(usize::from(a), usize::from(b));
        self.local_seat = self.local_seat.map(|seat| match seat {
            seat if seat == a => b,
            seat if seat == b => a,
            seat => seat,
        });
        self.refresh_debts();
        if self.drafting {
            if let Some(session) = self.session.as_mut() {
                let _ = session.enter(a, Step::Exchange(b));
            }
            self.refresh_draft();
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
        let mut out = vec![MAX_SEATS as u8, self.pack.code()];
        for &seat in &self.seats {
            put_seat(&mut out, seat);
        }
        out.extend_from_slice(&[u8::from(self.started), u8::from(self.drafting)]);
        out.extend_from_slice(&self.assigned);
        out.extend(self.ready.map(u8::from));
        out.extend_from_slice(&[self.chat_from, self.chat_phrase, self.chat_seq]);
        out.push(self.codes.len() as u8);
        out.extend(self.codes.iter().filter_map(|&code| modes::BUTTONS.iter().position(|&button| button == code)).map(|button| button as u8));
        out.extend_from_slice(&self.calls.to_le_bytes());
        for debt in &self.debts {
            out.extend_from_slice(&debt.to_le_bytes());
        }
        out.extend_from_slice(&self.notice_seq.to_le_bytes());
        out.push(self.notices.len() as u8);
        for notice in &self.notices {
            notice.encode(&mut out);
        }
        out.push(u8::from(self.session.is_some()));
        if let Some(session) = &self.session {
            session.script().encode(&mut out);
        }
        out
    }

    pub fn adopt(&mut self, body: &[u8]) -> Result<(), &'static str> {
        let mut reader = Reader::new(body);
        if usize::from(reader.u8()?) != MAX_SEATS {
            return Err(FRAME_SHAPE);
        }
        let pack = reader.u8()?;
        if pack != self.pack.code() {
            return Err(self.refuse_host(pack));
        }
        let mut seats = [Seat::EMPTY; MAX_SEATS];
        for slot in &mut seats {
            *slot = reader.seat()?;
        }
        let (started, drafting) = (reader.u8()? != 0, reader.u8()? != 0);
        let assigned: [u8; MAX_SEATS] = reader.array()?;
        if assigned.iter().any(|&code| usize::from(code) > self.pack.roster().heroes.len()) {
            return Err("the lobby names a hero outside the hero list");
        }
        let ready: [u8; MAX_SEATS] = reader.array()?;
        let [chat_from, chat_phrase, chat_seq] = reader.array()?;
        let mut codes = Vec::new();
        for _ in 0..reader.u8()? {
            codes.push(*modes::BUTTONS.get(usize::from(reader.u8()?)).ok_or("unknown game mode")?);
        }
        let calls = reader.u32()?;
        let mut debts = [0; MAX_SEATS];
        for debt in &mut debts {
            *debt = reader.u32()?;
        }
        let notice_seq = reader.u32()?;
        let mut notices = Vec::new();
        for _ in 0..reader.u8()? {
            notices.push(Notice::decode(&mut reader)?);
        }
        let script = if reader.u8()? != 0 { Some(Script::decode(&mut reader, self.pack, &codes)?) } else { None };
        if !reader.left.is_empty() {
            return Err(FRAME_SHAPE);
        }

        self.refused_host = None;
        self.refused_pack = None;
        self.seats = seats;
        self.started = started;
        self.drafting = drafting;
        self.assigned = assigned;
        self.ready = ready.map(|byte| byte != 0);
        (self.chat_from, self.chat_phrase, self.chat_seq) = (chat_from, chat_phrase, chat_seq);
        self.mode = Mode::of_codes(&codes).code();
        self.codes = codes;
        self.calls = calls;
        self.debts = debts;
        self.hear(notices, notice_seq);
        self.host_seen = true;
        self.settle_claim();
        self.follow_draft(script)
    }

    fn refuse_host(&mut self, theirs: u8) -> &'static str {
        self.refused_pack = Pack::from_code(theirs);
        let theirs = self.refused_pack.map_or("another game", Pack::title);
        let text = format!("This room plays {theirs} and this page plays {}. Their hero lists differ, so this page cannot join the room.", self.pack.title());
        if self.refused_host.as_ref() != Some(&text) {
            self.pending.push(Event::Message { to: Audience::Everyone, text: text.clone(), seconds: REFUSED_HOST_SECONDS });
            self.refused_host = Some(text);
        }
        self.outbox.clear();
        if self.host_seen && !self.started {
            self.host_seen = false;
            self.seats = [Seat::EMPTY; MAX_SEATS];
            self.assigned = [0; MAX_SEATS];
            self.ready = [false; MAX_SEATS];
            self.drop_draft();
        }
        OTHER_PACK
    }

    fn hear(&mut self, notices: Vec<Notice>, latest: u32) {
        if self.host_seen {
            let heard = self.notice_seq;
            self.pending.extend(notices.iter().filter(|notice| notice.seq > heard).map(Notice::event));
        }
        self.notice_seq = latest;
    }

    pub fn set_own_peer(&mut self, peer: u32) {
        self.own_peer = Some(peer);
        if let Some(seat) = self.human_seat_of(peer) {
            self.local_seat = Some(seat);
        }
    }

    pub fn open_engine(&self, engine: &mut dyn Engine) -> Result<(), &'static str> {
        if Pack::of_roster(engine.roster()) != self.pack {
            return Err(OTHER_ENGINE);
        }
        let opened = engine.open_match(&self.codes, i64::from(self.calls), &self.debt_list());
        let computers: Vec<PlayerId> = (0..MAX_SEATS as PlayerId).filter(|&seat| self.seats[usize::from(seat)].kind != SeatKind::Human).collect();
        engine.seat_computers(&computers);
        if self.assigned.iter().any(|&code| code != 0) {
            for (seat, &code) in self.assigned.iter().enumerate() {
                if let Some(hero) = hero_at(self.pack, code) {
                    engine.seat_hero(seat as PlayerId, hero);
                }
            }
        } else {
            engine.draft_heroes(&self.seated_list());
        }
        opened
    }

    fn settle_claim(&mut self) {
        if let Some(seat) = self.pending_claim {
            let held = self.seats.get(usize::from(seat)).copied().unwrap_or(Seat::EMPTY);
            let human = held.kind == SeatKind::Human;
            let own = self.own_peer.is_none_or(|peer| peer == held.peer);
            let settled = self.own_peer.and_then(|peer| self.human_seat_of(peer));
            if human && own {
                self.pending_claim = None;
                self.own_peer = Some(held.peer);
            } else if human || settled.is_some() || self.started {
                self.pending_claim = None;
                self.local_seat = settled;
            } else {
                self.outbox.push(Action::Claim(seat));
            }
        }
        if let Some(own) = self.own_peer {
            let settled = self.human_seat_of(own);
            if settled.is_some() || self.pending_claim.is_none() {
                self.local_seat = settled;
            }
        }
    }

    fn follow_draft(&mut self, script: Option<Script>) -> Result<(), &'static str> {
        let Some(script) = script else {
            if let Some(session) = self.session.take() {
                self.pending.extend(session.close());
            }
            self.derive_turns();
            return Ok(());
        };
        let session = Session::follow(self.session.take(), &script)?;
        let same = session.finished() != self.drafting && (!self.drafting || session.assigned() == self.assigned);
        self.session = Some(session);
        self.derive_turns();
        if same { Ok(()) } else { Err("the draft replay differs from the host") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::action::{self, RuleAction};
    use crate::games::moba::game::ticks_of;
    use crate::games::moba::leave::RETURN_WITHIN_S;
    use crate::games::moba::live::MobaEngine;
    use crate::games::moba::units::fixture;
    use crate::games::moba::witness;
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;

    const HOST: u32 = 42;
    const FRIEND: u32 = 7;
    const RIVAL: u32 = 9;
    const LONGEST_DRAFT_TICKS: usize = 40 * 60 * 16;

    fn server_with_seat(peer: u32, seat: PlayerId) -> Lobby {
        let mut server = Lobby::server();
        server.act(peer, Action::Claim(seat)).unwrap();
        server
    }

    fn ready_host(seats: &[(u32, PlayerId)]) -> Lobby {
        let mut host = Lobby::server();
        for &(peer, seat) in seats {
            host.act(peer, Action::Claim(seat)).unwrap();
        }
        host.mark_world_ready();
        host
    }

    fn joined(host: &Lobby) -> Lobby {
        let mut client = Lobby::joiner().playing(host.pack());
        client.adopt(&host.encode()).unwrap();
        client
    }

    fn button(code: &str) -> Action {
        Action::Toggle(modes::BUTTONS.iter().position(|&held| held == code).expect("a mode button") as u8)
    }

    fn texts(lobby: &mut Lobby) -> Vec<String> {
        lobby
            .take_events()
            .into_iter()
            .filter_map(|event| match event {
                Event::Message { text, .. } => Some(text),
                _ => None,
            })
            .collect()
    }

    fn named(kind: &str) -> u8 {
        hero_index(Pack::Moba, kind).expect("a hero of the list")
    }

    #[test]
    fn a_joiner_claim_waits_for_the_host_and_clears_only_on_the_ack() {
        let mut joiner = Lobby::joiner();
        joiner.act(0, Action::Claim(1)).unwrap();
        assert!(joiner.take_outbox().is_empty(), "nothing is sent before the host is seen");
        joiner.adopt(&Lobby::server().encode()).unwrap();
        assert_eq!(joiner.take_outbox(), vec![Action::Claim(1)], "the first host state sends the claim");
        joiner.resend_claim();
        assert_eq!(joiner.take_outbox(), vec![Action::Claim(1)], "an unacked claim is sent again");
        joiner.adopt(&server_with_seat(FRIEND, 1).encode()).unwrap();
        assert_eq!(joiner.pending_claim, None, "the host showing the seat human is the ack");
        joiner.resend_claim();
        assert!(joiner.take_outbox().is_empty(), "an acked claim is not sent again");
    }

    #[test]
    fn a_claim_lost_to_another_player_does_not_take_over_their_seat() {
        let mut joiner = Lobby::joiner();
        joiner.set_own_peer(RIVAL);
        joiner.act(0, Action::Claim(1)).unwrap();
        joiner.local_seat = Some(1);
        joiner.adopt(&server_with_seat(FRIEND, 1).encode()).unwrap();
        assert_eq!((joiner.pending_claim, joiner.local_seat), (None, None));
        assert!(joiner.take_outbox().is_empty());
        let mut host = server_with_seat(FRIEND, 1);
        host.act(RIVAL, Action::Claim(3)).unwrap();
        joiner.adopt(&host.encode()).unwrap();
        assert_eq!(joiner.local_seat, Some(3), "a seat the host already keeps for this player is found again");
    }

    #[test]
    fn a_repeated_claim_for_the_same_seat_from_the_same_peer_is_accepted() {
        let mut server = server_with_seat(FRIEND, 1);
        assert!(server.act(FRIEND, Action::Claim(1)).is_ok());
        assert_eq!(server.seats[1].kind, SeatKind::Human);
        assert!(server.act(FRIEND, Action::Claim(2)).is_err(), "a second seat for the same player is refused");
    }

    #[test]
    fn a_joiner_relays_its_actions_and_does_not_apply_them() {
        let mut joiner = joined(&Lobby::server());
        joiner.act(RIVAL, Action::Claim(2)).unwrap();
        joiner.act(RIVAL, Action::Start).unwrap();
        joiner.typed(RIVAL, "-swap 2").unwrap();
        assert!(joiner.typed(RIVAL, "-nonsense").is_err());
        assert!(!joiner.started);
        assert_eq!(joiner.seats[2].kind, SeatKind::Empty);
        assert_eq!(joiner.take_outbox(), vec![Action::Claim(2), Action::Start, Action::Command(ChatCommand::Swap(2))]);
        assert!(joiner.receive(RIVAL, &[4]).is_err(), "only the server page applies actions");
    }

    #[test]
    fn the_server_applies_a_relayed_claim_from_the_sender_identity() {
        let mut server = Lobby::server();
        let mut joiner = joined(&server);
        joiner.act(RIVAL, Action::Claim(2)).unwrap();
        for action in joiner.take_outbox() {
            server.receive(RIVAL, &action.encode()).unwrap();
        }
        assert_eq!(server.human_seat_of(RIVAL), Some(2));
        assert!(server.is_server() && !joiner.is_server());
    }

    #[test]
    fn any_seated_joiner_can_fill_set_mode_remove_and_start_once_the_world_is_ready() {
        let mut server = server_with_seat(RIVAL, 2);
        server.act(RIVAL, Action::FillBots).unwrap();
        server.act(RIVAL, Action::Mode(0)).unwrap();
        assert_eq!(server.mode, 0);
        server.act(RIVAL, Action::Remove(4)).unwrap();
        assert_eq!(server.seats[4].kind, SeatKind::Empty);
        assert!(server.act(RIVAL, Action::Start).is_err(), "the world is not ready");
        server.mark_world_ready();
        server.act(RIVAL, Action::Start).unwrap();
        assert!(server.started);
        assert!(server.act(RIVAL, Action::FillBots).is_err(), "a started match changes no seat");
    }

    #[test]
    fn an_unseated_joiner_is_refused_and_one_seat_per_joiner() {
        let mut server = server_with_seat(RIVAL, 0);
        assert!(server.act(4, Action::FillBots).is_err());
        assert!(server.act(4, Action::Mode(1)).is_err());
        assert!(server.act(RIVAL, Action::Claim(1)).is_err(), "a second seat for one joiner is refused");
        assert!(server.act(4, Action::Claim(0)).is_err(), "a taken seat is refused");
        let refusal = server.act(4, Action::FillBots).unwrap_err();
        assert!(!refusal.contains("host"));
    }

    #[test]
    fn actions_encode_and_decode_and_unknown_bytes_are_refused() {
        let commands = [ChatCommand::Random(2), ChatCommand::Repick, ChatCommand::Swap(-3), ChatCommand::SwitchAccept].map(Action::Command);
        let plain = [Action::Claim(3), Action::Mode(2), Action::FillBots, Action::Remove(5), Action::Start, Action::Pick(7), Action::Chat(1), Action::Toggle(9), Action::Leave, Action::Ready(true), Action::Ready(false)];
        for action in plain.into_iter().chain(commands) {
            assert_eq!(Action::decode(&action.encode()), Ok(action));
        }
        assert!(Action::decode(&[99]).is_err());
        assert!(Action::decode(&[READY_CODE, 2]).is_err());
        assert!(Action::decode(&[8, u8::MAX, 0, 0, 0, 0]).is_err());
        assert!(Action::decode(&[]).is_err());
    }

    #[test]
    fn a_frame_cut_short_or_padded_is_refused_and_changes_nothing() {
        let mut host = ready_host(&[(HOST, 0)]);
        host.act(HOST, Action::Mode(3)).unwrap();
        host.act(HOST, Action::Start).unwrap();
        let whole = host.encode();
        let mut client = Lobby::joiner();
        for len in 0..whole.len() {
            assert!(client.adopt(&whole[..len]).is_err(), "{len} bytes");
        }
        let mut padded = whole.clone();
        padded.push(0);
        assert!(client.adopt(&padded).is_err());
        assert!(!client.host_seen && client.seats == Lobby::joiner().seats);
        client.adopt(&whole).unwrap();
        assert!(client.drafting);
    }

    #[test]
    fn a_chat_phrase_reaches_every_page_in_the_lobby_frame() {
        let mut host = server_with_seat(HOST, 2);
        host.act(HOST, Action::Chat(1)).unwrap();
        let client = joined(&host);
        assert_eq!(CHAT_PHRASES[usize::from(client.chat_phrase - 1)], "hi");
        assert_eq!((client.chat_from, client.chat_seq), (2, 1));
        assert!(host.act(HOST, Action::Chat(9)).is_err(), "an unknown phrase is refused");
        assert!(host.act(FRIEND, Action::Chat(0)).is_err(), "an unseated page cannot speak");
    }

    #[test]
    fn every_peer_reaches_the_hosts_draft_and_the_match_waits_for_a_second_start() {
        for (pack, mode) in [Pack::Moba, Pack::Bota].into_iter().flat_map(|pack| (1..=5).map(move |mode| (pack, mode))) {
            let mut host = ready_host(&[(HOST, 0), (RIVAL, 1)]).playing(pack);
            host.act(HOST, Action::FillBots).unwrap();
            host.act(HOST, Action::Mode(mode)).unwrap();
            host.act(HOST, Action::Start).unwrap();
            assert!(host.drafting && !host.started);
            assert!(host.act(HOST, Action::Mode(0)).is_err(), "modes are fixed while the draft runs");
            let mut client = joined(&host);
            for tick in 0..LONGEST_DRAFT_TICKS {
                if !host.drafting {
                    break;
                }
                host.tick();
                for (peer, seat) in [(HOST, 0), (RIVAL, 1)] {
                    if tick % 9 == 0 {
                        if let Some(&hero) = host.pickable(seat).first() {
                            let _ = host.act(peer, Action::Pick(hero));
                        }
                    }
                }
                if tick % 10 == 0 {
                    client.adopt(&host.encode()).unwrap();
                    assert_eq!((client.turn, client.offers, client.assigned), (host.turn, host.offers, host.assigned), "mode {mode} at tick {tick}");
                    assert_eq!(client.pickable(1), host.pickable(1));
                }
            }
            assert!(!host.drafting && !host.started, "mode {mode} settles and leaves the lobby open");
            host.act(HOST, Action::Start).unwrap();
            client.adopt(&host.encode()).unwrap();
            assert!(client.started && !client.drafting);
            assert_eq!(client.assigned, host.assigned);
            let mut heroes = client.assigned.to_vec();
            heroes.sort_unstable();
            heroes.dedup();
            assert!(heroes.len() == MAX_SEATS && heroes[0] != 0, "mode {mode} gives ten heroes");
            assert!(heroes.iter().all(|&code| hero_at(pack, code).is_some()), "{pack:?} mode {mode} gives a hero outside its list: {heroes:?}");
        }
    }

    #[test]
    fn a_refused_draft_pick_sounds_only_on_the_page_that_pressed() {
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 5)]);
        host.local_seat = Some(0);
        host.act(HOST, Action::Mode(3)).unwrap();
        host.act(HOST, Action::Start).unwrap();
        let mut client = joined(&host);
        client.local_seat = Some(5);
        client.take_events();
        host.take_events();
        assert_eq!(host.act(RIVAL, Action::Pick(0)), Err("draft-wait"));
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.take_events(), vec![Event::Sound { name: ERROR_SOUND, seat: flow_seat(5) }]);
        assert!(host.take_events().is_empty());
    }

    #[test]
    fn the_chosen_modes_and_debts_reach_every_peer_in_the_same_order() {
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 5)]);
        for code in ["em", "so", "fr"] {
            host.act(RIVAL, button(code)).unwrap();
        }
        host.act(HOST, button("so")).unwrap();
        host.act(RIVAL, Action::Command(ChatCommand::Random(1))).unwrap();
        host.act(HOST, Action::Start).unwrap();
        let client = joined(&host);
        assert_eq!(client.codes, ["em", "fr"]);
        assert_eq!((client.calls, client.debt_list()), (host.calls, vec![(5, 100)]));
        assert!(client.started && client.assigned == host.assigned);
    }

    #[test]
    fn modes_that_do_not_go_together_are_refused_and_a_draft_mode_replaces_what_it_excludes() {
        let mut host = ready_host(&[(HOST, 0)]);
        host.act(HOST, button("aa")).unwrap();
        assert!(host.act(HOST, button("as")).is_err());
        assert!(host.act(HOST, button("x")).is_err());
        assert_eq!(host.codes, ["aa"]);
        host.act(HOST, button("so")).unwrap();
        host.act(HOST, Action::Mode(5)).unwrap();
        assert_eq!((host.codes.clone(), host.mode), (vec!["so", "cd"], 5));
        host.act(HOST, button("x")).unwrap();
        host.act(HOST, Action::Mode(1)).unwrap();
        assert_eq!((host.codes.clone(), host.mode), (vec!["so", "rd"], 1));
        host.act(HOST, Action::Mode(0)).unwrap();
        assert_eq!((host.codes.clone(), host.mode), (vec!["so"], 0));
    }

    #[test]
    fn a_pick_must_fit_the_modes_and_be_free() {
        let mut host = ready_host(&[(HOST, 0), (FRIEND, 1)]);
        host.act(HOST, Action::Pick(named("axe"))).unwrap();
        assert!(host.act(FRIEND, Action::Pick(named("axe"))).is_err(), "a hero is held once");
        host.act(HOST, button("ro")).unwrap();
        assert_eq!(host.assigned[0], 0, "a mode that forbids the hero takes it back");
        assert!(host.act(HOST, Action::Pick(named("axe"))).is_err());
        host.act(HOST, button("du")).unwrap();
        host.act(HOST, Action::Pick(named("sniper"))).unwrap();
        host.act(FRIEND, Action::Pick(named("sniper"))).unwrap();
        assert!(host.act(HOST, Action::Pick(HEROES.len() as u8)).is_err());
        host.act(HOST, Action::Pick(RANDOM_PICK)).unwrap();
        assert_ne!(host.assigned[0], 0);
    }

    #[test]
    fn all_random_gives_different_heroes_and_same_hero_gives_the_first_players_choice() {
        let mut host = ready_host(&[(HOST, 3)]);
        host.act(HOST, Action::FillBots).unwrap();
        host.act(HOST, button("ar")).unwrap();
        host.act(HOST, button("du")).unwrap();
        host.act(HOST, Action::Start).unwrap();
        assert_eq!(host.assigned.iter().collect::<BTreeSet<_>>().len(), MAX_SEATS);
        let mut same = ready_host(&[(HOST, 3)]);
        same.act(HOST, Action::FillBots).unwrap();
        same.act(HOST, button("sh")).unwrap();
        same.act(HOST, Action::Pick(named("lina"))).unwrap();
        same.act(HOST, Action::Start).unwrap();
        assert_eq!(same.assigned, [named("lina") + 1; MAX_SEATS]);
    }

    #[test]
    fn a_random_hero_costs_fifty_or_a_hundred_with_an_attribute_and_is_given_once() {
        let mut host = ready_host(&[(HOST, 0), (FRIEND, 1)]);
        host.local_seat = Some(0);
        host.typed(HOST, "-random").unwrap();
        host.typed(FRIEND, "-random agi").unwrap();
        assert_eq!(host.debts[..2], [50, 100]);
        assert_eq!(ui_fill::hero_group(Pack::Moba, HEROES[usize::from(host.assigned[1] - 1)], None), 2);
        let given = host.assigned[0];
        host.typed(HOST, "-random").unwrap();
        assert_eq!((host.assigned[0], host.debts[0]), (given, 50));
        assert_eq!(texts(&mut host), ["You will be given a random hero soon.", "You cannot be assigned a random hero."]);
    }

    #[test]
    fn a_repick_costs_a_hundred_and_fifty_and_closes_twenty_seconds_after_a_draft() {
        let mut host = ready_host(&[(HOST, 0)]);
        host.local_seat = Some(0);
        host.typed(HOST, "-repick").unwrap();
        assert_eq!(host.debts[0], 0, "nothing to give back");
        host.typed(HOST, "-random").unwrap();
        host.typed(HOST, "-repick").unwrap();
        assert_eq!((host.assigned[0], host.debts[0]), (0, 200));
        host.act(HOST, Action::Mode(2)).unwrap();
        host.act(HOST, Action::Start).unwrap();
        texts(&mut host);
        host.typed(HOST, "-repick").unwrap();
        assert!(texts(&mut host).contains(&"Repicking has been disabled by the host".to_owned()));
        let offered = host.offers[0][0] - 1;
        host.act(HOST, Action::Pick(offered)).unwrap();
        assert!(!host.drafting, "the only seat has picked");
        host.typed(HOST, "-repick").unwrap();
        assert_eq!((host.assigned[0], host.debts[0]), (0, 350));
        host.act(HOST, Action::Pick(offered)).unwrap();
        for _ in 0..20 * TICKS {
            host.tick();
        }
        texts(&mut host);
        host.typed(HOST, "-repick").unwrap();
        assert_eq!(texts(&mut host), ["Too late to repick"]);
        assert_eq!((host.assigned[0], host.debts[0]), (offered + 1, 350));
    }

    #[test]
    fn two_teammates_swap_heroes_when_both_ask() {
        let mut host = ready_host(&[(HOST, 0), (FRIEND, 2), (RIVAL, 5)]);
        host.local_seat = Some(2);
        host.typed(HOST, "-swap 2").unwrap();
        assert!(texts(&mut host).is_empty(), "the refusal goes to the asker");
        for (peer, kind) in [(HOST, "axe"), (FRIEND, "lina"), (RIVAL, "sniper")] {
            host.act(peer, Action::Pick(named(kind))).unwrap();
        }
        host.typed(HOST, "-swap 2").unwrap();
        assert_eq!(host.assigned[0], named("axe") + 1, "one side alone changes nothing");
        assert!(texts(&mut host)[1].contains("-swap 1|r"));
        host.typed(FRIEND, "-swap").unwrap();
        assert!(texts(&mut host).iter().any(|line| line.contains("(Requested Swap With You)")));
        host.typed(HOST, "-swapcancel").unwrap();
        host.typed(FRIEND, "-swap 1").unwrap();
        assert_eq!(host.assigned[0], named("axe") + 1, "a cancelled request does not count");
        host.typed(HOST, "-swapall").unwrap();
        assert_eq!((host.assigned[0], host.assigned[2]), (named("lina") + 1, named("axe") + 1));
        texts(&mut host);
        host.typed(FRIEND, "-swap 6").unwrap();
        assert_eq!(texts(&mut host), ["|cffffcc00Invalid swap selection|r"]);
        host.typed(RIVAL, "-swapall").unwrap();
        assert_eq!(host.assigned[5], named("sniper") + 1);
    }

    #[test]
    fn a_switch_needs_its_mode_and_the_votes_and_then_moves_the_players() {
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 1)]);
        host.local_seat = Some(0);
        host.typed(HOST, "-switch 1").unwrap();
        assert_eq!(texts(&mut host), ["-switch has been disabled for this game."]);
        host.act(HOST, button("so")).unwrap();
        host.typed(HOST, "-random").unwrap();
        let hero = host.assigned[0];
        let mut client = joined(&host);
        client.act(RIVAL, Action::Claim(1)).unwrap();
        client.adopt(&host.encode()).unwrap();
        host.typed(HOST, "-switch 1").unwrap();
        assert_eq!(host.human_seat_of(HOST), Some(0));
        host.typed(RIVAL, "-ok").unwrap();
        assert_eq!((host.human_seat_of(HOST), host.human_seat_of(RIVAL)), (Some(1), Some(0)));
        assert_eq!((host.assigned[1], host.debts[1], host.local_seat), (hero, 50, Some(1)));
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.local_seat, Some(0), "a joiner follows its own seat");
    }

    #[test]
    fn a_switch_vote_ends_on_a_refusal_and_after_a_minute() {
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 1)]);
        host.act(HOST, button("so")).unwrap();
        host.typed(HOST, "-switch 1").unwrap();
        host.typed(RIVAL, "-no").unwrap();
        host.typed(RIVAL, "-ok").unwrap();
        assert_eq!(host.human_seat_of(HOST), Some(0));
        host.typed(HOST, "-switch 1").unwrap();
        for _ in 0..SWITCH_VOTE_TICKS {
            host.tick();
        }
        assert!(texts(&mut host).last().is_some_and(|line| line.contains("Switch time has expired")));
        host.typed(RIVAL, "-ok").unwrap();
        assert_eq!(host.human_seat_of(HOST), Some(0));
    }

    #[test]
    fn a_hero_roll_waits_a_second_and_match_commands_wait_for_the_match() {
        let mut host = ready_host(&[(HOST, 0)]);
        host.local_seat = Some(0);
        host.typed(HOST, "-rollhero").unwrap();
        host.typed(HOST, "-rh").unwrap();
        let said = texts(&mut host);
        assert!(said[0].starts_with("You randomly rolled ") && said[1] == "Do not spam.");
        for _ in 0..ROLL_GAP_TICKS {
            host.tick();
        }
        host.typed(HOST, "-rh").unwrap();
        assert!(texts(&mut host)[0].starts_with("You randomly rolled "));
        assert!(host.typed(HOST, "-ma").is_err());
    }

    #[test]
    fn a_number_roll_in_the_lobby_is_told_to_everyone_and_keeps_the_match_limits() {
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 1)]);
        host.local_seat = Some(0);
        let wait = |host: &mut Lobby| (0..ROLL_GAP_TICKS).for_each(|_| host.tick());
        host.typed(RIVAL, "-roll 6").unwrap();
        let said = texts(&mut host);
        let value = said[0].strip_prefix(&format!("{} has rolled ", seat_colours::name_of(1))).and_then(|rest| rest.strip_suffix(" out of 6")).expect("a roll");
        assert!((1..=6).contains(&value.parse::<i64>().unwrap()));
        host.typed(HOST, "-roll 2001").unwrap();
        host.typed(HOST, "-roll").unwrap();
        assert_eq!(texts(&mut host), [chat::ROLL_RANGE, chat::SPAM]);
        for _ in 1..chat::ROLL_USES {
            wait(&mut host);
            host.typed(HOST, "-roll").unwrap();
            assert!(texts(&mut host)[0].ends_with(" out of 100"));
        }
        wait(&mut host);
        host.typed(HOST, "-roll").unwrap();
        assert_eq!(texts(&mut host), [chat::ROLLS_SPENT]);
    }

    #[test]
    fn a_player_takes_the_place_of_a_bot_and_can_leave_it() {
        let mut host = ready_host(&[(HOST, 0)]);
        host.act(HOST, Action::FillBots).unwrap();
        host.act(FRIEND, Action::Claim(3)).unwrap();
        assert_eq!((host.seats[3], host.assigned[3]), (Seat { kind: SeatKind::Human, peer: FRIEND }, 0));
        assert!(host.act(RIVAL, Action::Claim(3)).is_err(), "a player's seat is not taken");
        let mut client = Lobby::joiner();
        client.set_own_peer(FRIEND);
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.local_seat, Some(3));
        host.act(FRIEND, Action::Ready(true)).unwrap();
        host.act(FRIEND, Action::Leave).unwrap();
        assert_eq!((host.seats[3], host.ready[3]), (Seat::EMPTY, false));
        client.adopt(&host.encode()).unwrap();
        assert_eq!(client.local_seat, None, "the page follows");
        host.peer_back(FRIEND);
        assert_eq!(host.seats[3], Seat::EMPTY, "a seat that was left is not given back");
    }

    #[test]
    fn a_seat_is_freed_when_its_player_goes_and_given_back_with_its_hero_until_the_match_starts() {
        let mut host = ready_host(&[(HOST, 0), (FRIEND, 1), (RIVAL, 2)]);
        host.act(FRIEND, Action::Pick(named("axe"))).unwrap();
        host.peer_gone(FRIEND);
        assert_eq!((host.seats[1], host.assigned[1]), (Seat::EMPTY, 0));
        host.peer_back(FRIEND);
        assert_eq!((host.human_seat_of(FRIEND), host.assigned[1]), (Some(1), named("axe") + 1));
        host.peer_gone(FRIEND);
        host.act(RIVAL, Action::Leave).unwrap();
        host.act(RIVAL, Action::Claim(1)).unwrap();
        host.peer_back(FRIEND);
        assert_eq!((host.human_seat_of(FRIEND), host.human_seat_of(RIVAL)), (None, Some(1)), "a seat taken meanwhile stays taken");
        host.act(HOST, Action::Start).unwrap();
        host.peer_gone(RIVAL);
        assert_eq!(host.human_seat_of(RIVAL), Some(1), "a running match keeps the seat for its player");
    }

    #[test]
    fn a_player_who_goes_during_the_draft_keeps_the_seat_until_the_draft_ends() {
        let mut host = ready_host(&[(HOST, 0), (FRIEND, 1)]);
        host.act(HOST, Action::Mode(2)).unwrap();
        host.act(HOST, Action::Start).unwrap();
        host.peer_gone(FRIEND);
        host.tick();
        assert!(host.drafting && host.human_seat_of(FRIEND) == Some(1));
        for _ in 0..LONGEST_DRAFT_TICKS {
            if !host.drafting {
                break;
            }
            host.tick();
        }
        assert!(!host.drafting && host.human_seat_of(FRIEND).is_none());
    }

    #[test]
    fn a_guest_starts_only_when_everyone_is_ready_and_the_host_starts_anyway() {
        let seats = [(HOST, 0), (FRIEND, 1), (RIVAL, 2)];
        let mut host = ready_host(&seats);
        assert_eq!(host.act(RIVAL, Action::Start), Err(NOT_READY));
        host.act(FRIEND, Action::Ready(true)).unwrap();
        host.act(HOST, Action::Ready(true)).unwrap();
        assert_eq!((host.ready_players(), joined(&host).ready), ((2, 3), host.ready));
        host.act(FRIEND, Action::Ready(false)).unwrap();
        assert!(host.act(RIVAL, Action::Start).is_err() && !host.started);
        host.act(FRIEND, Action::Ready(true)).unwrap();
        host.act(RIVAL, Action::Start).unwrap();
        assert!(host.started, "pressing Start says ready");
        let mut hasty = ready_host(&seats);
        hasty.act(HOST, Action::Start).unwrap();
        assert!(hasty.started);
        let mut changed = ready_host(&seats);
        changed.act(FRIEND, Action::Ready(true)).unwrap();
        changed.act(HOST, button("em")).unwrap();
        assert_eq!(changed.ready_players(), (0, 3), "another mode asks everyone again");
    }

    #[test]
    fn bots_get_none_of_a_leavers_gold_and_do_not_keep_a_side_in_the_match() {
        let load = || MobaEngine::new(load_native(witness::MOBA.image, witness::MOBA.rules, 1024).expect("the pack loads"));
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 1), (FRIEND, 2)]);
        host.act(HOST, Action::FillBots).unwrap();
        host.act(HOST, Action::Start).unwrap();
        let (mut engine, mut guest) = (load(), load());
        host.open_engine(&mut engine).unwrap();
        joined(&host).open_engine(&mut guest).unwrap();
        assert_eq!(engine.hash(), guest.hash(), "both pages seat the same computers");
        engine.tick(&[]).unwrap();
        let leaves = |engine: &MobaEngine, player: PlayerId| {
            let world = &engine.world;
            let hero = (0..world.n).find(|&unit| world.alive[unit] != 0 && world.is_hero(unit) && world.owner(unit) == player).expect("the player has a hero");
            action::encode(player, hero as u32, &RuleAction::PeerLeft { player })
        };
        engine.world.add_resources(2, 5000, 0);
        let before = [0, 4].map(|seat| engine.world.gold(seat));
        let order = leaves(&engine, 2);
        engine.tick(&[order]).unwrap();
        for _ in 0..5 * TICKS {
            engine.tick(&[]).unwrap();
        }
        assert!(engine.world.gold(0) - before[0] < 1000, "the gold waits for its owner to come back");
        engine.world.ticks += ticks_of(RETURN_WITHIN_S);
        for _ in 0..5 * TICKS {
            engine.tick(&[]).unwrap();
        }
        let gained = [engine.world.gold(0) - before[0], engine.world.gold(4) - before[1]];
        assert!(gained[0] >= 5000 && gained[1] < 1000, "the player and the bot of the side gained {gained:?}");
        assert!(engine.world.winner().is_none(), "a player of the side is still there");
        let order = leaves(&engine, 1);
        engine.tick(&[order]).unwrap();
        assert!(engine.world.winner().is_none(), "the player may come back");
        engine.world.ticks += ticks_of(RETURN_WITHIN_S);
        for _ in 0..5 * TICKS {
            engine.tick(&[]).unwrap();
        }
        assert_eq!(engine.world.winner().map(i64::from), Some(i64::from(engine.world.team(0))), "four bots do not play on for the side");
    }

    #[test]
    fn every_page_ends_the_match_at_the_same_tick_when_a_player_only_ever_reloads() {
        let load = || MobaEngine::new(load_native(witness::MOBA.image, witness::MOBA.rules, 1024).expect("the pack loads"));
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 1)]);
        host.act(HOST, Action::FillBots).unwrap();
        host.act(HOST, Action::Start).unwrap();
        let mut pages = [load(), load()];
        host.open_engine(&mut pages[0]).unwrap();
        joined(&host).open_engine(&mut pages[1]).unwrap();
        pages.iter_mut().for_each(|page| page.tick(&[]).unwrap());
        let world = &pages[0].world;
        let hero = (0..world.n).find(|&unit| world.alive[unit] != 0 && world.is_hero(unit) && world.owner(unit) == 1).expect("the player has a hero");
        let mut rounds = 0;
        while pages[0].world.winner().is_none() {
            rounds += 1;
            assert!(rounds <= 4, "a hundred seconds away in each round end the match in the third");
            for change in [RuleAction::PeerLeft { player: 1 }, RuleAction::PeerBack { player: 1 }] {
                let order = action::encode(1, hero as u32, &change);
                for page in &mut pages {
                    page.tick(&[order]).unwrap();
                    if change == (RuleAction::PeerLeft { player: 1 }) {
                        page.world.ticks += ticks_of(RETURN_WITHIN_S / 3.0);
                    }
                    for _ in 0..5 * TICKS {
                        page.tick(&[]).unwrap();
                    }
                }
                assert_eq!(pages[0].world.winner(), pages[1].world.winner());
                assert_eq!(pages[0].hash(), pages[1].hash());
            }
        }
        assert_eq!(rounds, 3);
        assert_eq!(pages[0].world.winner().map(i64::from), Some(i64::from(pages[0].world.team(0))));
    }

    #[test]
    fn a_notice_is_heard_once_and_an_old_one_is_not_heard_by_a_new_page() {
        let mut host = ready_host(&[(HOST, 0), (RIVAL, 5)]);
        let mut client = joined(&host);
        client.local_seat = Some(5);
        host.typed(RIVAL, "-repick").unwrap();
        host.typed(RIVAL, "-random").unwrap();
        for _ in 0..3 {
            client.adopt(&host.encode()).unwrap();
        }
        assert_eq!(texts(&mut client), ["You will be given a random hero soon."]);
        let mut late = joined(&host);
        late.local_seat = Some(5);
        assert!(texts(&mut late).is_empty());
        for _ in 0..NOTICE_TICKS {
            host.tick();
        }
        assert!(host.notices.is_empty());
    }

    #[test]
    fn the_melee_flags_match_the_catalogue() {
        for files in [&witness::MOBA, &witness::BOTA] {
            let world = load_native(files.image, files.rules, 1024).expect("the pack loads");
            let pack = Pack::of(&world);
            for (at, hero) in pack.roster().heroes.iter().enumerate() {
                let unit = world.cat.unit_index(hero).expect("a unit of the pack");
                assert_eq!(melee_flags(pack)[at] == b'1', world.cat.unit_ext[unit].melee, "{hero}");
            }
        }
    }

    #[test]
    fn a_bota_lobby_offers_rolls_and_takes_only_bota_heroes() {
        let mut host = ready_host(&[(HOST, 0), (FRIEND, 2)]).playing(Pack::Bota);
        host.local_seat = Some(0);
        assert_eq!(host.pickable(0), (0..24).collect::<Vec<u8>>());
        assert!(host.act(HOST, Action::Pick(24)).is_err(), "index 24 is a moba hero");
        host.act(FRIEND, Action::Pick(0)).unwrap();
        assert_eq!(hero_at(host.pack(), host.assigned[2]), Some("neckbeard"));
        let labels: Vec<String> = Pack::Bota.roster().heroes.iter().map(|kind| hero_title(Pack::Bota, kind)).collect();
        for _ in 0..40 {
            host.typed(HOST, "-rh").unwrap();
            for _ in 0..ROLL_GAP_TICKS {
                host.tick();
            }
        }
        for line in texts(&mut host) {
            let rolled = line.strip_prefix("You randomly rolled ").expect("a roll");
            assert!(labels.iter().any(|label| label == rolled), "{rolled} is not a bota hero");
        }
        host.act(HOST, Action::FillBots).unwrap();
        host.act(HOST, Action::Start).unwrap();
        assert_eq!(host.assigned.iter().filter_map(|&code| hero_at(Pack::Bota, code)).collect::<BTreeSet<_>>().len(), MAX_SEATS);
    }

    #[test]
    fn a_mode_with_fewer_bota_heroes_than_seats_gives_bots_no_hero_the_mode_forbids() {
        let mut host = ready_host(&[(HOST, 0)]).playing(Pack::Bota);
        host.act(HOST, button("aa")).unwrap();
        host.act(HOST, Action::FillBots).unwrap();
        host.act(HOST, Action::Start).unwrap();
        for &code in &host.assigned {
            let hero = hero_at(Pack::Bota, code).expect("every seat has a hero");
            assert_eq!(ui_fill::hero_group(Pack::Bota, hero, None), 2, "{hero} is no agility hero");
        }
    }

    #[test]
    fn a_page_of_the_other_game_is_refused_once_and_visibly_and_sends_nothing() {
        let mut host = ready_host(&[(HOST, 0)]).playing(Pack::Bota);
        host.act(HOST, Action::Pick(23)).unwrap();
        let mut page = Lobby::joiner();
        page.act(RIVAL, Action::Claim(1)).unwrap();
        for _ in 0..3 {
            assert_eq!(page.adopt(&host.encode()), Err(OTHER_PACK));
        }
        let said = texts(&mut page);
        assert_eq!(said.len(), 1, "told once: {said:?}");
        assert!(said[0].contains("BOTA") && said[0].contains("MOBA"));
        assert_eq!(page.refused_host.as_ref(), Some(&said[0]));
        assert_eq!(page.refused_pack, Some(Pack::Bota));
        assert_eq!(page.assigned, [0; MAX_SEATS], "index 23 would be another hero here");
        assert!(page.act(RIVAL, Action::Pick(3)).is_err());
        page.resend_claim();
        assert!(page.take_outbox().is_empty());
        page.adopt(&ready_host(&[(HOST, 0)]).encode()).unwrap();
        assert_eq!((page.refused_host.as_ref(), page.refused_pack), (None, None));
        assert_eq!(page.take_outbox(), vec![Action::Claim(1)], "the claim waits for a host of the same game");
        page.act(RIVAL, Action::Pick(3)).unwrap();
        assert_eq!(page.adopt(&host.encode()), Err(OTHER_PACK), "a room that changes its game is refused too");
        assert!(page.take_outbox().is_empty() && !page.host_seen && page.seats == [Seat::EMPTY; MAX_SEATS]);
    }

    #[test]
    fn a_lobby_state_that_names_a_hero_past_the_list_is_refused() {
        let mut host = ready_host(&[(HOST, 0)]).playing(Pack::Bota);
        host.assigned[0] = 25;
        let mut page = Lobby::joiner().playing(Pack::Bota);
        assert!(page.adopt(&host.encode()).is_err() && !page.host_seen);
    }

    #[test]
    fn a_lobby_does_not_open_an_engine_of_the_other_game() {
        let load = |files: &witness::Pack| MobaEngine::new(load_native(files.image, files.rules, 1024).expect("the pack loads"));
        let mut host = ready_host(&[(HOST, 0)]).playing(Pack::Bota);
        host.act(HOST, Action::Pick(0)).unwrap();
        assert_eq!(host.open_engine(&mut load(&witness::MOBA)), Err(OTHER_ENGINE));
        assert_eq!(host.open_engine(&mut load(&witness::BOTA)), Ok(()));
    }

    #[test]
    fn a_swap_pairs_only_teammates_of_the_match() {
        let world = fixture::loaded();
        let everyone: Vec<(u32, PlayerId)> = (0..MAX_SEATS as PlayerId).map(|seat| (100 + u32::from(seat), seat)).collect();
        let mut host = ready_host(&everyone);
        for &(peer, seat) in &everyone {
            host.act(peer, Action::Pick(seat)).unwrap();
        }
        let mut swaps = 0;
        for &(asker, seat) in &everyone {
            assert_eq!(host.swap_partners(seat).len(), TEAM_SEATS - 1);
            for index in 1..=TEAM_SEATS as i32 {
                let before = host.assigned;
                host.act(asker, Action::Command(ChatCommand::Swap(index))).unwrap();
                for &(peer, _) in everyone.iter().filter(|(peer, _)| *peer != asker) {
                    host.act(peer, Action::Command(ChatCommand::Swap(place_of(seat) as i32))).unwrap();
                }
                swaps += usize::from(host.assigned != before);
                for (at, hero) in host.assigned.iter().enumerate() {
                    let from = before.iter().position(|held| held == hero).expect("a swap keeps every hero") as PlayerId;
                    assert_eq!(world.team(at as PlayerId), world.team(from), "seat {at} took a hero from seat {from}");
                }
            }
        }
        assert!(swaps > 0, "teammates who both ask do swap");
    }

    #[test]
    fn a_rival_is_a_seat_of_the_other_team_on_the_map() {
        let world = fixture::loaded();
        for seat in 0..MAX_SEATS as PlayerId {
            for index in 1..=TEAM_SEATS as i32 {
                let rival = rival_at(seat, index).expect("five rivals");
                assert_ne!(world.team(seat), world.team(rival));
            }
            assert!(rival_at(seat, 0).is_none() && rival_at(seat, 6).is_none());
        }
    }
}
