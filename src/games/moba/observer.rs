use super::announce;
use super::game::{Game, PLAYERS, TICKS};
use super::modes;
use super::scoreboard::{close_panel, sides, Panel, Row};
use super::stats;
use super::store;

const PANEL: &str = "observer_info_688g";
const TITLE: &str = "Observer Info";
const FIRST_OBSERVER_SEAT: u8 = 10;
const SPECTATOR_SEAT: u8 = 255;
const SENTINEL_OPEN: &str = "|c00ED2323";
const SCOURGE_OPEN: &str = "|c00067A06";
const CLOSE: &str = "|r";

#[derive(Default)]
pub struct State {
    shown: Option<String>,
}

fn name_line(name: &str, [kills, deaths, creeps, denies]: [i64; 4]) -> String {
    format!("{name} ({kills}/{deaths} | {creeps}-{denies})")
}

fn score(g: &Game, hero: usize) -> [i64; 4] {
    [stats::hero_kills(g, hero), g.deaths_of(hero), g.counter(hero, "st_creep"), g.counter(hero, "st_deny")]
}

fn side_lines(g: &Game, name: &str, colour: &str, rows: &[Row]) -> Vec<Vec<String>> {
    let mut total = [0i64; 4];
    let mut worth = 0;
    let mut lines = Vec::with_capacity(rows.len() + 1);
    for row in rows {
        let own = score(g, row.hero);
        let own_worth = store::net_worth(g, row.hero);
        for (sum, n) in total.iter_mut().zip(own) {
            *sum += n;
        }
        worth += own_worth;
        lines.push(vec![name_line(&announce::tag(g, Some(row.player)), own), own_worth.to_string()]);
    }
    lines.insert(0, vec![format!("{colour}{}{CLOSE}", name_line(name, total)), format!("{colour}{worth}{CLOSE}")]);
    lines
}

pub fn build(g: &mut Game) -> Panel {
    let (sentinel, scourge) = sides(g);
    let mut rows = side_lines(g, "The Sentinel", SENTINEL_OPEN, &sentinel);
    rows.extend(side_lines(g, "The Scourge", SCOURGE_OPEN, &scourge));
    Panel {
        id: PANEL.to_owned(),
        title: TITLE.to_owned(),
        text: String::new(),
        columns: vec!["Player (K/D | creeps-denies)".to_owned(), "Net worth".to_owned()],
        rows,
    }
}

fn seats(g: &Game) -> Vec<u8> {
    (FIRST_OBSERVER_SEAT..PLAYERS).filter(|&p| g.seat_start(p).is_none()).chain([SPECTATOR_SEAT]).collect()
}

pub fn refresh(g: &mut Game) {
    if modes::has(g, "oi") {
        if g.r.m.observer.shown.take().is_some() {
            close_panel(g, PANEL, None);
        }
        return;
    }
    let panel = build(g);
    let text = panel.encode();
    if g.r.m.observer.shown.as_ref() == Some(&text) {
        return;
    }
    g.r.m.observer.shown = Some(text);
    for seat in seats(g) {
        panel.show(g, Some(seat));
    }
}

pub fn on_tick(g: &mut Game) {
    if g.ticks() % TICKS == 0 {
        refresh(g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::stats::{self, fixture};

    #[test]
    fn observers_see_each_side_summed_above_its_players() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        stats::add(g, hero, "st_creep", 12);
        stats::add(g, hero, "st_deny", 3);
        let panel = build(g);
        assert_eq!(panel.rows[0][0], format!("{SENTINEL_OPEN}The Sentinel (0/0 | 12-3){CLOSE}"));
        assert!(panel.rows[1][0].ends_with("(0/0 | 12-3)"), "{:?}", panel.rows[1]);
    }

    #[test]
    fn an_unchanged_table_is_not_sent_again() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        refresh(g);
        let sent = g.r.out.len();
        assert!(sent > 0);
        refresh(g);
        assert_eq!(g.r.out.len(), sent);
    }
}
