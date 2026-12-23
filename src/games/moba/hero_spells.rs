use std::collections::BTreeSet;

use jayzee_engine::hits::HitRecord;

use super::game::{CastRequest, Game, TICKS, WHOLE};
use super::spell_lib::held;

const MAGICAL: i64 = 2;
const S_SPEED_PCT: usize = 19;
const RAW_PER_REFERENCE_UNIT: i64 = 1024;
const DIRECTION_SCALE: i64 = 1_000_000;

const RETIRED_CASTS: [&str; 3] = ["enigma_demonic_conversion", "ember_spirit_fire_remnant_learning", "ember_spirit_activate_fire_remnant"];

const X_MARKS: &str = "kunkka_x_marks_the_spot";
const X_MARKS_ENEMY_TICKS: i64 = 4 * TICKS;
const X_MARKS_ALLY_TICKS: i64 = 8 * TICKS;

const GHOST_SHIP: &str = "kunkka_ghost_ship";
const SHIP_TRAVEL_TICKS: i64 = 48;
const SHIP_TRAVEL_UNITS: i64 = 2000;
const SHIP_START_BEHIND: i64 = 1000;
const SHIP_CRASH_RADIUS: i64 = 450;
const SHIP_PICKUP_RADIUS: i64 = 425;
const SHIP_STUN_TICKS: i64 = 22;
const SHIP_DAMAGE_BASE: i64 = 300;
const SHIP_DAMAGE_PER_RANK: i64 = 100;
const SHIP_BUFF_TICKS: i64 = 10 * TICKS;
const SHIP_DRIP_PULSES: i64 = 10;
const SHIP_MOVE_PCT: i64 = 10;
const SHIP_DEFERRED_BASE: i64 = 20;
const SHIP_DEFERRED_PER_RANK: i64 = 10;
const RUM_NONE: i64 = 0;
const RUM_HELD: i64 = 1;
const RUM_DRIPPING: i64 = 2;

const ENCHANT: &str = "enchantress_enchant";
const ENCHANT_TICKS: i64 = 80 * TICKS;
const UNCONVERTIBLE: [&str; 2] = ["ancient", "roshan"];

const ATTENDANTS: &str = "enchantress_nature_s_attendants";
const ATTENDANTS_RADIUS: i64 = 300;
const ATTENDANTS_HEAL: i64 = 10;
const ATTENDANTS_PULSES: i64 = 11;
const ATTENDANTS_WISPS_BASE: i64 = 2;
const ATTENDANTS_WISPS_PER_RANK: i64 = 2;

#[derive(Default)]
pub struct State {
    pub marked: BTreeSet<usize>,
    pub ships: BTreeSet<usize>,
    pub buffed: BTreeSet<usize>,
    pub enchanted: BTreeSet<usize>,
    pub attending: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { marked, ships, buffed, enchanted, attending } = self;
        for units in [marked, ships, buffed, enchanted, attending] {
            units.remove(&unit);
        }
    }
}

fn reference_units(count: i64) -> i64 {
    count * RAW_PER_REFERENCE_UNIT
}

fn snapshot(units: &BTreeSet<usize>) -> Vec<usize> {
    units.iter().copied().collect()
}

fn mobile_units_near(g: &mut Game, x: i64, y: i64, radius: i64) -> Vec<usize> {
    let mut found = g.units_near(x, y, radius);
    found.retain(|&u| g.alive(u) && !g.is_structure(u));
    found
}

fn start_x_marks(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster) else { return };
    if !g.alive(target) {
        return;
    }
    let ally = !g.hostile(g.owner(caster), g.owner(target));
    let (x, y) = g.position(target);
    let due = g.ticks() + if ally { X_MARKS_ALLY_TICKS } else { X_MARKS_ENEMY_TICKS };
    g.set_counter(target, "xmark_x", x);
    g.set_counter(target, "xmark_y", y);
    g.set_counter(target, "xmark_ally", i64::from(ally));
    g.set_counter(target, "xmark_due", due);
    g.r.m.hero_spells.marked.insert(target);
}

fn tick_x_marks(g: &mut Game) {
    let now = g.ticks();
    for unit in snapshot(&g.r.m.hero_spells.marked) {
        let alive = g.alive(unit);
        if alive && now < g.counter(unit, "xmark_due") {
            continue;
        }
        if alive && (g.counter(unit, "xmark_ally") == 1 || !(held(g, unit, "spell_immunity") || held(g, unit, "invulnerable"))) {
            let (x, y) = (g.counter(unit, "xmark_x"), g.counter(unit, "xmark_y"));
            g.teleport(unit, x, y);
        }
        g.set_counter(unit, "xmark_due", 0);
        g.r.m.hero_spells.marked.remove(&unit);
    }
}

fn along(direction: i64, distance: f64) -> i64 {
    (direction as f64 * distance / DIRECTION_SCALE as f64).floor() as i64
}

fn ship_position(g: &Game, caster: usize) -> (i64, i64) {
    let progress = (g.ticks() - g.counter(caster, "ship_t0")) as f64 / SHIP_TRAVEL_TICKS as f64;
    let distance = reference_units(SHIP_TRAVEL_UNITS) as f64 * progress;
    (
        g.counter(caster, "ship_x0") + along(g.counter(caster, "ship_dx"), distance),
        g.counter(caster, "ship_y0") + along(g.counter(caster, "ship_dy"), distance),
    )
}

fn start_ghost_ship(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, GHOST_SHIP);
    if rank == 0 {
        return;
    }
    let (x, y) = g.position(caster);
    let (tx, ty) = g.cast_point(caster);
    let (mut dx, dy) = (tx - x, ty - y);
    if dx == 0 && dy == 0 {
        dx = WHOLE;
    }
    let length = ((dx * dx + dy * dy) as f64).sqrt();
    let part = |offset: i64, scale: i64| ((offset * scale) as f64 / length).floor() as i64;
    let behind = reference_units(SHIP_START_BEHIND);
    let now = g.ticks();
    g.set_counter(caster, "ship_x0", x - part(dx, behind));
    g.set_counter(caster, "ship_y0", y - part(dy, behind));
    g.set_counter(caster, "ship_dx", part(dx, DIRECTION_SCALE));
    g.set_counter(caster, "ship_dy", part(dy, DIRECTION_SCALE));
    g.set_counter(caster, "ship_rank", rank);
    g.set_counter(caster, "ship_t0", now);
    g.r.m.hero_spells.ships.insert(caster);
}

fn board(g: &mut Game, unit: usize, rank: i64) {
    let until = g.ticks() + SHIP_BUFF_TICKS;
    g.set_counter(unit, "gs_rank", rank);
    g.set_counter(unit, "gs_until", until);
    let active = g.counter(unit, "gs_active");
    if active == RUM_HELD {
        return;
    }
    g.add_stat(unit, S_SPEED_PCT, SHIP_MOVE_PCT);
    g.set_counter(unit, "gs_active", RUM_HELD);
    g.set_counter(unit, "gs_drip_left", 0);
    if active == RUM_NONE {
        g.set_counter(unit, "gs_owed", 0);
    }
    g.r.m.hero_spells.buffed.insert(unit);
}

fn crash(g: &mut Game, caster: usize, rank: i64, x: i64, y: i64) {
    let owner = g.owner(caster);
    let mut enemies = mobile_units_near(g, x, y, reference_units(SHIP_CRASH_RADIUS));
    enemies.retain(|&u| g.hostile(owner, g.owner(u)) && g.status_left(u, "spell_immunity") <= 0);
    for unit in enemies {
        g.apply_status(unit, "stun", SHIP_STUN_TICKS);
        g.spell_damage(caster, unit, SHIP_DAMAGE_BASE + SHIP_DAMAGE_PER_RANK * rank, MAGICAL);
    }
}

fn tick_ships(g: &mut Game) {
    for caster in snapshot(&g.r.m.hero_spells.ships) {
        let rank = g.counter(caster, "ship_rank");
        let (x, y) = ship_position(g, caster);
        let owner = g.owner(caster);
        for unit in mobile_units_near(g, x, y, reference_units(SHIP_PICKUP_RADIUS)) {
            if g.is_attributed(unit) && !g.hostile(owner, g.owner(unit)) {
                board(g, unit, rank);
            }
        }
        if g.ticks() - g.counter(caster, "ship_t0") >= SHIP_TRAVEL_TICKS {
            crash(g, caster, rank, x, y);
            g.set_counter(caster, "ship_t0", 0);
            g.r.m.hero_spells.ships.remove(&caster);
        }
    }
}

fn tick_rum(g: &mut Game) {
    let now = g.ticks();
    for unit in snapshot(&g.r.m.hero_spells.buffed) {
        let active = g.counter(unit, "gs_active");
        if !g.alive(unit) {
            if active == RUM_HELD {
                g.add_stat(unit, S_SPEED_PCT, -SHIP_MOVE_PCT);
            }
            g.set_counter(unit, "gs_active", RUM_NONE);
            g.set_counter(unit, "gs_drip_left", 0);
            g.r.m.hero_spells.buffed.remove(&unit);
            continue;
        }
        if now < g.counter(unit, "gs_until") {
            continue;
        }
        if active == RUM_HELD {
            g.add_stat(unit, S_SPEED_PCT, -SHIP_MOVE_PCT);
            g.set_counter(unit, "gs_active", RUM_DRIPPING);
            g.set_counter(unit, "gs_drip_left", SHIP_DRIP_PULSES);
            g.set_counter(unit, "gs_drip_at", now + TICKS);
        } else if now >= g.counter(unit, "gs_drip_at") {
            let left = g.counter(unit, "gs_drip_left");
            let pulse = g.counter(unit, "gs_owed").div_euclid(SHIP_DRIP_PULSES);
            let hp = (g.hp(unit) - pulse).max(WHOLE);
            g.set_hp(unit, hp);
            g.set_counter(unit, "gs_drip_left", left - 1);
            g.set_counter(unit, "gs_drip_at", now + TICKS);
            if left <= 1 {
                g.set_counter(unit, "gs_active", RUM_NONE);
                g.set_counter(unit, "gs_owed", 0);
                g.r.m.hero_spells.buffed.remove(&unit);
            }
        }
    }
}

fn convertible(g: &Game, unit: usize) -> bool {
    if g.is_attributed(unit) || g.is_structure(unit) {
        return false;
    }
    let kind = g.unit_kind(unit);
    !UNCONVERTIBLE.iter().any(|word| kind.contains(word))
}

fn start_enchant(g: &mut Game, caster: usize) {
    let Some(target) = g.cast_target(caster) else { return };
    if !g.alive(target) || !convertible(g, target) {
        return;
    }
    let owner = g.owner(caster);
    if g.owner(target) != owner {
        g.cmd_set_owner(target, owner);
        g.clear_timed_mods(target, 0);
        g.clear_status(target, "slow");
    } else if g.counter(target, "enchant_until") == 0 {
        return;
    }
    let until = g.ticks() + ENCHANT_TICKS;
    g.set_counter(target, "enchant_until", until);
    g.r.m.hero_spells.enchanted.insert(target);
}

fn tick_enchanted(g: &mut Game) {
    let now = g.ticks();
    for unit in snapshot(&g.r.m.hero_spells.enchanted) {
        let alive = g.alive(unit);
        if alive && now < g.counter(unit, "enchant_until") {
            continue;
        }
        if alive {
            g.cmd_remove(unit);
        }
        g.set_counter(unit, "enchant_until", 0);
        g.r.m.hero_spells.enchanted.remove(&unit);
    }
}

fn start_attendants(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, ATTENDANTS);
    if rank == 0 {
        return;
    }
    let at = g.ticks() + TICKS;
    g.set_counter(caster, "att_left", ATTENDANTS_PULSES);
    g.set_counter(caster, "att_wisps", ATTENDANTS_WISPS_BASE + ATTENDANTS_WISPS_PER_RANK * rank);
    g.set_counter(caster, "att_at", at);
    g.r.m.hero_spells.attending.insert(caster);
}

fn tick_attendants(g: &mut Game) {
    let now = g.ticks();
    for caster in snapshot(&g.r.m.hero_spells.attending) {
        if now < g.counter(caster, "att_at") {
            continue;
        }
        let left = g.counter(caster, "att_left") - 1;
        g.set_counter(caster, "att_left", left);
        g.set_counter(caster, "att_at", now + TICKS);
        let owner = g.owner(caster);
        let (x, y) = g.position(caster);
        let mut allies = mobile_units_near(g, x, y, reference_units(ATTENDANTS_RADIUS));
        allies.retain(|&u| !g.hostile(owner, g.owner(u)));
        if !allies.is_empty() {
            for _ in 0..g.counter(caster, "att_wisps") {
                let pick = g.random(allies.len() as i64) as usize;
                let Some(&unit) = allies.get(pick) else { continue };
                let hp = g.hp(unit) + ATTENDANTS_HEAL * WHOLE;
                g.set_hp(unit, hp);
            }
        }
        if left <= 0 || !g.alive(caster) {
            g.set_counter(caster, "att_left", 0);
            g.r.m.hero_spells.attending.remove(&caster);
        }
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        X_MARKS => start_x_marks(g, caster),
        GHOST_SHIP => start_ghost_ship(g, caster),
        ENCHANT => start_enchant(g, caster),
        ATTENDANTS => start_attendants(g, caster),
        _ => {}
    }
}

pub fn on_cast_request(g: &mut Game, req: &CastRequest) -> bool {
    !RETIRED_CASTS.iter().any(|name| *name == req.ability) && super::spells::on_cast_request(g, req)
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let victim = hit.victim as usize;
    if g.counter(victim, "gs_active") == RUM_NONE || g.counter(victim, "gs_until") <= g.ticks() || !g.alive(victim) {
        return;
    }
    let deferred = SHIP_DEFERRED_BASE + SHIP_DEFERRED_PER_RANK * g.counter(victim, "gs_rank");
    let share = (i64::from(hit.dealt) * deferred).div_euclid(100);
    let hp = g.hp(victim) + share;
    g.set_hp(victim, hp);
    let owed = g.counter(victim, "gs_owed") + share;
    g.set_counter(victim, "gs_owed", owed);
}

pub fn on_tick(g: &mut Game) {
    tick_x_marks(g);
    tick_ships(g);
    tick_rum(g);
    tick_enchanted(g);
    tick_attendants(g);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn a_marked_unit_returns_to_its_mark_when_the_mark_is_due() {
        let mut f = Field::duel();
        let foe = f.foe;
        let (x, y) = f.game().position(foe);
        let due = f.game().ticks() + 2;
        let mut g = f.game();
        g.set_counter(foe, "xmark_x", x);
        g.set_counter(foe, "xmark_y", y);
        g.set_counter(foe, "xmark_due", due);
        g.r.m.hero_spells.marked.insert(foe);
        assert!(f.w.set_position(foe, x as i32 + 4 * WHOLE as i32, y as i32));
        f.w.ticks += 1;
        on_tick(&mut f.game());
        assert_ne!(f.game().position(foe), (x, y), "the mark is not due yet");
        f.w.ticks += 1;
        on_tick(&mut f.game());
        assert_eq!(f.game().position(foe), (x, y));
        assert!(f.r.m.hero_spells.marked.is_empty());
    }

    #[test]
    fn the_rum_defers_part_of_the_damage_and_takes_it_back_in_ten_pulses() {
        let mut f = Field::duel();
        let foe = f.foe;
        board(&mut f.game(), foe, 1);
        f.toughen(foe);
        f.w.hp[foe] -= 200 * WHOLE as i32;
        let hurt = f.w.hp[foe];
        let hit = HitRecord { attacker: -1, victim: foe as u32, dealt: 100 * WHOLE as i32, attack: false };
        on_hit(&mut f.game(), &hit);
        assert_eq!(f.w.hp[foe] - hurt, 30 * WHOLE as i32, "rank one defers thirty of a hundred");
        f.w.ticks += SHIP_BUFF_TICKS as u32;
        on_tick(&mut f.game());
        assert_eq!(f.game().counter(foe, "gs_active"), RUM_DRIPPING);
        for _ in 0..SHIP_DRIP_PULSES {
            f.w.ticks += TICKS as u32;
            on_tick(&mut f.game());
        }
        assert_eq!(f.w.hp[foe], hurt, "all of the deferred damage is taken back");
        assert!(f.r.m.hero_spells.buffed.is_empty());
    }

    #[test]
    fn the_ship_travels_two_thousand_units_from_a_thousand_behind_its_caster() {
        let mut f = Field::duel();
        let caster = f.caster;
        let start = f.game().ticks();
        let mut g = f.game();
        g.set_counter(caster, "ship_x0", 0);
        g.set_counter(caster, "ship_y0", 0);
        g.set_counter(caster, "ship_dx", DIRECTION_SCALE);
        g.set_counter(caster, "ship_dy", 0);
        g.set_counter(caster, "ship_t0", start);
        assert_eq!(ship_position(&g, caster), (0, 0));
        f.w.ticks += SHIP_TRAVEL_TICKS as u32 / 2;
        assert_eq!(ship_position(&f.game(), caster), (reference_units(1000), 0));
    }

    #[test]
    fn heroes_structures_ancients_and_roshan_are_not_converted() {
        let mut f = Field::duel();
        let foe = f.foe;
        assert!(!convertible(&f.game(), foe), "a hero is not converted");
        let structure = (0..f.w.n).find(|&u| f.w.alive[u] != 0 && jayzee_engine::combat::strike::is_structure(&f.w, u)).expect("a structure");
        assert!(!convertible(&f.game(), structure), "a structure is not converted");
    }
}
