use std::collections::BTreeMap;

use super::game::{Fx, Game, NEUTRAL};

const PENALTY_PCT: i64 = 40;
const RELIABLE: &str = "reliable_gold";
const PENALTY: &str = "buyback_penalty_until";
const EARNED: &str = "st_gold_earned";
const ALL_RELIABLE: i64 = -1;

#[derive(Default)]
pub struct State {
    hero_ids: Vec<usize>,
    every_hero_id: Vec<usize>,
    hero_by_player: BTreeMap<u8, usize>,
    counted_units: Option<usize>,
    window: Option<BTreeMap<u8, (i64, i64)>>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Credit {
    pub player: u8,
    pub gold: i64,
    pub reliable: i64,
    pub at: Option<usize>,
    pub text: bool,
}

pub fn forget(g: &mut Game) {
    g.r.m.bounty.counted_units = None;
}

pub fn open_window(g: &mut Game) {
    g.r.m.bounty.window = Some(BTreeMap::new());
}

pub fn close_window(g: &mut Game) -> BTreeMap<u8, (i64, i64)> {
    g.r.m.bounty.window.take().unwrap_or_default()
}

fn refresh(g: &mut Game) {
    let made = g.units_made();
    if g.r.m.bounty.counted_units == Some(made) {
        return;
    }
    let mut state = std::mem::take(&mut g.r.m.bounty);
    state.counted_units = Some(made);
    state.hero_ids.clear();
    state.every_hero_id.clear();
    state.hero_by_player.clear();
    for unit in (0..g.unit_count()).filter(|&u| g.is_attributed(u)) {
        state.every_hero_id.push(unit);
        let player = g.owner(unit);
        if player != NEUTRAL {
            state.hero_ids.push(unit);
            state.hero_by_player.entry(player).or_insert(unit);
        }
    }
    g.r.m.bounty = state;
}

pub fn heroes(g: &mut Game) -> Vec<usize> {
    refresh(g);
    g.r.m.bounty.hero_ids.clone()
}

pub fn heroes_of_every_owner(g: &mut Game) -> Vec<usize> {
    refresh(g);
    g.r.m.bounty.every_hero_id.clone()
}

pub fn hero_of(g: &mut Game, player: u8) -> Option<usize> {
    refresh(g);
    g.r.m.bounty.hero_by_player.get(&player).copied()
}

pub fn record_earned(g: &mut Game, hero: Option<usize>, gold: i64) {
    if let Some(hero) = hero {
        let total = g.counter(hero, EARNED) + gold;
        g.set_counter(hero, EARNED, total);
    }
}

pub fn earned(g: &Game, hero: usize) -> i64 {
    g.counter(hero, EARNED)
}

pub fn reliable_gold(g: &mut Game, player: u8) -> i64 {
    match hero_of(g, player) {
        Some(hero) => g.counter(hero, RELIABLE).min(g.gold(player)).max(0),
        None => 0,
    }
}

pub fn spend_reliable(g: &mut Game, player: u8, gold: i64) {
    if let Some(hero) = hero_of(g, player) {
        let left = (g.counter(hero, RELIABLE) - gold).max(0);
        g.set_counter(hero, RELIABLE, left);
    }
}

pub fn clamp_reliable(g: &mut Game) {
    for hero in heroes(g) {
        let held = g.counter(hero, RELIABLE);
        let player = g.owner(hero);
        let bank = g.gold(player);
        if held > bank {
            g.set_counter(hero, RELIABLE, bank.max(0));
        }
    }
}

fn gold_text(g: &mut Game, at: usize, text: String) {
    g.effect(Fx { kind: "gold_text".to_owned(), target: Some(at), text, colour: "gold".to_owned(), ..Fx::default() });
}

pub fn credit(g: &mut Game, c: &Credit) -> i64 {
    let hero = hero_of(g, c.player);
    let penalised = hero.is_some_and(|h| g.counter(h, PENALTY) > g.ticks());
    let gold = if penalised { (c.gold * PENALTY_PCT).div_euclid(100) } else { c.gold };
    if gold <= 0 {
        return 0;
    }
    g.cmd_add_gold(c.player, gold);
    record_earned(g, hero, gold);
    if let Some(window) = g.r.m.bounty.window.as_mut() {
        window.entry(c.player).or_default().0 += gold;
    }
    let reliable = if c.reliable == ALL_RELIABLE { gold } else { c.reliable };
    if let Some(hero) = hero.filter(|_| reliable > 0) {
        let held = g.counter(hero, RELIABLE) + reliable;
        g.set_counter(hero, RELIABLE, held);
    }
    if let Some(at) = c.at.filter(|_| c.text) {
        gold_text(g, at, format!("+{gold}"));
    }
    gold
}

pub fn credit_enemies(g: &mut Game, victim_player: u8, gold: i64) {
    for hero in heroes(g) {
        let player = g.owner(hero);
        if g.hostile(player, victim_player) {
            credit(g, &Credit { player, gold, reliable: ALL_RELIABLE, ..Credit::default() });
        }
    }
}

pub fn debit(g: &mut Game, player: u8, gold: i64, at: Option<usize>) -> i64 {
    if gold <= 0 {
        return 0;
    }
    g.cmd_add_gold(player, -gold);
    if let Some(window) = g.r.m.bounty.window.as_mut() {
        window.entry(player).or_default().1 += gold;
    }
    if let Some(at) = at {
        gold_text(g, at, format!("-{gold}"));
    }
    gold
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::*;

    #[test]
    fn a_hero_that_bought_back_earns_forty_percent_and_whole_payments_are_reliable() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let mut g = Game { w: &mut w, r: &mut r };
        assert_eq!(hero_of(&mut g, 0), Some(hero));
        open_window(&mut g);
        assert_eq!(credit(&mut g, &Credit { player: 0, gold: 101, reliable: -1, ..Credit::default() }), 101);
        assert_eq!(g.counter(hero, RELIABLE), 101);
        let until = g.ticks() + 1;
        g.set_counter(hero, PENALTY, until);
        assert_eq!(credit(&mut g, &Credit { player: 0, gold: 101, ..Credit::default() }), 40);
        assert_eq!(g.counter(hero, RELIABLE), 101);
        assert_eq!(earned(&g, hero), 141);
        assert_eq!(debit(&mut g, 0, 30, None), 30);
        assert_eq!(close_window(&mut g).get(&0), Some(&(141, 30)));
        assert!(close_window(&mut g).is_empty());
    }

    #[test]
    fn reliable_gold_never_exceeds_the_bank_and_enemies_alone_share_a_team_payment() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let (victim, enemy) = (fixture::hero(&w, 0), fixture::hero(&w, 1));
        let mut g = Game { w: &mut w, r: &mut r };
        let bank = g.gold(0);
        g.set_counter(victim, RELIABLE, bank + 500);
        assert_eq!(reliable_gold(&mut g, 0), bank);
        clamp_reliable(&mut g);
        assert_eq!(g.counter(victim, RELIABLE), bank);
        spend_reliable(&mut g, 0, bank + 1);
        assert_eq!(g.counter(victim, RELIABLE), 0);
        credit_enemies(&mut g, 0, 160);
        assert_eq!(earned(&g, enemy), 160);
        assert_eq!(earned(&g, victim), 0);
    }
}
