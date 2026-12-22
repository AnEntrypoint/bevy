use super::game::{Game, PLAYERS};
use super::match_stats;

#[derive(Default)]
pub struct State {
    had_ancient: [bool; PLAYERS as usize],
}

fn standing_owners(g: &Game) -> [bool; PLAYERS as usize] {
    let mut standing = [false; PLAYERS as usize];
    for unit in 0..g.unit_count() {
        if g.alive(unit) && g.is_building(unit) {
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
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_side_loses_only_after_its_last_building_fell() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        assert_eq!(on_check_win(g), None);
        let loser = (0..PLAYERS).find(|&p| g.r.m.win.had_ancient[usize::from(p)]).expect("a side with buildings");
        let mine: Vec<usize> = (0..g.unit_count()).filter(|&u| g.is_building(u) && g.owner(u) == loser).collect();
        for unit in mine {
            g.w.alive[unit] = 0;
        }
        let foe = (0..PLAYERS).find(|&p| p != loser && g.hostile(loser, p)).expect("an enemy");
        assert_eq!(on_check_win(g), u8::try_from(g.team(foe)).ok());
    }
}
