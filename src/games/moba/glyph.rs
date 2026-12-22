use super::action::RuleAction;
use super::announce;
use super::game::{Death, Game, NEUTRAL, PLAYERS, TICKS};

const DURATION_TICKS: i64 = 5 * TICKS;
const COOLDOWN_TICKS: i64 = 300 * TICKS;
const TIER_ONE_TOWER: &str = "tower";
const STATUS: &str = "invulnerable";
const ORDERED: &str = " ordered to use |c00ff0000Glyph of Fortification|r";
const NOTICE_SECONDS: f64 = 5.0;

#[derive(Default)]
pub struct State {
    ready_at: [i64; 2],
}

fn side_of(g: &Game, player: u8) -> usize {
    usize::from(g.team(player) != g.team(0))
}

fn protect_structures(g: &mut Game, side: usize) {
    for unit in g.units(None) {
        let owner = g.owner(unit);
        if owner != NEUTRAL && g.is_structure(unit) && side_of(g, owner) == side {
            g.apply_status(unit, STATUS, DURATION_TICKS);
        }
    }
}

fn tell_allies(g: &mut Game, who: u8, side: usize) {
    let text = format!("{}{}", announce::tag(g, who), ORDERED);
    for player in 0..PLAYERS {
        if player != who && g.seat_start(player).is_some() && side_of(g, player) == side {
            g.message(Some(player), &text, NOTICE_SECONDS);
        }
    }
}

pub fn activate(g: &mut Game, who: u8) -> Result<(), &'static str> {
    let side = side_of(g, who);
    let now = g.ticks();
    if now < g.r.m.glyph.ready_at[side] {
        return Err("cooldown");
    }
    g.r.m.glyph.ready_at[side] = now + COOLDOWN_TICKS;
    protect_structures(g, side);
    tell_allies(g, who, side);
    Ok(())
}

pub fn left_s(g: &Game, player: u8) -> i64 {
    let left = (g.r.m.glyph.ready_at[side_of(g, player)] - g.ticks()).max(0);
    (left + TICKS - 1) / TICKS
}

pub fn on_died(g: &mut Game, d: &Death) {
    if d.victim_player != NEUTRAL && g.unit_kind(d.victim) == TIER_ONE_TOWER {
        let side = side_of(g, d.victim_player);
        g.r.m.glyph.ready_at[side] = 0;
    }
}

pub fn on_action(g: &mut Game, player: u8, action: &RuleAction) {
    if let RuleAction::Glyph = action {
        if let Err(reason) = activate(g, player) {
            g.ui_event("feedback", Some(player), 0, 0, reason);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_glyph_waits_five_minutes_and_a_fallen_tower_gives_it_back() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        assert_eq!(activate(g, 0), Ok(()));
        assert_eq!(activate(g, 0), Err("cooldown"));
        assert_eq!(left_s(g, 0), COOLDOWN_TICKS / TICKS);
        assert_eq!(left_s(g, 1), 0, "the other side has its own glyph");
        let tower = fixture::unit(g, TIER_ONE_TOWER, 0);
        assert!(g.status_left(tower, STATUS) > 0);
        let d = fixture::death(g, tower, None);
        on_died(g, &d);
        assert_eq!(left_s(g, 0), 0);
    }
}
