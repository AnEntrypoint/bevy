use jayzee_engine::world::EngineWorld;

use super::game::Game;

const NOBODY: i64 = -1;
const COUNTERS_HOLDING_A_UNIT_PLUS_ONE: [&str; 19] = [
    "aphotic_source",
    "duel_foe",
    "faith_to",
    "flux_source",
    "frost_source",
    "grip_target",
    "homing_target",
    "hunger_source",
    "ion_source",
    "lasso_target",
    "nightmare_source",
    "persuaded_by",
    "poison_source",
    "rage_source",
    "rupture_source",
    "spear_source",
    "spider_by",
    "stampede_source",
    "track_source",
];
const COUNTERS_HOLDING_A_UNIT: [&str; 6] = ["bond_caster", "burn_source", "fervor_target", "mine_caster", "napalm_source", "plague_source"];

pub fn vacate_long_dead_units(g: &mut Game) {
    if !g.r.live {
        return;
    }
    g.w.note_dead_units();
    let mut gone = g.w.slots_to_vacate();
    if gone.is_empty() {
        return;
    }
    for &unit in &gone {
        g.w.vacate(unit);
        g.r.forget_unit(unit);
    }
    gone.sort_unstable();
    clear_counters_naming(g.w, &gone);
}

fn clear_counters_naming(w: &mut EngineWorld, gone: &[usize]) {
    let left = |value: i64| usize::try_from(value).is_ok_and(|unit| gone.binary_search(&unit).is_ok());
    for ((_, name), value) in &mut w.counters {
        if left(*value - 1) && COUNTERS_HOLDING_A_UNIT_PLUS_ONE.contains(&name.as_str()) {
            *value = 0;
        } else if left(*value) && COUNTERS_HOLDING_A_UNIT.contains(&name.as_str()) {
            *value = NOBODY;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::spells::field::Field;
    use super::*;
    use jayzee_engine::hash::live_hash;
    use jayzee_engine::slot_reuse::REST_TICKS;

    const CAP: usize = 1024;

    fn birth(f: &mut Field) -> Option<usize> {
        let creep = f.w.cat.unit_index("creep").expect("a creep") as u32;
        let (x, y) = (f.w.pos_x[f.caster], f.w.pos_y[f.caster]);
        f.w.spawn_for(0, creep, x, y)
    }

    fn live_field() -> Field {
        let mut f = Field::duel();
        f.w.cat.limit = 0;
        f.r.live = true;
        f.r.on_tick(&mut f.w);
        f
    }

    fn bury(f: &mut Field) {
        for unit in f.w.cat.placements.len()..f.w.n {
            if f.w.alive[unit] != 0 && !f.w.is_attributed(unit) && f.w.groups.member[unit] == 0 {
                assert!(f.w.remove_unit(unit));
            }
        }
    }

    fn a_long_war() -> (Field, usize) {
        let mut f = live_field();
        let first = birth(&mut f).expect("the first creep");
        f.r.on_tick(&mut f.w);
        while f.w.units_made() < 4 * CAP {
            for _ in 0..4 {
                birth(&mut f).expect("a slot is always free");
            }
            f.r.on_tick(&mut f.w);
            bury(&mut f);
            f.w.ticks += 16;
            f.r.on_tick(&mut f.w);
        }
        (f, first)
    }

    #[test]
    fn a_live_match_makes_units_far_past_the_cap_and_both_peers_choose_the_same_slots() {
        let ((a, first), (b, _)) = (a_long_war(), a_long_war());
        assert_eq!(a.w.n, CAP);
        assert!(a.w.slots.reused as usize > 2 * CAP);
        assert!(!a.w.is_vacant(a.caster) && !a.w.is_vacant(a.foe) && !a.w.is_vacant(0));
        assert!(a.w.slots.dead_since[first] == 0 || a.w.slots.dead_since[first] > REST_TICKS, "the first creep's slot was used again");
        assert_eq!(live_hash(&a.w), live_hash(&b.w));
        assert_eq!(a.w.slots.free, b.w.slots.free);
    }

    #[test]
    fn a_recorded_match_never_reuses_a_slot() {
        let mut f = live_field();
        f.r.live = false;
        while birth(&mut f).is_some() {}
        bury(&mut f);
        f.r.on_tick(&mut f.w);
        f.w.ticks += 2 * REST_TICKS;
        f.r.on_tick(&mut f.w);
        assert_eq!((birth(&mut f), f.w.slots.reused), (None, 0));
    }

    #[test]
    fn the_rules_hold_nothing_of_a_unit_whose_slot_is_used_again() {
        let mut f = live_field();
        let old = birth(&mut f).expect("the former unit");
        let (hero, foe) = (f.caster, f.foe);
        f.r.on_tick(&mut f.w);
        while birth(&mut f).is_some() {}
        bury(&mut f);
        f.r.on_tick(&mut f.w);
        assert!(f.r.died_at.contains_key(&old) && f.r.upgraded.contains_key(&old));
        f.w.set_counter(hero, "grip_target", old as i64 + 1);
        f.w.set_counter(foe, "plague_source", old as i64);
        f.w.set_counter(foe, "souls", old as i64);
        f.r.redirect.auto.insert(hero, old as i32);
        f.r.redirect.holds.insert(hero, (old, 1));
        f.r.hold_at.insert(old, 3);
        f.r.hidden.insert(old);
        f.r.m.attack_spells.burning.insert(old);
        f.w.ticks += REST_TICKS;
        vacate_long_dead_units(&mut f.game());
        assert!(f.w.is_vacant(old));
        assert_eq!((f.w.counter(hero, "grip_target"), f.w.counter(foe, "plague_source"), f.w.counter(foe, "souls")), (0, NOBODY, old as i64));
        assert_eq!(f.r.redirect.auto.get(&hero), Some(&-1));
        assert!(!f.r.redirect.holds.contains_key(&hero) && !f.r.hidden.contains(&old));
        assert!(!f.r.died_at.contains_key(&old) && !f.r.hold_at.contains_key(&old) && !f.r.upgraded.contains_key(&old));
        assert!(!f.r.m.attack_spells.burning.contains(&old) && f.r.last_seen[old].is_none());
        while !f.w.slots.taken_over.contains(&(old as u32)) {
            birth(&mut f).expect("a vacated slot");
        }
        f.r.on_tick(&mut f.w);
        assert!(f.r.upgraded.contains_key(&old) && f.r.last_seen[old].is_some(), "the new unit is met like any other");
        assert!(!f.w.slots.taken_over.contains(&(old as u32)));
    }
}
