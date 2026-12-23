use std::collections::BTreeSet;

use super::game::{Death, Game, TICKS};
use super::{speed_lock, spell_lib};

const SHAPESHIFT_ABILITY: &str = "lycan_shapeshift";
const SHAPESHIFT_SPEED: i64 = 650;
const SHAPESHIFT_TICKS: i64 = 18 * TICKS;
const SHAPESHIFT_STAGGER: usize = 4;
const SHAPESHIFT_REFRESH: i64 = 8;
const HOME: &str = "lycan";
const HOME_BOTA: &str = "howard";
const FORM: &str = "lycan_wolf_form";

#[derive(Default)]
pub struct State {
    shifted: BTreeSet<usize>,
    reverting: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { shifted, reverting } = self;
        for units in [shifted, reverting] {
            units.remove(&unit);
        }
    }
}

fn state<'s>(g: &'s mut Game<'_>) -> &'s mut State {
    &mut g.r.m.trigger_lycan
}

fn morph_home(g: &mut Game, caster: usize) {
    let home = if g.unit_index(HOME).is_some() { HOME } else { HOME_BOTA };
    g.morph(caster, home);
}

fn shapeshift(g: &mut Game, caster: usize) {
    if spell_lib::rank_of(g, caster, SHAPESHIFT_ABILITY) == 0 {
        return;
    }
    let due = g.ticks() + SHAPESHIFT_TICKS;
    g.set_counter(caster, "shapeshift_due", due);
    g.morph(caster, FORM);
    state(g).shifted.insert(caster);
}

fn shapeshift_step(g: &mut Game, caster: usize) {
    if !g.alive(caster) {
        return;
    }
    let now = g.ticks();
    let due = g.counter(caster, "shapeshift_due");
    if due <= now {
        g.set_counter(caster, "shapeshift_due", 0);
        morph_home(g, caster);
        state(g).shifted.remove(&caster);
        return;
    }
    let owner = g.owner(caster);
    let until = due.min(now + SHAPESHIFT_REFRESH);
    let first = usize::try_from(now % SHAPESHIFT_STAGGER as i64).unwrap_or(0);
    for unit in (first..g.unit_count()).step_by(SHAPESHIFT_STAGGER) {
        if g.alive(unit) && g.owner(unit) == owner {
            speed_lock::hold(g, unit, SHAPESHIFT_SPEED, until);
        }
    }
}

fn revert_step(g: &mut Game, caster: usize) {
    if !g.alive(caster) {
        return;
    }
    morph_home(g, caster);
    g.set_counter(caster, "shapeshift_revert", 0);
    state(g).reverting.remove(&caster);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability == SHAPESHIFT_ABILITY {
        shapeshift(g, caster);
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    let unit = d.victim;
    if g.counter(unit, "shapeshift_due") == 0 {
        return;
    }
    g.set_counter(unit, "shapeshift_due", 0);
    g.clear_timed_mods(unit, 1);
    state(g).shifted.remove(&unit);
    g.set_counter(unit, "shapeshift_revert", 1);
    state(g).reverting.insert(unit);
}

pub fn on_tick(g: &mut Game) {
    let shifted: Vec<usize> = state(g).shifted.iter().copied().collect();
    for unit in shifted {
        shapeshift_step(g, unit);
    }
    let reverting: Vec<usize> = state(g).reverting.iter().copied().collect();
    for unit in reverting {
        revert_step(g, unit);
    }
}

#[cfg(test)]
mod tests {
    use super::super::trigger_spells::{kind_of, rig::Rig};
    use super::*;

    #[test]
    fn a_shapeshifted_lycan_locks_its_speed_and_turns_back_after_eighteen_seconds() {
        let mut rig = Rig::new("lycan", "axe");
        let hero = rig.hero;
        rig.learn(hero, SHAPESHIFT_ABILITY, 1);
        rig.w.ticks = (hero % SHAPESHIFT_STAGGER) as u32;
        on_cast(&mut rig.game(), hero, SHAPESHIFT_ABILITY);
        assert_eq!(kind_of(&rig.game(), hero), FORM);
        on_tick(&mut rig.game());
        assert_eq!(rig.w.counter(hero, "speed_lock_value"), SHAPESHIFT_SPEED);
        rig.w.ticks += SHAPESHIFT_TICKS as u32;
        on_tick(&mut rig.game());
        assert_eq!(kind_of(&rig.game(), hero), HOME);
    }

    #[test]
    fn a_lycan_that_dies_shapeshifted_comes_back_in_its_own_form() {
        let mut rig = Rig::new("lycan", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, SHAPESHIFT_ABILITY, 1);
        on_cast(&mut rig.game(), hero, SHAPESHIFT_ABILITY);
        rig.w.alive[hero] = 0;
        let death = rig.death(hero, foe);
        on_died(&mut rig.game(), &death);
        on_tick(&mut rig.game());
        assert_eq!(kind_of(&rig.game(), hero), FORM, "a dead lycan waits for its respawn");
        rig.w.alive[hero] = 1;
        on_tick(&mut rig.game());
        assert_eq!(kind_of(&rig.game(), hero), HOME);
    }
}
