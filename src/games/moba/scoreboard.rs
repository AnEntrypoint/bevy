use std::collections::BTreeMap;

use super::announce;
use super::bounty;
use super::game::{Game, PLAYERS};
use super::modes;
use super::stats;
use super::ui_fill;

const PANEL: &str = "scoreboard_688g";
const TITLE: &str = "DotA Scores";
const LABEL_OPEN: &str = "|cff99ccff";
const OWN_OPEN: &str = "|c00FF6600";
const SENTINEL_OPEN: &str = "|c00ff0303";
const SCOURGE_OPEN: &str = "|c0020c000";
const CLOSE: &str = "|r";
const BLANK: &str = " ";
const REFRESH_TICKS: i64 = 4;
const CELL: char = '\u{1}';
const ROW: char = '\u{2}';
const PART: char = '\u{3}';

pub const PANEL_EVENT: &str = "panel";
pub const PANEL_CLOSED_EVENT: &str = "panel_closed";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Panel {
    pub id: String,
    pub title: String,
    pub text: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Panel {
    pub fn encode(&self) -> String {
        let row = |cells: &[String]| cells.join(&CELL.to_string());
        let rows: Vec<String> = self.rows.iter().map(|r| row(r)).collect();
        [self.id.clone(), self.title.clone(), self.text.clone(), row(&self.columns), rows.join(&ROW.to_string())].join(&PART.to_string())
    }

    pub fn decode(text: &str) -> Option<Panel> {
        let row = |s: &str| if s.is_empty() { Vec::new() } else { s.split(CELL).map(str::to_owned).collect::<Vec<String>>() };
        let mut parts = text.split(PART);
        let (id, title, body, columns, rows) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        Some(Panel {
            id: id.to_owned(),
            title: title.to_owned(),
            text: body.to_owned(),
            columns: row(columns),
            rows: if rows.is_empty() { Vec::new() } else { rows.split(ROW).map(row).collect() },
        })
    }

    pub fn show(&self, g: &mut Game, to: Option<u8>) {
        g.ui_event(PANEL_EVENT, to, 0, 0, &self.encode());
    }
}

pub fn close_panel(g: &mut Game, id: &str, to: Option<u8>) {
    g.ui_event(PANEL_CLOSED_EVENT, to, 0, 0, id);
}

#[derive(Default)]
pub struct State {
    shown: BTreeMap<u8, String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub player: u8,
    pub hero: usize,
}

pub fn sides(g: &mut Game) -> (Vec<Row>, Vec<Row>) {
    let (mut sentinel, mut scourge) = (Vec::new(), Vec::new());
    for player in 0..PLAYERS {
        let Some(hero) = bounty::hero_of(g, player) else { continue };
        if g.seat_start(player).is_none() {
            continue;
        }
        if g.team(player) == g.team(0) {
            sentinel.push(Row { player, hero });
        } else {
            scourge.push(Row { player, hero });
        }
    }
    (sentinel, scourge)
}

fn label(text: &str) -> String {
    format!("{LABEL_OPEN}{text}{CLOSE}")
}

fn clock(seconds: i64) -> String {
    format!("{}:{:02}", seconds.div_euclid(60), seconds.rem_euclid(60))
}

fn hero_title(g: &Game, row: Row) -> String {
    ui_fill::hero_name(g.r.pack, &g.unit_kind(row.hero))
}

fn duel(g: &Game, row: Row, other: Row) -> String {
    let kills = g.counter(row.hero, &format!("st_pk{}", other.player)).max(0);
    let deaths = g.counter(row.hero, &format!("st_pd{}", other.player)).max(0);
    format!("{} {kills}/{deaths}", hero_title(g, other))
}

fn line(name: &str, all: &[Row], cell: impl Fn(Row) -> String) -> Vec<String> {
    std::iter::once(label(name)).chain(all.iter().map(|&row| cell(row))).collect()
}

fn own(g: &Game, viewer: u8, key: &str, row: Row) -> String {
    let text = g.counter(row.hero, key).to_string();
    if row.player == viewer {
        return format!("{OWN_OPEN}{text}{CLOSE}");
    }
    text
}

fn team_kills(g: &Game, side: &[Row]) -> i64 {
    side.iter().map(|row| stats::hero_kills(g, row.hero)).sum()
}

fn title(g: &Game, sentinel: &[Row], scourge: &[Row]) -> String {
    format!(
        "{TITLE}  - {} - {SENTINEL_OPEN}{}{CLOSE}/{SCOURGE_OPEN}{}{CLOSE}",
        modes::codes(g).concat(),
        team_kills(g, sentinel),
        team_kills(g, scourge)
    )
}

fn kill_details(g: &Game, sentinel: &[Row], scourge: &[Row]) -> Vec<Vec<String>> {
    let mut rows = vec![vec![label("Kill Details")]];
    for r in 0..sentinel.len().max(scourge.len()) {
        let against = |row: &Row, others: &[Row]| others.get(r).map_or_else(|| BLANK.to_owned(), |&other| duel(g, *row, other));
        let mut cells = vec![BLANK.to_owned()];
        cells.extend(sentinel.iter().map(|row| against(row, scourge)));
        cells.extend(scourge.iter().map(|row| against(row, sentinel)));
        rows.push(cells);
    }
    rows
}

pub fn build(g: &mut Game, viewer: u8) -> Panel {
    let (sentinel, scourge) = sides(g);
    let g = &*g;
    let all: Vec<Row> = sentinel.iter().chain(&scourge).copied().collect();
    let columns = std::iter::once(BLANK.to_owned()).chain(all.iter().map(|row| announce::tag(g, Some(row.player)))).collect();
    let mut rows = vec![
        line(BLANK, &all, |row| format!("({}) {}", g.character_level(row.hero), hero_title(g, row))),
        line("Bonus Gold", &all, |row| own(g, viewer, "st_bonus_gold", row)),
        line("Bonus XP", &all, |row| own(g, viewer, "st_bonus_xp", row)),
        line("Time Dead", &all, |row| clock(g.counter(row.hero, "st_time_dead"))),
        line("Consumables", &all, |row| own(g, viewer, "st_consumable", row)),
        line("MultiKills", &all, |row| ["st_multi2", "st_multi3", "st_multi4", "st_multi5"].map(|key| g.counter(row.hero, key).to_string()).join("/")),
    ];
    if !sentinel.is_empty() && !scourge.is_empty() {
        rows.extend(kill_details(g, &sentinel, &scourge));
    }
    Panel { id: PANEL.to_owned(), title: title(g, &sentinel, &scourge), text: String::new(), columns, rows }
}

pub fn refresh(g: &mut Game, open: bool, viewer: u8) {
    if !open {
        if g.r.m.scoreboard.shown.remove(&viewer).is_some() {
            close_panel(g, PANEL, Some(viewer));
        }
        return;
    }
    let panel = build(g, viewer);
    let text = panel.encode();
    if g.r.m.scoreboard.shown.get(&viewer) == Some(&text) {
        return;
    }
    g.r.m.scoreboard.shown.insert(viewer, text);
    panel.show(g, Some(viewer));
}

pub fn on_tick(g: &mut Game) {
    if g.r.m.scoreboard.shown.is_empty() || g.ticks() % REFRESH_TICKS != 0 {
        return;
    }
    let viewers: Vec<u8> = g.r.m.scoreboard.shown.keys().copied().collect();
    for viewer in viewers {
        refresh(g, true, viewer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::stats::{self, fixture};

    #[test]
    fn a_panel_reads_back_what_was_written() {
        let panel = Panel {
            id: "a".to_owned(),
            title: "b".to_owned(),
            text: "c\nd".to_owned(),
            columns: vec!["e".to_owned(), " ".to_owned()],
            rows: vec![vec!["f".to_owned(), "g".to_owned()], vec!["h".to_owned()]],
        };
        assert_eq!(Panel::decode(&panel.encode()), Some(panel));
        assert_eq!(Panel::decode("a"), None);
    }

    #[test]
    fn the_board_marks_the_viewers_own_numbers_and_lists_duels() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (own_hero, enemy) = (fixture::hero(g, 0), fixture::hero(g, 1));
        stats::add(g, own_hero, "st_consumable", 3);
        stats::add(g, enemy, "st_consumable", 2);
        stats::duel(g, Some(0), 1, enemy);
        let panel = build(g, 0);
        let (sentinel, scourge) = sides(g);
        let at = |player: u8| 1 + sentinel.iter().chain(&scourge).position(|row| row.player == player).expect("seated");
        assert_eq!(panel.rows[4][at(0)], format!("{OWN_OPEN}3{CLOSE}"));
        assert_eq!(panel.rows[4][at(1)], "2");
        let row = 1 + 6 + scourge.iter().position(|row| row.player == 1).expect("seated");
        assert!(panel.rows[row][at(0)].ends_with(" 1/0"), "{:?}", panel.rows[row]);
    }

    #[test]
    fn an_open_board_is_sent_again_only_when_it_changed() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        refresh(g, true, 0);
        let sent = g.r.out.len();
        refresh(g, true, 0);
        assert_eq!(g.r.out.len(), sent);
        stats::add(g, hero, "st_consumable", 1);
        refresh(g, true, 0);
        assert_eq!(g.r.out.len(), sent + 1);
        refresh(g, false, 0);
        assert_eq!(g.r.out.len(), sent + 2);
    }

    #[test]
    fn time_dead_reads_as_minutes_and_seconds() {
        assert_eq!((clock(5), clock(75), clock(600)), ("0:05".to_owned(), "1:15".to_owned(), "10:00".to_owned()));
    }
}
