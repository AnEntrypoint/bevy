use std::collections::BTreeMap;

use super::action::RuleAction;
use super::forms;
use super::game::{ticks_of, Game, PLAYERS};
use super::match_stats;
use super::ui_fill;

const SHARE_PERIOD_S: f64 = 2.0;
const SHARE_FLOOR: i64 = 20;
const MESSAGE_SECONDS: f64 = 25.0;
pub const RETURN_WITHIN_S: f64 = 300.0;
const STAYS_S: f64 = 60.0;

struct Return {
    at: i64,
    time_left: i64,
}

#[derive(Default)]
pub struct State {
    given_up_at: BTreeMap<u8, i64>,
    returned: BTreeMap<u8, Return>,
    winner: Option<u8>,
}

fn is_human_seat(g: &Game, player: u8) -> bool {
    g.seat_start(player).is_some() && !g.is_computer(player)
}

fn hero_kind(g: &Game, player: u8) -> Option<String> {
    g.units(Some(player)).into_iter().find(|&unit| g.is_hero(unit)).map(|unit| forms::own_kind(g.r.pack, &g.unit_kind(unit)).to_owned())
}

fn has_given_up(g: &Game, player: u8) -> bool {
    g.r.m.leave.given_up_at.get(&player).is_some_and(|&at| g.ticks() >= at)
}

fn mates(g: &Game, player: u8) -> Vec<u8> {
    (0..PLAYERS)
        .filter(|&other| other != player && is_human_seat(g, other) && !g.r.m.leave.given_up_at.contains_key(&other) && g.team(other) == g.team(player))
        .collect()
}

fn side_has_humans(g: &Game, side: i64) -> bool {
    (0..PLAYERS).any(|player| is_human_seat(g, player) && g.team(player) == side && !has_given_up(g, player))
}

fn share_gold(g: &mut Game) {
    let given_up: Vec<u8> = g.r.m.leave.given_up_at.keys().copied().filter(|&player| has_given_up(g, player)).collect();
    for player in given_up {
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
    if player >= PLAYERS || g.ticks() == 0 || !is_human_seat(g, player) || g.r.m.leave.given_up_at.contains_key(&player) {
        return;
    }
    let now = g.ticks();
    let short_stay = g.r.m.leave.returned.remove(&player).filter(|back| now - back.at < i64::from(ticks_of(STAYS_S)));
    let at = now + short_stay.map_or(i64::from(ticks_of(RETURN_WITHIN_S)), |back| back.time_left);
    g.r.m.leave.given_up_at.insert(player, at);
    g.r.m.units.left.insert(player);
    tell_of(g, player, "has left the game");
}

fn tell_of(g: &mut Game, player: u8, what: &str) {
    let who = match hero_kind(g, player) {
        Some(kind) => format!("{} ({})", g.player_name(player), ui_fill::hero_name(g.r.pack, &kind)),
        None => g.player_name(player),
    };
    g.message(None, &format!("{who} {what}"), MESSAGE_SECONDS);
}

pub fn give_up(g: &mut Game, player: u8) {
    on_left(g, player);
    let now = g.ticks();
    if let Some(at) = g.r.m.leave.given_up_at.get_mut(&player) {
        *at = now;
    }
}

fn concede_for(g: &mut Game, player: u8) {
    let side = g.team(player);
    if side_has_humans(g, side) {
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
    if g.r.m.leave.winner.is_some() {
        return;
    }
    if let Some(gives_up_at) = g.r.m.leave.given_up_at.remove(&player) {
        let at = g.ticks();
        g.r.m.leave.returned.insert(player, Return { at, time_left: (gives_up_at - at).max(0) });
        g.r.m.units.left.remove(&player);
        tell_of(g, player, "is back in the game");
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
    let given_up = (0..PLAYERS).find(|&player| g.r.m.leave.winner.is_none() && has_given_up(g, player) && !side_has_humans(g, g.team(player)));
    if let Some(player) = given_up {
        concede_for(g, player);
    }
    g.r.m.leave.winner
}

#[cfg(test)]
mod tests {
    use jayzee_engine::diplomacy::{CONTROLLER_COMPUTER, CONTROLLER_HUMAN};

    use super::super::game::Out;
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
            on_action(g, player, &RuleAction::PeerLeft { player });
            assert!(g.r.m.units.left.contains(&player));
        }
        let late = ticks_of(RETURN_WITHIN_S);
        g.w.ticks += late - 1;
        assert_eq!(on_check_win(g), None, "a player may come back within the time");
        g.w.ticks += 1;
        assert!(on_check_win(g).is_some_and(|side| i64::from(side) != g.team(0)));
    }

    #[test]
    fn computers_get_no_share_and_do_not_keep_their_side_in_the_match() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        for player in 0..PLAYERS {
            g.w.controller[usize::from(player)] = CONTROLLER_HUMAN;
        }
        let side: Vec<u8> = (0..PLAYERS).filter(|&p| is_human_seat(g, p) && g.team(p) == g.team(0)).collect();
        assert_eq!(mates(g, 0).len(), side.len() - 1);
        for &player in side.iter().filter(|&&player| player != 0) {
            g.w.controller[usize::from(player)] = CONTROLLER_COMPUTER;
        }
        assert!(mates(g, 0).is_empty());
        on_action(g, 0, &RuleAction::PeerLeft { player: 0 });
        assert_eq!(on_check_win(g), None);
        give_up(g, 0);
        assert!(on_check_win(g).is_some_and(|won| i64::from(won) != g.team(0)));
    }

    #[test]
    fn a_player_who_leaves_is_named_like_on_the_scoreboard_with_the_hero_by_name() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        g.w.controller[1] = CONTROLLER_HUMAN;
        let kind = hero_kind(g, 1).expect("a hero");
        on_action(g, 1, &RuleAction::PeerLeft { player: 1 });
        for _ in 0..2 {
            on_action(g, 1, &RuleAction::PeerBack { player: 1 });
        }
        let said: Vec<String> = g
            .r
            .out
            .iter()
            .filter_map(|out| match out {
                Out::Message { text, .. } => Some(text.clone()),
                _ => None,
            })
            .collect();
        let who = format!("Player 2 ({})", ui_fill::hero_name(g.r.pack, &kind));
        assert_eq!(said, [format!("{who} has left the game"), format!("{who} is back in the game")]);
    }

    #[test]
    fn the_gold_of_a_player_who_reloads_stays_theirs() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        for player in 0..PLAYERS {
            g.w.controller[usize::from(player)] = CONTROLLER_HUMAN;
        }
        on_action(g, 0, &RuleAction::PeerLeft { player: 0 });
        assert!(!has_given_up(g, 0) && mates(g, 2).iter().all(|&mate| mate != 0));
        on_action(g, 0, &RuleAction::PeerBack { player: 0 });
        g.w.ticks += 2 * ticks_of(RETURN_WITHIN_S);
        assert!(!has_given_up(g, 0));
        assert_eq!(on_check_win(g), None);
    }

    #[test]
    fn short_returns_do_not_start_the_five_minutes_again_and_a_stay_does() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        for player in 0..PLAYERS {
            g.w.controller[usize::from(player)] = if player == 0 { CONTROLLER_HUMAN } else { CONTROLLER_COMPUTER };
        }
        let (left, back) = (RuleAction::PeerLeft { player: 0 }, RuleAction::PeerBack { player: 0 });
        let away = ticks_of(RETURN_WITHIN_S / 3.0);
        for _ in 0..2 {
            on_action(g, 0, &left);
            g.w.ticks += away;
            on_action(g, 0, &back);
            g.w.ticks += ticks_of(STAYS_S) - 1;
            assert_eq!(on_check_win(g), None);
        }
        on_action(g, 0, &left);
        g.w.ticks += away - 1;
        assert_eq!(on_check_win(g), None);
        on_action(g, 0, &back);
        g.w.ticks += ticks_of(STAYS_S);
        on_action(g, 0, &left);
        g.w.ticks += ticks_of(RETURN_WITHIN_S) - 1;
        assert_eq!(on_check_win(g), None, "a player who stayed has the whole time again");
        on_action(g, 0, &back);
        on_action(g, 0, &left);
        g.w.ticks += 1;
        assert!(on_check_win(g).is_some_and(|side| i64::from(side) != g.team(0)), "one tick was left");
    }

    #[test]
    fn a_seat_that_comes_back_is_no_longer_gone() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        g.r.m.leave.given_up_at.insert(3, 0);
        g.r.m.units.left.insert(3);
        on_action(g, 3, &RuleAction::PeerBack { player: 3 });
        assert!(g.r.m.leave.given_up_at.is_empty() && !g.r.m.units.left.contains(&3));
    }
}
