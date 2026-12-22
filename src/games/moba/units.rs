use std::collections::{BTreeMap, BTreeSet};

use super::game::Game;

#[derive(Default)]
pub struct State {
    pub left: BTreeSet<u8>,
    pub shared: BTreeMap<u8, BTreeSet<u8>>,
}

pub fn own(g: &Game, unit: usize, who: u8) -> bool {
    if !g.alive(unit) {
        return false;
    }
    let owner = g.owner(unit);
    if owner == who {
        return true;
    }
    let state = &g.r.m.units;
    if state.shared.get(&owner).is_some_and(|grants| grants.contains(&who)) {
        return true;
    }
    state.left.contains(&owner) && g.team(owner) == g.team(who)
}

pub fn hero_of(g: &Game, ids: &[usize], who: u8) -> Option<usize> {
    ids.iter().copied().find(|&id| own(g, id, who) && g.is_hero(id))
}

#[cfg(test)]
pub(crate) mod fixture {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::world::EngineWorld;

    use crate::shell::seam::Engine;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const SETTLE_TICKS: usize = 200;

    pub fn loaded() -> EngineWorld {
        load_native(IMAGE, RULES, 1024).expect("moba loads")
    }

    pub fn drafted(seats: &[u8]) -> EngineWorld {
        let mut w = loaded();
        for _ in 0..SETTLE_TICKS {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        Engine::draft_heroes(&mut w, seats);
        w
    }

    pub fn hero(w: &EngineWorld, player: u8) -> usize {
        (0..w.n).find(|&u| w.alive[u] != 0 && w.is_attributed(u) && w.player[u] == player).expect("a drafted hero of the player")
    }

    pub fn of_kind(w: &EngineWorld, kind: &str, player: u8) -> Vec<usize> {
        (0..w.n)
            .filter(|&u| w.alive[u] != 0 && w.player[u] == player)
            .filter(|&u| usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).is_some_and(|def| w.cat.name(def.name) == kind))
            .collect()
    }

    pub fn spawn_at_hero(w: &mut EngineWorld, player: u8, kind: &str) -> usize {
        let index = w.cat.unit_index(kind).expect("a kind of the catalog") as u32;
        let near = hero(w, 0);
        let (x, y) = (w.pos_x[near], w.pos_y[near]);
        w.spawn_for(player, index, x, y).expect("room for one more unit")
    }

    pub fn grant(w: &mut EngineWorld, unit: usize, item: &str) {
        let index = w.cat.item_index(item).expect("an item of the catalog");
        assert!(w.grant_item(unit, index, 1), "{item} fits the inventory");
    }

    pub fn stand_beside(w: &mut EngineWorld, unit: usize, other: usize) {
        w.pos_x[unit] = w.pos_x[other];
        w.pos_y[unit] = w.pos_y[other];
    }
}

#[cfg(test)]
mod tests {
    use super::super::game::Game;
    use super::super::rules::MobaRules;
    use super::{fixture, hero_of, own};

    #[test]
    fn a_unit_answers_to_its_owner_to_a_shared_seat_and_to_the_team_of_a_seat_that_left() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let (mine, theirs) = (fixture::hero(&w, 0), fixture::hero(&w, 1));
        w.team[2] = w.team[0];
        let mut g = Game { w: &mut w, r: &mut r };
        assert!(own(&g, mine, 0));
        assert!(!own(&g, mine, 1));
        assert!(!own(&g, mine, 2));
        g.r.m.units.shared.entry(0).or_default().insert(1);
        assert!(own(&g, mine, 1));
        g.r.m.units.shared.clear();
        g.r.m.units.left.insert(0);
        assert!(own(&g, mine, 2));
        assert!(!own(&g, mine, 1));
        assert_eq!(hero_of(&g, &[theirs, mine], 0), Some(mine));
        assert_eq!(hero_of(&g, &[theirs], 0), None);
    }
}
