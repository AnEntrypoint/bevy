use std::collections::BTreeMap;

use super::announce_sounds;
use super::game::Game;

#[derive(Default)]
pub struct State {
    seen_level: BTreeMap<usize, i64>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { seen_level } = self;
        seen_level.remove(&unit);
    }
}

pub fn on_tick(g: &mut Game) {
    for unit in 0..g.unit_count() {
        if !g.is_hero(unit) {
            continue;
        }
        let level = g.level_of(unit);
        let before = g.r.m.levelup.seen_level.insert(unit, level);
        if before.is_some_and(|seen| level > seen) {
            g.refresh_attr_stats(unit);
            let player = g.owner(unit);
            announce_sounds::sound(g, "ui_levelup", Some(player));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn a_hero_is_seen_first_and_celebrated_only_when_its_level_rises() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let hero = fixture::hero(g, 0);
        on_tick(g);
        assert!(g.r.out.is_empty());
        let level = g.level_of(hero);
        g.r.m.levelup.seen_level.insert(hero, level - 1);
        on_tick(g);
        assert!(!g.r.out.is_empty());
        assert_eq!(g.r.m.levelup.seen_level[&hero], level);
    }
}
