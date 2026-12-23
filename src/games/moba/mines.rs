use std::collections::BTreeSet;

use super::game::{milli, Game, TICKS, WHOLE};
use super::spell_lib::rank_of;

const PHYSICAL: i64 = 1;
const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const MAX_HIT: i64 = 32_767;
const FOREVER: i64 = 1_000_000_000;
const REMOTE_DETONATE: &str = "techies_remote_detonate";

enum Burst {
    Blast { radius: i64, full_radius: i64, damage: &'static [i64], kind: i64 },
    Stun { radius: i64, ticks: &'static [i64] },
    Slow { radius: i64, keep_percent: &'static [i64], ticks: i64 },
}

struct Spec {
    ability: &'static str,
    unit: &'static str,
    at_caster: bool,
    manual: bool,
    life: i64,
    arm: i64,
    trigger_radius: i64,
    delay: i64,
    limit: Option<(i64, i64)>,
    burst: Burst,
}

static SPECS: [Spec; 5] = [
    Spec {
        ability: "techies_land_mines",
        unit: "techies_land_mine",
        at_caster: false,
        manual: false,
        life: FOREVER,
        arm: 8,
        trigger_radius: 3_516,
        delay: 5,
        limit: None,
        burst: Burst::Blast { radius: 8_203, full_radius: 3_516, damage: &[150, 190, 225, 260], kind: PHYSICAL },
    },
    Spec {
        ability: "techies_stasis_trap",
        unit: "techies_stasis_trap_ward",
        at_caster: false,
        manual: false,
        life: 360 * TICKS,
        arm: 24,
        trigger_radius: 7_031,
        delay: 24,
        limit: None,
        burst: Burst::Stun { radius: 7_422, ticks: &[40, 48, 56, 64] },
    },
    Spec {
        ability: "storm_spirit_static_remnant",
        unit: "storm_spirit_static_remnant_unit",
        at_caster: true,
        manual: false,
        life: 12 * TICKS,
        arm: 0,
        trigger_radius: 3_672,
        delay: 0,
        limit: None,
        burst: Burst::Blast { radius: 4_453, full_radius: 4_453, damage: &[140, 180, 220, 260], kind: MAGICAL },
    },
    Spec {
        ability: "techies_remote_mines",
        unit: "techies_remote_mine",
        at_caster: false,
        manual: true,
        life: 600 * TICKS,
        arm: 0,
        trigger_radius: 0,
        delay: 0,
        limit: None,
        burst: Burst::Blast { radius: 6_641, full_radius: 6_641, damage: &[300, 450, 600], kind: MAGICAL },
    },
    Spec {
        ability: "templar_assassin_psionic_trap",
        unit: "templar_assassin_psionic_trap_unit",
        at_caster: false,
        manual: false,
        life: FOREVER,
        arm: 8,
        trigger_radius: 4_688,
        delay: 0,
        limit: Some((2, 3)),
        burst: Burst::Slow { radius: 5_859, keep_percent: &[70, 60, 50], ticks: 80 },
    },
];

#[derive(Default)]
pub struct State {
    field: BTreeSet<usize>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { field } = self;
        field.remove(&unit);
    }
}

fn field<'g>(g: &'g mut Game<'_>) -> &'g mut BTreeSet<usize> {
    &mut g.r.m.mines.field
}

fn planted(g: &mut Game) -> Vec<usize> {
    field(g).iter().copied().collect()
}

fn by_rank(row: &[i64], rank: i64) -> i64 {
    row[(rank.clamp(1, row.len() as i64) - 1) as usize]
}

fn spec_of(g: &Game, mine: usize) -> Option<&'static Spec> {
    usize::try_from(g.counter(mine, "mine_spec") - 1).ok().and_then(|index| SPECS.get(index))
}

fn hostile_targets(g: &Game, owner: u8, x: i64, y: i64, radius_milli: i64) -> Vec<usize> {
    let mut near = g.units_near(x, y, milli(radius_milli));
    near.retain(|&unit| g.alive(unit) && !g.is_structure(unit) && g.hostile(owner, g.owner(unit)) && g.counter(unit, "mine_spec") == 0);
    near
}

fn plant(g: &mut Game, index: usize, caster: usize) {
    let spec = &SPECS[index];
    let rank = rank_of(g, caster, spec.ability);
    if rank == 0 {
        return;
    }
    let mut at = g.cast_point(caster);
    if spec.at_caster || at == (0, 0) {
        at = g.position(caster);
    }
    let Some(mine) = g.spawn(g.owner(caster), spec.unit, at.0, at.1) else { return };
    let now = g.ticks();
    let number = index as i64 + 1;
    g.set_counter(mine, "mine_spec", number);
    g.set_counter(mine, "mine_rank", rank);
    g.set_counter(mine, "mine_caster", caster as i64);
    g.set_counter(mine, "mine_armed", now + spec.arm);
    g.set_counter(mine, "mine_expires", now + spec.life);
    g.set_counter(mine, "mine_fire", 0);
    g.set_counter(mine, "mine_born", now);
    field(g).insert(mine);
    if let Some((base, per_rank)) = spec.limit {
        retire_oldest(g, number, caster, base + per_rank * rank);
    }
}

fn retire_oldest(g: &mut Game, number: i64, caster: usize, limit: i64) {
    let mut own = planted(g);
    own.retain(|&mine| g.counter(mine, "mine_spec") == number && g.counter(mine, "mine_caster") == caster as i64);
    if own.len() as i64 <= limit {
        return;
    }
    if let Some(oldest) = own.into_iter().min_by_key(|&mine| (g.counter(mine, "mine_born"), mine)) {
        remove(g, oldest);
    }
}

fn remove(g: &mut Game, mine: usize) {
    g.set_counter(mine, "mine_spec", 0);
    g.spell_damage(mine, mine, MAX_HIT, PURE);
    field(g).remove(&mine);
}

fn source_of(g: &Game, mine: usize) -> usize {
    usize::try_from(g.counter(mine, "mine_caster"))
        .ok()
        .filter(|&caster| g.alive(caster) && !g.hostile(g.owner(mine), g.owner(caster)))
        .unwrap_or(mine)
}

fn detonate(g: &mut Game, mine: usize, spec: &Spec) {
    let rank = g.counter(mine, "mine_rank");
    let (x, y) = g.position(mine);
    let owner = g.owner(mine);
    match spec.burst {
        Burst::Blast { radius, full_radius, damage, kind } => {
            let source = source_of(g, mine);
            let full = by_rank(damage, rank);
            let reach = milli(full_radius);
            let near = hostile_targets(g, owner, x, y, radius);
            remove(g, mine);
            for unit in near {
                let (ux, uy) = g.position(unit);
                let (dx, dy) = (ux - x, uy - y);
                let amount = if dx * dx + dy * dy > reach * reach { full / 2 } else { full };
                g.spell_damage(source, unit, amount, kind);
            }
        }
        Burst::Stun { radius, ticks } => {
            let near = hostile_targets(g, owner, x, y, radius);
            remove(g, mine);
            for unit in near {
                if g.status_left(unit, "spell_immunity") == 0 {
                    g.apply_status(unit, "stun", by_rank(ticks, rank));
                }
            }
        }
        Burst::Slow { radius, keep_percent, ticks } => {
            let near = hostile_targets(g, owner, x, y, radius);
            remove(g, mine);
            let keep = (WHOLE * by_rank(keep_percent, rank)).div_euclid(100);
            for unit in near {
                if g.status_left(unit, "spell_immunity") == 0 {
                    g.apply_slow(unit, ticks, keep);
                }
            }
        }
    }
}

fn step(g: &mut Game, mine: usize) {
    let spec = spec_of(g, mine).filter(|_| g.alive(mine));
    let Some(spec) = spec else {
        field(g).remove(&mine);
        return;
    };
    let now = g.ticks();
    if now >= g.counter(mine, "mine_expires") {
        remove(g, mine);
        return;
    }
    let fire = g.counter(mine, "mine_fire");
    if fire != 0 {
        if now >= fire {
            detonate(g, mine, spec);
        }
        return;
    }
    if spec.manual || now < g.counter(mine, "mine_armed") {
        return;
    }
    let (x, y) = g.position(mine);
    if !hostile_targets(g, g.owner(mine), x, y, spec.trigger_radius).is_empty() {
        g.set_counter(mine, "mine_fire", now + spec.delay);
    }
}

fn detonate_all(g: &mut Game, caster: usize) {
    let now = g.ticks();
    for mine in planted(g) {
        let manual = spec_of(g, mine).is_some_and(|spec| spec.manual);
        if manual && g.counter(mine, "mine_caster") == caster as i64 && g.counter(mine, "mine_fire") == 0 {
            g.set_counter(mine, "mine_fire", now);
        }
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if let Some(index) = SPECS.iter().position(|spec| spec.ability == ability) {
        plant(g, index, caster);
    } else if ability == REMOTE_DETONATE {
        detonate_all(g, caster);
    }
}

pub fn on_tick(g: &mut Game) {
    for mine in planted(g) {
        step(g, mine);
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;
    use jayzee_engine::world::EngineWorld;

    use super::*;
    use crate::games::moba::rules::MobaRules;
    use crate::games::moba::spell_lib::slot_of;
    use crate::games::moba::witness::MOBA;

    const PLAYER: u8 = 0;

    fn with_game(run: impl FnOnce(&mut Game)) {
        let mut world: EngineWorld = load_native(MOBA.image, MOBA.rules, 1024).expect("moba loads");
        let mut rules = MobaRules::default();
        run(&mut Game { w: &mut world, r: &mut rules });
    }

    fn hero(g: &mut Game, player: u8, kind: &str, cells: i64) -> usize {
        let (x, y) = g.w.base_of(PLAYER).expect("the player has a base");
        let (x, y) = (i64::from(x) + cells * WHOLE, i64::from(y));
        let unit = g.spawn(player, kind, x, y).expect("the hero spawns");
        g.enroll(unit, x, y);
        unit
    }

    fn learn(g: &mut Game, unit: usize, ability: &str) {
        let slot = slot_of(g, unit, ability).expect("the hero has the ability");
        g.set_skill_rank(unit, slot, 1);
        assert_eq!(rank_of(g, unit, ability), 1);
    }

    fn enemy_hero(g: &mut Game, cells: i64) -> usize {
        let foe = (0..16).find(|&player| g.hostile(PLAYER, player)).expect("a hostile player");
        hero(g, foe, "sven", cells)
    }

    #[test]
    fn a_land_mine_arms_then_blows_up_five_ticks_after_an_enemy_comes_near() {
        with_game(|g| {
            let techies = hero(g, PLAYER, "techies", 3);
            learn(g, techies, "techies_land_mines");
            let victim = enemy_hero(g, 5);
            on_cast(g, techies, "techies_land_mines");
            let mine = planted(g)[0];
            let whole = g.hp(victim);
            on_tick(g);
            assert_eq!(g.counter(mine, "mine_fire"), 0, "an unarmed mine does not trigger");
            g.w.ticks += 8;
            on_tick(g);
            assert_eq!(g.hp(victim), whole, "the fuse burns first");
            g.w.ticks += 5;
            on_tick(g);
            assert!(g.hp(victim) < whole);
            assert!(!g.alive(mine));
            assert!(planted(g).is_empty());
        });
    }

    #[test]
    fn a_remote_mine_waits_for_its_detonator() {
        with_game(|g| {
            let techies = hero(g, PLAYER, "techies", 3);
            learn(g, techies, "techies_remote_mines");
            let victim = enemy_hero(g, 5);
            on_cast(g, techies, "techies_remote_mines");
            let whole = g.hp(victim);
            g.w.ticks += 100;
            on_tick(g);
            assert_eq!(g.hp(victim), whole);
            on_cast(g, techies, REMOTE_DETONATE);
            on_tick(g);
            assert!(g.hp(victim) < whole);
        });
    }

    #[test]
    fn the_oldest_psionic_trap_goes_when_one_too_many_is_set() {
        with_game(|g| {
            let templar = hero(g, PLAYER, "templar_assassin", 3);
            learn(g, templar, "templar_assassin_psionic_trap");
            on_cast(g, templar, "templar_assassin_psionic_trap");
            let oldest = planted(g)[0];
            for _ in 0..5 {
                g.w.ticks += 1;
                on_cast(g, templar, "templar_assassin_psionic_trap");
            }
            assert_eq!(planted(g).len(), 5);
            assert!(!planted(g).contains(&oldest));
        });
    }
}
