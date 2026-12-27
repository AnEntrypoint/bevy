use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::draft_data::{Roster, BOTA_ROSTER, MOBA_ROSTER};
use jayzee_engine::replay_commands::Command;
use jayzee_engine::seam::OutEvent;
use jayzee_engine::world::EngineWorld;

use super::dispatch::{self, Errand};
use super::game::Game;
use super::mods::Mods;
use super::{chase, item_forms, redirect, store, waves};

pub const TICKS_PER_SECOND: i64 = 16;

const BOTA_ONLY_HERO: &str = "neckbeard";

pub fn rule(w: &EngineWorld, key: &str) -> i64 {
    i64::from(w.attributed.rule(key).unwrap_or_else(|| panic!("rule missing from the scenario's rules file: {key}")))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pack {
    #[default]
    Moba,
    Bota,
}

impl Pack {
    pub const ALL: [Pack; 2] = [Pack::Moba, Pack::Bota];

    pub fn of(w: &EngineWorld) -> Pack {
        if w.cat.unit_index(BOTA_ONLY_HERO).is_some() { Pack::Bota } else { Pack::Moba }
    }

    pub fn of_roster(roster: &Roster) -> Pack {
        if roster.heroes.contains(&BOTA_ONLY_HERO) { Pack::Bota } else { Pack::Moba }
    }

    pub fn roster(self) -> &'static Roster {
        match self {
            Pack::Moba => &MOBA_ROSTER,
            Pack::Bota => &BOTA_ROSTER,
        }
    }

    pub fn code(self) -> u8 {
        self as u8
    }

    pub fn from_code(code: u8) -> Option<Pack> {
        Pack::ALL.into_iter().find(|pack| pack.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Pack::Moba => "moba",
            Pack::Bota => "bota",
        }
    }

    pub fn named(name: &str) -> Option<Pack> {
        Pack::ALL.into_iter().find(|pack| pack.name() == name)
    }

    pub fn title(self) -> &'static str {
        match self {
            Pack::Moba => "MOBA",
            Pack::Bota => "BOTA",
        }
    }
}

#[derive(Clone, Default)]
pub struct Record {
    pub turn: bool,
    pub armour: Option<i64>,
    pub magic: Option<i64>,
    pub damage: Option<i64>,
    pub response: Option<i64>,
    pub floor: Option<i64>,
    pub cap: Option<i64>,
    pub miss: Option<i64>,
}

pub type TimerAction = fn(&mut Game);

struct Timer {
    name: String,
    due: i64,
    period: Option<i64>,
    action: TimerAction,
}

#[derive(Default)]
pub struct Timers {
    list: Vec<Timer>,
}

impl Timers {
    pub fn set(&mut self, name: &str, clock: i64, delay: i64, period: Option<i64>, action: TimerAction) {
        let timer = Timer { name: name.to_owned(), due: clock + delay.max(1), period: period.map(|ticks| ticks.max(1)), action };
        match self.list.iter_mut().find(|held| held.name == name) {
            Some(held) => *held = timer,
            None => self.list.push(timer),
        }
    }

    pub fn cancel(&mut self, name: &str) {
        self.list.retain(|timer| timer.name != name);
    }

    pub fn take_due(&mut self, now: i64) -> Option<TimerAction> {
        let at = self.list.iter().position(|timer| timer.due <= now)?;
        let mut timer = self.list.remove(at);
        let action = timer.action;
        if let Some(period) = timer.period {
            timer.due = now + period;
            self.list.push(timer);
        }
        Some(action)
    }
}

#[derive(Default)]
pub struct MobaRules {
    pub issued: Vec<String>,
    pub store_log: Vec<String>,
    pub stock: store::StockBook,
    pub applied: BTreeMap<usize, Record>,
    pub unported: Vec<String>,
    pub forms: item_forms::State,
    pub queued: Vec<Command>,
    pub waves: waves::State,
    pub economy_open: bool,
    pub early_next: usize,
    pub upgraded: BTreeMap<usize, i64>,
    pub upgraded_level: Option<i64>,
    pub redirect: redirect::State,
    pub chase: chase::State,
    pub died_at: BTreeMap<usize, i64>,
    pub picked_at: BTreeMap<usize, i64>,
    pub m: Mods,
    pub out: Vec<OutEvent>,
    pub pack: Pack,
    pub timers: Timers,
    pub vars: BTreeMap<String, i64>,
    pub settings: BTreeMap<u8, BTreeMap<String, i64>>,
    pub loaded: bool,
    pub loading: bool,
    pub live: bool,
    pub last_seen: Vec<Option<(i32, bool)>>,
    pub hidden: BTreeSet<usize>,
    pub errands: BTreeMap<usize, Errand>,
    pub hold_at: BTreeMap<usize, i64>,
}

impl MobaRules {
    pub fn note(&mut self, cmd: &Command) {
        if !self.live {
            self.issued.push(cmd.encode());
        }
    }

    pub fn emit(&mut self, w: &mut EngineWorld, cmd: Command) {
        self.note(&cmd);
        cmd.apply(w);
    }

    pub fn load(&mut self, w: &mut EngineWorld) -> Vec<String> {
        if self.loaded {
            return Vec::new();
        }
        self.loaded = true;
        self.loading = true;
        self.pack = Pack::of(w);
        dispatch::load(&mut Game { w, r: self });
        self.loading = false;
        std::mem::take(&mut self.issued)
    }

    pub fn forget_unit(&mut self, unit: usize) {
        self.forms.forget_unit(unit);
        self.redirect.forget_unit(unit);
        self.chase.forget_unit(unit);
        self.m.forget_unit(unit);
        self.applied.remove(&unit);
        for table in [&mut self.upgraded, &mut self.died_at, &mut self.picked_at, &mut self.hold_at] {
            table.remove(&unit);
        }
        self.hidden.remove(&unit);
        self.errands.retain(|&hero, errand| hero != unit && !matches!(errand, Errand::Give { target, .. } if *target == unit));
        if let Some(seen) = self.last_seen.get_mut(unit) {
            *seen = None;
        }
    }

    pub fn on_tick(&mut self, w: &mut EngineWorld) {
        self.load(w);
        dispatch::tick(&mut Game { w, r: self });
    }
}

#[cfg(test)]
mod tests {
    use super::super::units::fixture;
    use super::super::witness::BOTA;
    use super::*;
    use jayzee_engine::adapter::load_native;

    fn count_a(g: &mut Game) {
        let seen = g.var("a").unwrap_or(0);
        g.set_var("a", seen + 1);
    }

    fn drain(timers: &mut Timers, now: i64) -> usize {
        std::iter::from_fn(|| timers.take_due(now)).take(10).count()
    }

    #[test]
    fn a_timer_fires_when_due_repeats_by_its_period_and_stops_when_cancelled() {
        let mut timers = Timers::default();
        timers.set("once", 0, 0, None, count_a);
        timers.set("often", 0, 5, Some(3), count_a);
        assert_eq!(drain(&mut timers, 0), 0, "a delay is at least one tick");
        assert_eq!(drain(&mut timers, 1), 1);
        assert_eq!(drain(&mut timers, 5), 1);
        assert_eq!(drain(&mut timers, 7), 0);
        assert_eq!(drain(&mut timers, 8), 1);
        timers.set("often", 8, 20, None, count_a);
        assert_eq!(drain(&mut timers, 11), 0, "the same name replaces the timer");
        timers.cancel("often");
        assert_eq!(drain(&mut timers, 100), 0);
    }

    #[test]
    fn each_catalogue_names_its_pack() {
        assert_eq!(Pack::of(&fixture::loaded()), Pack::Moba);
        assert_eq!(Pack::of(&load_native(BOTA.image, BOTA.rules, 1024).expect("bota loads")), Pack::Bota);
    }

    #[test]
    fn loading_leaves_no_command_to_be_recorded() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        r.load(&mut w);
        assert!(r.loaded && !r.loading);
        assert!(r.issued.is_empty());
        assert!(r.queued.is_empty());
    }
}
