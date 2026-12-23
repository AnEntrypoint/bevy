use super::game::{Game, PLAYERS};
use super::match_stats;

#[derive(Default)]
pub struct State {
    had_ancient: [bool; PLAYERS as usize],
}

fn standing_owners(g: &Game) -> [bool; PLAYERS as usize] {
    let mut standing = [false; PLAYERS as usize];
    for unit in 0..g.unit_count() {
        if g.alive(unit) && g.is_ancient(unit) {
            if let Some(owned) = standing.get_mut(usize::from(g.owner(unit))) {
                *owned = true;
            }
        }
    }
    standing
}

pub fn on_tick(g: &mut Game) {
    match_stats::sample_clock(g);
}

pub fn on_check_win(g: &mut Game) -> Option<u8> {
    let standing = standing_owners(g);
    for player in 0..PLAYERS {
        let at = usize::from(player);
        if standing[at] {
            g.r.m.win.had_ancient[at] = true;
        } else if g.r.m.win.had_ancient[at] {
            let foe = (0..PLAYERS).find(|&other| other != player && g.hostile(player, other));
            if let Some(foe) = foe {
                let side = u8::try_from(g.team(foe)).unwrap_or(0);
                let rows = match_stats::roster(g);
                match_stats::publish(g, &rows);
                return Some(side);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::rules::Pack;
    use super::super::spells::field::Field;
    use super::*;

    const DUELS: [(Pack, [&str; 2]); 2] = [(Pack::Moba, ["sven", "axe"]), (Pack::Bota, ["willie", "lankdad"])];

    fn structures_of(g: &Game, player: u8, ancient: bool) -> Vec<usize> {
        (0..g.unit_count()).filter(|&u| g.alive(u) && g.is_structure(u) && g.owner(u) == player && g.is_ancient(u) == ancient).collect()
    }

    fn fell(g: &mut Game, units: &[usize]) {
        for &unit in units {
            g.w.alive[unit] = 0;
        }
    }

    #[test]
    fn a_side_loses_when_its_ancient_falls_whatever_else_of_it_still_stands() {
        for (pack, heroes) in DUELS {
            for loser in 0..2 {
                let mut f = Field::in_pack(pack, heroes[0], heroes[1]);
                let g = &mut f.game();
                assert_eq!(on_check_win(g), None);
                let (ancient, others) = (structures_of(g, loser, true), structures_of(g, loser, false));
                assert!(!ancient.is_empty() && !others.is_empty(), "{}: side {loser} has an ancient and other structures", pack.name());
                fell(g, &ancient);
                assert_eq!(on_check_win(g), u8::try_from(g.team(1 - loser)).ok(), "{}: side {loser}", pack.name());
            }
        }
    }

    #[test]
    fn a_side_that_keeps_only_its_ancient_has_not_lost() {
        for (pack, heroes) in DUELS {
            let mut f = Field::in_pack(pack, heroes[0], heroes[1]);
            let g = &mut f.game();
            assert_eq!(on_check_win(g), None);
            let others = structures_of(g, 0, false);
            fell(g, &others);
            assert_eq!(on_check_win(g), None, "{}", pack.name());
        }
    }
}
