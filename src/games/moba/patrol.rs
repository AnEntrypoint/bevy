use super::action::RuleAction;
use super::game::Game;
use super::{courier, spells, units};

const ORDER_PATROL: u8 = 3;

pub fn start(g: &mut Game, unit: usize, x: i64, y: i64) {
    g.queue_clear(unit);
    g.issue_order(unit, ORDER_PATROL, x, y);
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    let RuleAction::Patrol { unit, x, y } = *action else { return };
    if units::own(g, unit, player) || courier::shared(g, unit, player) {
        spells::forget_parked(g, player, unit);
        if g.holds_fire(unit) {
            g.set_hold_fire(unit, false);
        }
        start(g, unit, x, y);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_patrol_order_is_taken_from_the_owner_and_refused_from_the_enemy() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        let (x, y) = g.position(hero);
        let action = RuleAction::Patrol { unit: hero, x: x + 5 * 65536, y };
        g.set_hold_fire(hero, true);
        on_action(g, 1, &action);
        assert!(g.holds_fire(hero));
        on_action(g, 0, &action);
        assert!(!g.holds_fire(hero));
        assert_eq!(g.order_of(hero).kind, ORDER_PATROL);
    }
}
