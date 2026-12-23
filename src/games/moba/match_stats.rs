use std::collections::BTreeMap;

use super::bounty;
use super::game::{Game, PLAYERS, TICKS, WHOLE};
use super::hero_acronyms;
use super::scoreboard::Panel;
use super::stats;

const COLUMNS: [&str; 15] = ["Hero", "Team", "K", "D", "A", "LH", "DN", "Gold", "XP", "DMG", "Taken", "Heal", "Items", "Rating", "Grade"];
const PODIUM_COLUMNS: [&str; 5] = ["Place", "Hero", "Team", "Rating", "Grade"];
const MINUTE_MILLI: i64 = 60_000;
const MINUTE_SECONDS: i64 = 60;
const SAMPLE_CAP: i64 = 60;
const SCALE: i64 = 1000;
const RATING_STEPS: i64 = 9;
const PERCENT: i64 = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Kills,
    Deaths,
    Assists,
    LastHits,
    Denies,
    Gold,
    Experience,
    DamageDealt,
    DamageTaken,
    Healing,
    Items,
    StructureDamage,
}

pub const WEIGHTS: [(Stat, i64); 11] = [
    (Stat::Kills, 25),
    (Stat::Deaths, -15),
    (Stat::Assists, 15),
    (Stat::LastHits, 20),
    (Stat::Denies, 10),
    (Stat::Gold, 10),
    (Stat::Experience, 5),
    (Stat::DamageDealt, 5),
    (Stat::DamageTaken, -5),
    (Stat::Healing, 5),
    (Stat::Items, 5),
];

pub const PLAY_STYLE: [(&str, Stat); 4] =
    [("supporting", Stat::Assists), ("pushing", Stat::StructureDamage), ("fighting", Stat::DamageDealt), ("farming", Stat::LastHits)];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub player: u8,
    pub team: i64,
    pub name: String,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub last_hits: i64,
    pub denies: i64,
    pub gold: i64,
    pub experience: i64,
    pub damage_dealt: i64,
    pub damage_taken: i64,
    pub structure_damage: i64,
    pub healing: i64,
    pub items: i64,
    pub item_names: Vec<String>,
    pub level: i64,
    pub points: i64,
    pub rating: i64,
    pub grade: &'static str,
    pub rank: usize,
    pub style: Vec<(&'static str, i64)>,
}

impl Entry {
    pub fn stat(&self, stat: Stat) -> i64 {
        match stat {
            Stat::Kills => self.kills,
            Stat::Deaths => self.deaths,
            Stat::Assists => self.assists,
            Stat::LastHits => self.last_hits,
            Stat::Denies => self.denies,
            Stat::Gold => self.gold,
            Stat::Experience => self.experience,
            Stat::DamageDealt => self.damage_dealt,
            Stat::DamageTaken => self.damage_taken,
            Stat::Healing => self.healing,
            Stat::Items => self.items,
            Stat::StructureDamage => self.structure_damage,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Seated {
    pub player: u8,
    pub hero: usize,
    pub team: i64,
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub gold: i64,
    pub experience: i64,
    pub kills: i64,
    pub buffs: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Series {
    Gold,
    Experience,
    Kills,
    Buffs,
}

impl Totals {
    fn of(&self, series: Series) -> i64 {
        match series {
            Series::Gold => self.gold,
            Series::Experience => self.experience,
            Series::Kills => self.kills,
            Series::Buffs => self.buffs,
        }
    }
}

#[derive(Default)]
pub struct State {
    pub ranked: Option<Vec<Entry>>,
    pub seconds: Option<i64>,
    pub minutes: i64,
    history: BTreeMap<u8, BTreeMap<i64, Totals>>,
    next_minute: i64,
}

impl State {
    fn series(&self, player: u8, series: Series, mut row: impl FnMut(i64, i64) -> i64) -> Vec<i64> {
        let Some(samples) = self.history.get(&player).filter(|_| self.seconds.is_some()) else { return Vec::new() };
        let mut last = samples.get(&0).map_or(0, |t| t.of(series));
        (1..=self.minutes.min(SAMPLE_CAP))
            .map(|m| {
                let before = last;
                if let Some(t) = samples.get(&m) {
                    last = t.of(series);
                }
                row(before, last)
            })
            .collect()
    }

    pub fn minute_rates(&self, player: u8, series: Series) -> Vec<i64> {
        self.series(player, series, |before, last| (last - before).max(0))
    }

    pub fn minute_levels(&self, player: u8, series: Series) -> Vec<i64> {
        self.series(player, series, |_, last| last)
    }
}

pub fn per_minute(value: i64, seconds: i64) -> i64 {
    (value * 60).div_euclid(seconds.max(1))
}

fn rate(value: i64, span: i64) -> i64 {
    (value * MINUTE_MILLI).div_euclid(span)
}

pub fn grade_of(rating: i64) -> &'static str {
    match rating {
        r if r >= 9 => "A",
        r if r >= 7 => "B",
        r if r >= 5 => "C",
        r if r >= 3 => "D",
        _ => "F",
    }
}

fn top_rate(entries: &[Entry], stat: Stat, span: i64) -> i64 {
    entries.iter().map(|e| rate(e.stat(stat), span)).max().unwrap_or(0).max(0)
}

pub fn play_style(entries: &mut [Entry], seconds: i64) {
    let span = seconds.max(1);
    let peaks = PLAY_STYLE.map(|(_, stat)| top_rate(entries, stat, span));
    for entry in entries.iter_mut() {
        entry.style = PLAY_STYLE
            .iter()
            .zip(peaks)
            .map(|(&(key, stat), peak)| (key, if peak > 0 { (rate(entry.stat(stat), span) * PERCENT).div_euclid(peak) } else { 0 }))
            .collect();
    }
}

pub fn evaluate(mut entries: Vec<Entry>, seconds: i64) -> Vec<Entry> {
    let span = seconds.max(1);
    let peaks = WEIGHTS.map(|(stat, _)| top_rate(&entries, stat, span));
    let top_points: i64 = WEIGHTS.iter().map(|w| w.1.max(0)).sum::<i64>() * SCALE;
    for entry in &mut entries {
        entry.points = WEIGHTS
            .iter()
            .zip(peaks)
            .map(|(&(stat, weight), peak)| if peak > 0 { weight * (rate(entry.stat(stat), span) * SCALE).div_euclid(peak) } else { 0 })
            .sum();
        entry.rating = 1 + entry.points.max(0) * RATING_STEPS / top_points;
        entry.grade = grade_of(entry.rating);
    }
    entries.sort_by(|a, b| b.points.cmp(&a.points).then(a.player.cmp(&b.player)));
    for (at, entry) in entries.iter_mut().enumerate() {
        entry.rank = at + 1;
    }
    entries
}

pub fn cells(e: &Entry) -> Vec<String> {
    let mut out = vec![e.name.clone(), e.team.to_string()];
    let shown = [e.kills, e.deaths, e.assists, e.last_hits, e.denies, e.gold, e.experience, e.damage_dealt, e.damage_taken, e.healing, e.items, e.rating];
    out.extend(shown.iter().map(i64::to_string));
    out.push(e.grade.to_owned());
    out
}

fn podium_cells(place: &str, e: &Entry) -> Vec<String> {
    vec![place.to_owned(), e.name.clone(), e.team.to_string(), e.rating.to_string(), e.grade.to_owned()]
}

pub fn collect(g: &mut Game, heroes: &[Seated]) -> Vec<Entry> {
    let mut out = Vec::with_capacity(heroes.len());
    for h in heroes {
        let held = g.unit_items(h.hero);
        let gold = bounty::earned(g, h.hero);
        let whole = |key: &str| g.counter(h.hero, key).div_euclid(WHOLE);
        out.push(Entry {
            player: h.player,
            team: h.team,
            name: h.name.clone(),
            kills: stats::hero_kills(g, h.hero),
            deaths: g.deaths_of(h.hero),
            assists: g.credits_of(h.hero),
            last_hits: g.counter(h.hero, "st_creep"),
            denies: g.counter(h.hero, "st_deny"),
            gold,
            experience: g.xp(h.hero),
            damage_dealt: whole("sim_damage_dealt"),
            damage_taken: whole("sim_damage_taken"),
            structure_damage: whole("sim_structure_damage"),
            healing: whole("sim_healing"),
            items: held.len() as i64,
            item_names: held.into_iter().map(|row| row.name).collect(),
            level: g.character_level(h.hero),
            ..Entry::default()
        });
    }
    out
}

pub fn roster(g: &mut Game) -> Vec<Seated> {
    let mut out = Vec::new();
    for player in 0..PLAYERS {
        let Some(hero) = bounty::hero_of(g, player) else { continue };
        if g.seat_start(player).is_some() {
            out.push(Seated { player, hero, team: g.team(player), name: hero_acronyms::shown(g.r.pack, &g.unit_kind(hero)) });
        }
    }
    out
}

fn record(g: &mut Game, minute: i64, heroes: &[Seated]) {
    for h in heroes {
        let totals =
            Totals { gold: bounty::earned(g, h.hero), experience: g.xp(h.hero), kills: stats::hero_kills(g, h.hero), buffs: g.unit_buffs(h.hero).len() as i64 };
        g.r.m.match_stats.history.entry(h.player).or_default().insert(minute, totals);
    }
}

pub fn sample_clock(g: &mut Game) {
    if g.r.m.match_stats.seconds.is_some() {
        return;
    }
    let minute = g.ticks() / (MINUTE_SECONDS * TICKS);
    if minute < g.r.m.match_stats.next_minute || minute > SAMPLE_CAP {
        return;
    }
    g.r.m.match_stats.next_minute = minute + 1;
    let heroes = roster(g);
    record(g, minute, &heroes);
}

pub fn publish(g: &mut Game, heroes: &[Seated]) {
    if g.r.m.match_stats.seconds.is_some() {
        return;
    }
    let seconds = g.ticks() / TICKS;
    let minutes = (seconds + MINUTE_SECONDS - 1) / MINUTE_SECONDS;
    if (1..=SAMPLE_CAP).contains(&minutes) {
        record(g, minutes, heroes);
    }
    let mut ranked = evaluate(collect(g, heroes), seconds);
    play_style(&mut ranked, seconds);
    let table = Panel {
        id: "match_stats".to_owned(),
        title: "Match statistics".to_owned(),
        text: format!("{seconds} s"),
        columns: COLUMNS.map(str::to_owned).to_vec(),
        rows: ranked.iter().map(cells).collect(),
    };
    let podium = Panel {
        id: "match_podium".to_owned(),
        title: "Podium".to_owned(),
        text: String::new(),
        columns: PODIUM_COLUMNS.map(str::to_owned).to_vec(),
        rows: [("2", 1), ("1", 0), ("3", 2)].into_iter().filter_map(|(place, at)| ranked.get(at).map(|e| podium_cells(place, e))).collect(),
    };
    let state = &mut g.r.m.match_stats;
    state.seconds = Some(seconds);
    state.minutes = minutes;
    state.ranked = Some(ranked);
    table.show(g, None);
    podium.show(g, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::stats::{self, fixture};

    fn entry(player: u8, kills: i64, deaths: i64, last_hits: i64) -> Entry {
        Entry { player, kills, deaths, last_hits, ..Entry::default() }
    }

    #[test]
    fn the_best_of_every_good_stat_scores_and_deaths_cost() {
        let ranked = evaluate(vec![entry(0, 0, 4, 0), entry(1, 10, 0, 100), entry(2, 5, 4, 50)], 600);
        assert_eq!(ranked.iter().map(|e| (e.player, e.rank)).collect::<Vec<_>>(), [(1, 1), (2, 2), (0, 3)]);
        assert_eq!((ranked[0].points, ranked[0].rating, ranked[0].grade), (45_000, 5, "C"));
        assert_eq!(ranked[1].points, 7_500);
        assert_eq!((ranked[2].points, ranked[2].rating, ranked[2].grade), (-15_000, 1, "F"));
    }

    #[test]
    fn equal_scores_rank_by_seat() {
        let ranked = evaluate(vec![entry(3, 1, 0, 0), entry(1, 1, 0, 0)], 60);
        assert_eq!(ranked.iter().map(|e| e.player).collect::<Vec<_>>(), [1, 3]);
    }

    #[test]
    fn a_play_style_bar_is_a_share_of_the_best_in_the_match() {
        let mut entries = vec![entry(0, 0, 0, 40), entry(1, 0, 0, 10)];
        play_style(&mut entries, 60);
        assert_eq!(entries[0].style[3], ("farming", 100));
        assert_eq!(entries[1].style[3], ("farming", 25));
        assert_eq!(entries[1].style[0], ("supporting", 0));
    }

    #[test]
    fn the_result_is_published_once_and_holds_the_counters_of_that_moment() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        sample_clock(g);
        stats::add(g, hero, "st_creep", 7);
        let heroes = roster(g);
        publish(g, &heroes);
        stats::add(g, hero, "st_creep", 5);
        publish(g, &heroes);
        let state = &g.r.m.match_stats;
        let ranked = state.ranked.as_ref().expect("published");
        assert_eq!(ranked.iter().find(|e| e.player == 0).map(|e| e.last_hits), Some(7));
        assert_eq!(state.minute_rates(0, Series::Gold).len() as i64, state.minutes);
    }
}
