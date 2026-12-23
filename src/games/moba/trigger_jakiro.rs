use std::collections::BTreeSet;

use super::game::{direction, milli, Game, TICKS};
use super::spell_lib;
use super::trigger_spells::ranked;

const SCRIPT_MAGICAL: i64 = 6;
const UNIT_Q16: i64 = 1024;
const DIRECTION_SCALE: i64 = 1_000_000;

struct LineKeys {
    start: &'static str,
    x: &'static str,
    y: &'static str,
    dx: &'static str,
    dy: &'static str,
    rank: &'static str,
}

const ICE_LINE: LineKeys = LineKeys {
    start: "icepath_start",
    x: "icepath_x",
    y: "icepath_y",
    dx: "icepath_dx",
    dy: "icepath_dy",
    rank: "icepath_rank",
};
const ICE_ABILITY: &str = "jakiro_ice_path";
const ICE_SEGMENTS: i64 = 12;
const ICE_SPACING: i64 = 100 * UNIT_Q16;
const ICE_RADIUS: i64 = 2734;
const ICE_FORM_TICKS: i64 = 9;
const ICE_DAMAGE: i64 = 50;
const ICE_STUN_BASE_MS: i64 = 600;
const ICE_STUN_PER_RANK_MS: i64 = 500;
const ICE_HOLD_BASE_MS: i64 = 600;
const ICE_HOLD_PER_RANK_MS: i64 = 400;

const PYRE_LINE: LineKeys = LineKeys {
    start: "macropyre_start",
    x: "macropyre_x",
    y: "macropyre_y",
    dx: "macropyre_dx",
    dy: "macropyre_dy",
    rank: "macropyre_rank",
};
const PYRE_ABILITY: &str = "jakiro_macropyre";
const PYRE_FLAMES: i64 = 6;
const PYRE_SPACING: i64 = 150 * UNIT_Q16;
const PYRE_RADIUS: i64 = 3750;
const PYRE_LEAD_TENTHS: i64 = 1;
const PYRE_LIFETIME: i64 = 10 * TICKS;
const PYRE_PERIOD: i64 = TICKS / 2;
const PYRE_DAMAGE: [i64; 3] = [50, 70, 90];

#[derive(Default)]
pub struct State {
    paths: BTreeSet<usize>,
    pyres: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { paths, pyres } = self;
        for units in [paths, pyres] {
            units.remove(&unit);
        }
    }
}

fn state<'s>(g: &'s mut Game<'_>) -> &'s mut State {
    &mut g.r.m.trigger_jakiro
}

fn store_line(g: &mut Game, caster: usize, line: &LineKeys, rank: i64) {
    let (cx, cy) = g.position(caster);
    let (px, py) = g.cast_point(caster);
    let (dx, dy) = direction(cx, cy, px, py);
    let now = g.ticks();
    g.set_counter(caster, line.start, now);
    g.set_counter(caster, line.x, cx);
    g.set_counter(caster, line.y, cy);
    g.set_counter(caster, line.dx, (dx * DIRECTION_SCALE as f64).floor() as i64);
    g.set_counter(caster, line.dy, (dy * DIRECTION_SCALE as f64).floor() as i64);
    g.set_counter(caster, line.rank, rank);
}

fn line_point(g: &Game, caster: usize, line: &LineKeys, distance: i64) -> (i64, i64) {
    let x = g.counter(caster, line.x) + (g.counter(caster, line.dx) * distance).div_euclid(DIRECTION_SCALE);
    let y = g.counter(caster, line.y) + (g.counter(caster, line.dy) * distance).div_euclid(DIRECTION_SCALE);
    (x, y)
}

fn ice_path(g: &mut Game, caster: usize) {
    let rank = spell_lib::rank_of(g, caster, ICE_ABILITY);
    if rank == 0 {
        return;
    }
    store_line(g, caster, &ICE_LINE, rank);
    state(g).paths.insert(caster);
}

fn on_path(g: &Game, caster: usize, unit: usize) -> bool {
    let (ux, uy) = g.position(unit);
    let (ox, oy) = line_point(g, caster, &ICE_LINE, 0);
    let (dx, dy) = (g.counter(caster, ICE_LINE.dx), g.counter(caster, ICE_LINE.dy));
    let along = ((ux - ox) * dx + (uy - oy) * dy).div_euclid(DIRECTION_SCALE);
    let nearest = (along + ICE_SPACING / 2).div_euclid(ICE_SPACING).clamp(0, ICE_SEGMENTS - 1);
    let (sx, sy) = line_point(g, caster, &ICE_LINE, ICE_SPACING * nearest);
    let radius = milli(ICE_RADIUS);
    (ux - sx) * (ux - sx) + (uy - sy) * (uy - sy) <= radius * radius
}

fn ice_step(g: &mut Game, caster: usize) {
    let start = g.counter(caster, ICE_LINE.start);
    if start == 0 {
        state(g).paths.remove(&caster);
        return;
    }
    let rank = g.counter(caster, ICE_LINE.rank);
    let formed = start + ICE_FORM_TICKS;
    let held_ticks = (ICE_HOLD_BASE_MS + ICE_HOLD_PER_RANK_MS * rank) * TICKS / 1000;
    let now = g.ticks();
    if now >= formed + held_ticks {
        g.set_counter(caster, ICE_LINE.start, 0);
        state(g).paths.remove(&caster);
        return;
    }
    if now < formed {
        return;
    }
    let steps = (now - formed) * 5 / 4 + 1;
    let stun_ms = ICE_STUN_BASE_MS + ICE_STUN_PER_RANK_MS * rank - steps * 50;
    let stun_ticks = (stun_ms * TICKS).div_euclid(1000).max(1);
    let (cx, cy) = line_point(g, caster, &ICE_LINE, ICE_SPACING * (ICE_SEGMENTS - 1) / 2);
    let reach = ICE_SPACING * ICE_SEGMENTS / 2 + milli(ICE_RADIUS);
    let id = start * 1024 + caster as i64;
    for unit in spell_lib::enemies_at(g, caster, cx, cy, reach) {
        if g.counter(unit, "icepath_hit") != id && !spell_lib::held(g, unit, "spell_immunity") && on_path(g, caster, unit) {
            g.set_counter(unit, "icepath_hit", id);
            g.spell_damage(caster, unit, ICE_DAMAGE, SCRIPT_MAGICAL);
            g.apply_status(unit, "stun", stun_ticks);
        }
    }
}

fn macropyre(g: &mut Game, caster: usize) {
    let rank = spell_lib::rank_of(g, caster, PYRE_ABILITY).min(PYRE_DAMAGE.len() as i64);
    if rank == 0 {
        return;
    }
    store_line(g, caster, &PYRE_LINE, rank);
    state(g).pyres.insert(caster);
}

fn flame_start(start: i64, flame: i64) -> i64 {
    start + flame * PYRE_LEAD_TENTHS * TICKS / 10
}

fn pyre_step(g: &mut Game, caster: usize) {
    let start = g.counter(caster, PYRE_LINE.start);
    if start == 0 {
        state(g).pyres.remove(&caster);
        return;
    }
    let now = g.ticks();
    if now > flame_start(start, PYRE_FLAMES) + PYRE_LIFETIME {
        g.set_counter(caster, PYRE_LINE.start, 0);
        state(g).pyres.remove(&caster);
        return;
    }
    let Some(damage) = ranked(&PYRE_DAMAGE, g.counter(caster, PYRE_LINE.rank)) else { return };
    for flame in 1..=PYRE_FLAMES {
        let age = now - flame_start(start, flame);
        if age <= 0 || age > PYRE_LIFETIME || age % PYRE_PERIOD != 0 {
            continue;
        }
        let (x, y) = line_point(g, caster, &PYRE_LINE, PYRE_SPACING * flame);
        for unit in spell_lib::enemies_at(g, caster, x, y, milli(PYRE_RADIUS)) {
            if !spell_lib::held(g, unit, "spell_immunity") {
                g.spell_damage(caster, unit, damage, SCRIPT_MAGICAL);
            }
        }
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        ICE_ABILITY => ice_path(g, caster),
        PYRE_ABILITY => macropyre(g, caster),
        _ => {}
    }
}

pub fn on_tick(g: &mut Game) {
    let paths: Vec<usize> = state(g).paths.iter().copied().collect();
    for unit in paths {
        ice_step(g, unit);
    }
    let pyres: Vec<usize> = state(g).pyres.iter().copied().collect();
    for unit in pyres {
        pyre_step(g, unit);
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::status::{status_left, STUN};

    use super::super::trigger_spells::rig::{Rig, TILE};
    use super::*;

    const CAST_TICK: i64 = 16;

    fn cast(rig: &mut Rig, ability: &str, line: &LineKeys, distance: i64) {
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, ability, 1);
        rig.toughen(foe);
        rig.w.ticks = CAST_TICK as u32;
        on_cast(&mut rig.game(), hero, ability);
        let (x, y) = line_point(&rig.game(), hero, line, distance);
        assert!(rig.w.set_position(foe, x as i32, y as i32));
    }

    fn step(rig: &mut Rig, tick: i64) {
        rig.w.ticks = tick as u32;
        on_tick(&mut rig.game());
    }

    #[test]
    fn an_ice_path_stuns_once_after_it_has_formed() {
        let mut rig = Rig::new("jakiro", "axe");
        cast(&mut rig, ICE_ABILITY, &ICE_LINE, 2 * ICE_SPACING);
        let foe = rig.foe;
        step(&mut rig, CAST_TICK + ICE_FORM_TICKS - 1);
        assert_eq!(rig.w.hp[foe], 2000 * TILE, "the path is still forming");
        step(&mut rig, CAST_TICK + ICE_FORM_TICKS);
        let struck = rig.w.hp[foe];
        assert!(struck < 2000 * TILE, "the path strikes");
        assert_eq!(status_left(&rig.w, foe, STUN), 16, "1.05 s at rank one on the first step");
        step(&mut rig, CAST_TICK + ICE_FORM_TICKS + 1);
        assert_eq!(rig.w.hp[foe], struck, "a unit is struck once per path");
    }

    #[test]
    fn a_macropyre_burns_every_half_second_for_ten_seconds() {
        let mut rig = Rig::new("jakiro", "axe");
        cast(&mut rig, PYRE_ABILITY, &PYRE_LINE, PYRE_SPACING);
        let foe = rig.foe;
        let first = flame_start(CAST_TICK, 1);
        step(&mut rig, first + PYRE_PERIOD);
        let burned = rig.w.hp[foe];
        assert!(burned < 2000 * TILE, "the first flame burns");
        let over = flame_start(CAST_TICK, PYRE_FLAMES) + PYRE_LIFETIME + 1;
        step(&mut rig, over);
        assert_eq!(rig.w.hp[foe], burned, "the flames are out");
        assert_eq!(rig.w.counter(rig.hero, "macropyre_start"), 0);
    }
}
