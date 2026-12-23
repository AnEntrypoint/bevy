use std::collections::BTreeSet;

use super::action::RuleAction;
use super::forms;
use super::game::{Game, PLAYERS};
use super::match_stats;

const SHARE_PERIOD_S: f64 = 2.0;
const SHARE_FLOOR: i64 = 20;
const MESSAGE_SECONDS: f64 = 25.0;

#[derive(Default)]
pub struct State {
    gone: BTreeSet<u8>,
    winner: Option<u8>,
}

fn is_human_seat(g: &Game, player: u8) -> bool {
    g.seat_start(player).is_some() && !g.is_computer(player)
}

fn hero_kind(g: &Game, player: u8) -> Option<String> {
    g.units(Some(player)).into_iter().find(|&unit| g.is_hero(unit)).map(|unit| forms::own_kind(g.r.pack, &g.unit_kind(unit)).to_owned())
}

fn mates(g: &Game, player: u8) -> Vec<u8> {
    (0..PLAYERS)
        .filter(|&other| other != player && is_human_seat(g, other) && !g.r.m.leave.gone.contains(&other) && g.team(other) == g.team(player))
        .collect()
}

fn side_has_humans(g: &Game, side: i64) -> bool {
    (0..PLAYERS).any(|player| is_human_seat(g, player) && g.team(player) == side && !g.r.m.leave.gone.contains(&player))
}

fn share_gold(g: &mut Game) {
    let gone: Vec<u8> = g.r.m.leave.gone.iter().copied().collect();
    for player in gone {
        let gold = g.gold(player);
        let rest = mates(g, player);
        if gold > SHARE_FLOOR && !rest.is_empty() {
            let part = gold / rest.len() as i64;
            g.cmd_add_gold(player, -gold);
            for mate in rest {
                g.cmd_add_gold(mate, part);
            }
        }
    }
}

fn on_left(g: &mut Game, player: u8) {
    if player >= PLAYERS || g.ticks() == 0 || !is_human_seat(g, player) || !g.r.m.leave.gone.insert(player) {
        return;
    }
    g.r.m.units.left.insert(player);
    let who = match hero_kind(g, player) {
        Some(kind) => format!("P{player} ({kind})"),
        None => format!("P{player}"),
    };
    g.message(None, &format!("{who} has left the game"), MESSAGE_SECONDS);
    let side = g.team(player);
    if g.r.m.leave.winner.is_some() || side_has_humans(g, side) {
        return;
    }
    let foe = (0..PLAYERS).find(|&other| other != player && g.seat_start(other).is_some() && g.team(other) != side);
    if let Some(foe) = foe {
        g.r.m.leave.winner = u8::try_from(g.team(foe)).ok();
        let rows = match_stats::roster(g);
        match_stats::publish(g, &rows);
    }
}

fn on_back(g: &mut Game, player: u8) {
    if g.r.m.leave.winner.is_none() && g.r.m.leave.gone.remove(&player) {
        g.r.m.units.left.remove(&player);
    }
}

pub fn on_load(g: &mut Game) {
    g.timer("leave_gold", SHARE_PERIOD_S, Some(SHARE_PERIOD_S), share_gold);
}

pub fn on_action(g: &mut Game, _player: u8, action: &RuleAction) {
    match *action {
        RuleAction::PeerLeft { player } => on_left(g, player),
        RuleAction::PeerBack { player } => on_back(g, player),
        _ => {}
    }
}

pub fn on_check_win(g: &mut Game) -> Option<u8> {
    g.r.m.leave.winner
}

#[cfg(test)]
mod tests {
    use jayzee_engine::diplomacy::CONTROLLER_HUMAN;

    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn the_side_left_without_humans_loses_and_its_seat_is_marked() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        for player in 0..PLAYERS {
            g.w.controller[usize::from(player)] = CONTROLLER_HUMAN;
        }
        assert!(is_human_seat(g, 0));
        let humans: Vec<u8> = (0..PLAYERS).filter(|&p| is_human_seat(g, p) && g.team(p) == g.team(0)).collect();
        for &player in &humans {
            assert_eq!(on_check_win(g), None);
            on_action(g, player, &RuleAction::PeerLeft { player });
            assert!(g.r.m.units.left.contains(&player));
        }
        assert!(on_check_win(g).is_some_and(|side| i64::from(side) != g.team(0)));
    }

    #[test]
    fn a_seat_that_comes_back_is_no_longer_gone() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        g.r.m.leave.gone.insert(3);
        g.r.m.units.left.insert(3);
        on_action(g, 3, &RuleAction::PeerBack { player: 3 });
        assert!(g.r.m.leave.gone.is_empty() && !g.r.m.units.left.contains(&3));
    }
}
