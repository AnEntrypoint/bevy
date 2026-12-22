use super::bounty;
use super::game::{Death, Game, PLAYERS};
use super::{hero_scale, modes};

const EASY_XP_PERCENT: i64 = 150;
const MINI_SCALE_PERCENT: i64 = 50;
const ITEM_DROP_SLOTS: i64 = 6;
const EXEMPT_FROM_ITEM_DROP: &str = "meepo_clone";

#[derive(Default)]
pub struct State {
    seated_rates_set: bool,
}

fn set_easy_xp(g: &mut Game) {
    for player in 0..PLAYERS {
        if g.seat_start(player).is_some() {
            g.set_xp_rate(player, EASY_XP_PERCENT);
        }
    }
}

fn shrink_heroes(g: &mut Game) {
    for hero in bounty::heroes(g) {
        let percent = hero_scale::percent(g.r.pack, &g.unit_kind(hero)) * MINI_SCALE_PERCENT / 100;
        if g.unit_scale(hero) != percent {
            g.set_unit_scale(hero, percent);
        }
    }
}

fn drop_random_item(g: &mut Game, hero: usize) {
    let slot = g.random(ITEM_DROP_SLOTS) as usize;
    let (x, y) = g.position(hero);
    for row in g.unit_items(hero).into_iter().filter(|row| row.slot == slot) {
        let count = row.count.max(1);
        for _ in 0..count {
            g.consume_item_charge(hero, slot);
        }
        g.cmd_drop_ground(&row.name, count, x, y);
    }
}

pub fn on_tick(g: &mut Game) {
    if g.ticks() < 1 {
        return;
    }
    if !g.r.m.mode_rules.seated_rates_set {
        g.r.m.mode_rules.seated_rates_set = true;
        if modes::has(g, "em") {
            set_easy_xp(g);
        }
    }
    if modes::has(g, "mi") {
        shrink_heroes(g);
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    if modes::has(g, "id") && g.is_hero(d.victim) && g.unit_kind(d.victim) != EXEMPT_FROM_ITEM_DROP {
        drop_random_item(g, d.victim);
    }
}

#[cfg(test)]
mod tests {
    use super::super::dispatch::apply_queued;
    use super::super::game::{Death, Game};
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::super::{hero_scale, modes};
    use super::{on_died, on_tick};

    #[test]
    fn mini_heroes_are_half_their_own_size_and_heroes_keep_it_without_the_mode() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let mut g = Game { w: &mut w, r: &mut r };
        let before = g.unit_scale(hero);
        on_tick(&mut g);
        assert_eq!(g.unit_scale(hero), before);
        modes::set_codes(&mut g, &["mi"]).expect("mini heroes");
        on_tick(&mut g);
        apply_queued(&mut g);
        let own = hero_scale::percent(g.r.pack, &g.unit_kind(hero));
        assert_eq!(g.unit_scale(hero), own / 2);
    }

    #[test]
    fn item_drop_takes_one_slot_from_a_fallen_hero_and_nothing_without_the_mode() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        for item in ["broadsword", "claymore", "chainmail", "javelin", "platemail", "gloves"] {
            fixture::grant(&mut w, hero, item);
        }
        let mut g = Game { w: &mut w, r: &mut r };
        let held = g.unit_items(hero).len();
        let death = Death { victim: hero, victim_player: 0, killer: None, killer_player: None, bounty: 0, killer_attributed: false };
        on_died(&mut g, &death);
        assert_eq!(g.unit_items(hero).len(), held);
        modes::set_codes(&mut g, &["id"]).expect("item drop");
        on_died(&mut g, &death);
        apply_queued(&mut g);
        assert_eq!(g.unit_items(hero).len(), held - 1);
    }
}
