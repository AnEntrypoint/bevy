use std::collections::BTreeMap;

use super::action::RuleAction;
use super::bounty;
use super::game::{Game, PLAYERS};

const GIVEN: &str = "commend_given";
const RECEIVED: &str = "commend_received";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub given: Option<u8>,
    pub received: BTreeMap<u8, i64>,
}

pub fn give(g: &mut Game, sender: u8, target: u8) -> Result<(), &'static str> {
    if g.winner().is_none_or(|side| side < 0) {
        return Err("notover");
    }
    if target >= PLAYERS {
        return Err("target");
    }
    if target == sender {
        return Err("self");
    }
    let (Some(hero), Some(recipient)) = (bounty::hero_of(g, sender), bounty::hero_of(g, target)) else { return Err("nohero") };
    if g.counter(hero, GIVEN) > 0 {
        return Err("used");
    }
    g.set_counter(hero, GIVEN, i64::from(target) + 1);
    let held = g.counter(recipient, RECEIVED);
    g.set_counter(recipient, RECEIVED, held + 1);
    Ok(())
}

pub fn view(g: &Game, viewer: u8) -> View {
    let mut heroes: BTreeMap<u8, usize> = BTreeMap::new();
    for unit in (0..g.unit_count()).filter(|&u| g.is_attributed(u)) {
        heroes.entry(g.owner(unit)).or_insert(unit);
    }
    let count = |player: u8, key: &str| heroes.get(&player).map_or(0, |&hero| g.counter(hero, key));
    let given = Some(count(viewer, GIVEN)).filter(|&n| n > 0).and_then(|n| u8::try_from(n - 1).ok());
    let received = (0..PLAYERS).map(|p| (p, count(p, RECEIVED))).collect();
    View { given, received }
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    if let RuleAction::Commend { seat } = action {
        if let Err(reason) = give(g, player, *seat) {
            g.ui_event("commend_refused", Some(player), 0, 0, reason);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::stats::fixture;

    #[test]
    fn one_commendation_per_player_and_only_after_the_match() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        assert_eq!(give(g, 0, 1), Err("notover"));
        g.declare(0);
        assert_eq!(give(g, 0, 0), Err("self"));
        assert_eq!(give(g, 0, PLAYERS), Err("target"));
        assert_eq!(give(g, 0, 15), Err("nohero"));
        assert_eq!(give(g, 0, 1), Ok(()));
        assert_eq!(give(g, 0, 1), Err("used"));
        let seen = view(g, 0);
        assert_eq!((seen.given, seen.received[&1], seen.received[&0]), (Some(1), 1, 0));
    }
}
