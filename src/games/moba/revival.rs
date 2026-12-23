use jayzee_engine::replay_commands::Command;
use jayzee_engine::spell::S_DAMAGE;

use super::game::Game;
use super::trigger_spells::{NECRO_DAMAGE_PER_SOUL, S_STRENGTH_BONUS};
use super::{forms, hero_stats, item_forms, runes};

struct Kept {
    counter: &'static str,
    code: usize,
    each: i64,
}

const KEPT: [Kept; 3] = [
    Kept { counter: "flesh_strength", code: S_STRENGTH_BONUS, each: 1 },
    Kept { counter: "souls", code: S_DAMAGE, each: NECRO_DAMAGE_PER_SOUL },
    Kept { counter: "duel_won", code: S_DAMAGE, each: 1 },
];

const ENDED: [&str; 42] = [
    "atrophy_count",
    "atrophy_damage",
    "blood_resist",
    "blood_speed",
    "bottle_regen_hp",
    "bottle_regen_mana",
    "bottle_regen_until",
    "cloak_lost",
    "deny_mark_until",
    "fervor_bonus",
    "fervor_set",
    "fervor_stacks",
    "fiery_attack",
    "fiery_move",
    "fiery_stacks",
    "form_spec",
    "form_speed",
    "frost_attack",
    "frost_speed",
    "goo_armor",
    "goo_stacks",
    "hunger_speed",
    "hunter_attack_speed_pct",
    "hunter_speed_pct",
    "marksman_agility",
    "napalm_slow_amount",
    "odds_move",
    "overcharge_on",
    "overcharge_speed",
    "overload_due",
    "rift_bonus",
    "sigil_due",
    "stampede_speed",
    "surge_speed",
    "track_speed",
    "trueshot_damage",
    "untouchable_amount",
    "voodoo_on",
    "warpath_attack",
    "warpath_count",
    "warpath_damage",
    "warpath_move",
];

fn end_timed_bonuses(g: &mut Game, unit: usize) {
    for counter in ENDED {
        if g.counter(unit, counter) != 0 {
            g.set_counter(unit, counter, 0);
        }
    }
    g.r.m.trigger_spells.warpath.remove(&unit);
    g.r.m.trigger_spells_a_b.atrophy.remove(&unit);
    g.r.m.deny_mark.marked.retain(|&marked| marked != unit);
    runes::forget(g, unit);
    forms::return_to_base(g, unit);
}

fn give_kept_bonuses_again(g: &mut Game, unit: usize) {
    for kept in KEPT {
        let held = g.counter(unit, kept.counter);
        if held != 0 {
            g.add_stat(unit, kept.code, held * kept.each);
        }
    }
    if item_forms::is_blessed(g, unit) {
        item_forms::add_blessing(g, unit);
    }
}

pub fn returned(g: &mut Game, unit: usize) {
    g.r.m.heroes.fallen.remove(&unit);
    g.r.queued.retain(|cmd| !matches!(cmd, Command::AddStat { unit: to, .. } if *to == unit));
    hero_stats::forget(g, unit);
    end_timed_bonuses(g, unit);
    give_kept_bonuses_again(g, unit);
}

pub fn settle(g: &mut Game) {
    let back: Vec<usize> = g.r.m.heroes.fallen.iter().copied().filter(|&unit| g.alive(unit)).collect();
    for unit in back {
        returned(g, unit);
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::fixed;
    use jayzee_engine::spell::{S_ATTACK_SPEED, S_HEALTH, S_HEALTH_REGEN};

    use super::super::dispatch::apply_queued;
    use super::super::spells::field::Field;
    use super::super::trigger_spells::move_stat;
    use super::super::{heroes, toggle_spells};
    use super::*;
    use crate::shell::seam::Engine;

    const OVERCHARGE: &str = "wisp_overcharge";
    const SETTLE_TICKS: usize = 4;
    const LONGEST_RESPAWN_TICKS: usize = 120 * 16;

    fn fall(f: &mut Field) {
        let hero = f.caster;
        f.w.hp[hero] = 0;
        f.w.alive[hero] = 0;
        let g = &mut f.game();
        assert!(heroes::on_unit_died(g, hero).is_some());
        let now = g.ticks();
        runes::tick(g, now);
        toggle_spells::on_tick(g);
        settle(g);
        assert!(g.r.m.heroes.fallen.contains(&hero), "a dead hero has not returned");
    }

    fn stand_up(f: &mut Field) {
        let hero = f.caster;
        let (x, y) = (f.w.pos_x[hero], f.w.pos_y[hero]);
        assert!(f.w.revive_at_point(hero, x, y), "the engine returns the hero");
        let g = &mut f.game();
        settle(g);
        settle(g);
        let now = g.ticks();
        runes::tick(g, now);
        apply_queued(g);
    }

    #[test]
    fn permanent_stacks_are_given_again_once_after_every_death() {
        let mut f = Field::duel();
        let hero = f.caster;
        let strengths = |f: &mut Field| [S_DAMAGE, S_HEALTH, S_STRENGTH_BONUS].map(|code| f.game().stat_value(hero, code));
        let bare = strengths(&mut f);
        let g = &mut f.game();
        move_stat(g, hero, S_STRENGTH_BONUS, "flesh_strength", 6);
        move_stat(g, hero, S_DAMAGE, "duel_won", 14);
        g.set_counter(hero, "souls", 10);
        g.add_stat(hero, S_DAMAGE, 10 * NECRO_DAMAGE_PER_SOUL);
        g.set_counter(hero, item_forms::BLESSED, 1);
        item_forms::add_blessing(g, hero);
        let grown = strengths(&mut f);
        assert_eq!([grown[0] - bare[0], grown[1] - bare[1], grown[2] - bare[2]], [34, 200, 16]);
        for life in 1..=2 {
            fall(&mut f);
            stand_up(&mut f);
            assert_eq!(strengths(&mut f), grown, "after death {life}");
        }
    }

    #[test]
    fn a_rune_ends_at_death_and_takes_nothing_from_the_next_life() {
        let mut f = Field::duel();
        let hero = f.caster;
        let bare = f.game().stat_value(hero, S_HEALTH_REGEN);
        let g = &mut f.game();
        let now = g.ticks();
        runes::apply(g, hero, runes::REGENERATION, now);
        runes::apply(g, hero, runes::HASTE, now);
        apply_queued(g);
        assert!(g.stat_value(hero, S_HEALTH_REGEN) > bare);
        fall(&mut f);
        stand_up(&mut f);
        assert_eq!(f.game().stat_value(hero, S_HEALTH_REGEN), bare);
        assert_eq!(runes::haste_speed(&f.game(), hero), None);
    }

    #[test]
    fn overcharge_is_off_after_a_death_and_the_next_cast_turns_it_on() {
        let mut f = Field::of("wisp", "axe");
        f.learn(OVERCHARGE, 1);
        let hero = f.caster;
        let bare = f.game().stat_value(hero, S_ATTACK_SPEED);
        toggle_spells::on_cast(&mut f.game(), hero, OVERCHARGE);
        let charged = f.game().stat_value(hero, S_ATTACK_SPEED);
        assert!(charged > bare);
        fall(&mut f);
        stand_up(&mut f);
        assert_eq!(f.game().stat_value(hero, S_ATTACK_SPEED), bare);
        toggle_spells::on_cast(&mut f.game(), hero, OVERCHARGE);
        assert_eq!(f.game().stat_value(hero, S_ATTACK_SPEED), charged);
    }

    fn add_kind_like(f: &mut Field, model: &str, name: &str) {
        let cat = &mut f.w.cat;
        let from = cat.unit_index(model).expect("the model is in the catalogue");
        let mut unit = cat.units[from];
        unit.name.offset = cat.strs.len() as u32;
        unit.name.len = name.len() as u16;
        cat.strs.extend_from_slice(name.as_bytes());
        cat.units.push(unit);
        cat.unit_ext.extend_from_within(from..=from);
        cat.regen.extend_from_within(from..=from);
    }

    #[test]
    fn a_hero_that_dies_in_its_form_returns_as_itself() {
        let mut f = Field::of("terrorblade", "axe");
        add_kind_like(&mut f, "terrorblade", "terrorblade_demon_form");
        f.learn("terrorblade_metamorphosis", 1);
        let hero = f.caster;
        forms::on_cast(&mut f.game(), hero, "terrorblade_metamorphosis");
        assert_eq!(f.game().unit_kind(hero), "terrorblade_demon_form");
        fall(&mut f);
        stand_up(&mut f);
        assert_eq!(f.game().unit_kind(hero), "terrorblade");
        assert_eq!(f.game().counter(hero, "form_spec"), 0);
    }

    #[test]
    fn a_hero_killed_by_an_effect_on_its_life_respawns_with_its_full_strength() {
        let mut f = Field::duel();
        let (hero, foe) = (f.caster, f.foe);
        let run = |f: &mut Field| {
            Engine::tick(&mut f.w, &[]).expect("tick");
            f.r.on_tick(&mut f.w);
        };
        for _ in 0..SETTLE_TICKS {
            run(&mut f);
        }
        let full = f.w.hp_max[hero];
        let deaths = f.w.unit_deaths[hero];
        f.w.vital_fraction(foe, hero as i32, 0, fixed::ONE, 0, 0);
        assert_eq!((f.w.alive[hero], f.w.unit_deaths[hero]), (0, deaths + 1));
        assert_eq!(f.w.attributed.waiting[hero], 1, "the hero waits for its respawn");
        let back = (0..LONGEST_RESPAWN_TICKS).any(|_| {
            run(&mut f);
            f.w.alive[hero] != 0
        });
        assert!(back, "the hero never respawned");
        for _ in 0..SETTLE_TICKS {
            run(&mut f);
        }
        assert_eq!(f.w.hp_max[hero], full);
    }
}
