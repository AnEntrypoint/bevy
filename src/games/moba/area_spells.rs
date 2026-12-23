use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS, WHOLE};
use super::spells::by_rank;

const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const MAX_HIT: i64 = 32767;
const S_ATTACK_SPEED: usize = 12;

const MARCH: &str = "tinker_march_of_the_machines";
const MARCH_RADIUS: i64 = 4688;
const MARCH_PERIOD: i64 = TICKS;
const MARCH_DURATION: i64 = 6 * TICKS;
const MARCH_DAMAGE: [i64; 4] = [16, 24, 32, 40];
const MARCH_ROBOTS_PER_HIT: i64 = 6;

const SIGIL: &str = "tusk_frozen_sigil";
const SIGIL_UNIT: &str = "tusk_frozen_sigil_unit";
const SIGIL_LIFE: i64 = 30 * TICKS;
const SIGIL_RADIUS: i64 = 9375;
const SIGIL_MOVE_KEEP: [i64; 4] = [90, 85, 80, 75];
const SIGIL_ATTACK_CUT: [i64; 4] = [30, 40, 50, 60];
const SIGIL_REFRESH: i64 = 8;
const SIGIL_SLOW_TICKS: i64 = 10;

const TOMBSTONE: &str = "undying_tombstone";
const TOMBSTONE_UNIT: &str = "undying_tombstone_unit";
const ZOMBIE_UNIT: &str = "undying_zombie";
const TOMBSTONE_LIFE: [i64; 4] = [240, 320, 400, 480];
const TOMBSTONE_HITS: [i64; 4] = [3, 4, 5, 7];
const TOMBSTONE_PERIOD: i64 = 3 * TICKS;
const TOMBSTONE_RADIUS: i64 = 15625;
const ZOMBIE_CAP: usize = 12;

const FLARE: &str = "skywrath_mage_mystic_flare";
const FLARE_RADIUS: i64 = 3047;
const FLARE_PERIOD: i64 = 2;
const FLARE_PULSES: i64 = 19;
const FLARE_DAMAGE: [i64; 3] = [600, 1000, 1400];

const BONDS: &str = "warlock_fatal_bonds";
const BONDS_RADIUS: i64 = 11328;
const BONDS_SHARE_PCT: i64 = 25;
const BONDS_SMALLEST: i64 = 10;
const BONDS_LARGEST: i64 = 6000;
const BONDS_DURATION: i64 = 25 * TICKS;
const BOND_IDS_PER_TICK: i64 = 64;

const SHARDS: &str = "tusk_ice_shards";
const SHARDS_SECONDS: f64 = 7.0;
const SHARDS_CELLS: i64 = 2;

const SUMMON_GRACE: i64 = 16;

pub enum Kind {
    March { until: i64 },
    Sigil { unit: usize, until: i64, slowed: BTreeSet<usize> },
    Tomb { unit: usize, until: i64, zombies: Vec<usize> },
    Flare { left: i64 },
}

pub struct Mark {
    pub kind: Kind,
    pub caster: usize,
    pub x: i64,
    pub y: i64,
    pub rank: i64,
    pub due: i64,
}

pub struct Bond {
    pub until: i64,
    pub members: Vec<usize>,
}

#[derive(Default)]
pub struct State {
    pub active: Vec<Mark>,
    pub reap: BTreeSet<usize>,
    pub bonds: BTreeMap<i64, Bond>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { active, reap, bonds } = self;
        reap.remove(&unit);
        active.retain_mut(|mark| {
            let bearer = match &mut mark.kind {
                Kind::Sigil { unit: bearer, slowed, .. } => {
                    slowed.remove(&unit);
                    Some(*bearer)
                }
                Kind::Tomb { unit: bearer, zombies, .. } => {
                    zombies.retain(|&zombie| zombie != unit);
                    Some(*bearer)
                }
                _ => None,
            };
            mark.caster != unit && bearer != Some(unit)
        });
        for bond in bonds.values_mut() {
            bond.members.retain(|&member| member != unit);
        }
    }
}

fn enemies(g: &mut Game, owner: u8, x: i64, y: i64, radius_milli: i64) -> Vec<usize> {
    let mut found = g.units_near(x, y, milli(radius_milli));
    found.retain(|&u| g.alive(u) && !g.is_structure(u) && g.hostile(owner, g.owner(u)) && g.counter(u, "area_summon") == 0);
    found
}

fn bind(g: &mut Game, unit: usize, ticks: i64) {
    let due = g.ticks() + ticks;
    g.set_counter(unit, "area_summon", 1);
    g.set_counter(unit, "area_due", due);
    g.r.m.area_spells.reap.insert(unit);
}

fn cast_point_or_caster(g: &Game, caster: usize) -> (i64, i64) {
    match g.cast_point(caster) {
        (0, 0) => g.position(caster),
        point => point,
    }
}

fn start_march(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, MARCH);
    if rank == 0 {
        return;
    }
    let (x, y) = cast_point_or_caster(g, caster);
    let now = g.ticks();
    let kind = Kind::March { until: now + MARCH_DURATION };
    g.r.m.area_spells.active.push(Mark { kind, caster, x, y, rank, due: now + MARCH_PERIOD });
}

fn start_sigil(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, SIGIL);
    if rank == 0 {
        return;
    }
    let (x, y) = g.position(caster);
    let owner = g.owner(caster);
    let Some(unit) = g.spawn(owner, SIGIL_UNIT, x, y) else { return };
    bind(g, unit, SIGIL_LIFE + SUMMON_GRACE);
    let now = g.ticks();
    let kind = Kind::Sigil { unit, until: now + SIGIL_LIFE, slowed: BTreeSet::new() };
    g.r.m.area_spells.active.push(Mark { kind, caster, x, y, rank, due: now });
}

fn start_tombstone(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, TOMBSTONE);
    if rank == 0 {
        return;
    }
    let (x, y) = cast_point_or_caster(g, caster);
    let owner = g.owner(caster);
    let Some(unit) = g.spawn(owner, TOMBSTONE_UNIT, x, y) else { return };
    let life = by_rank(&TOMBSTONE_LIFE, rank);
    bind(g, unit, life + SUMMON_GRACE);
    g.set_counter(unit, "tomb_hits", by_rank(&TOMBSTONE_HITS, rank));
    let now = g.ticks();
    let kind = Kind::Tomb { unit, until: now + life, zombies: Vec::new() };
    g.r.m.area_spells.active.push(Mark { kind, caster, x, y, rank, due: now + TOMBSTONE_PERIOD });
}

fn start_flare(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, FLARE);
    if rank == 0 {
        return;
    }
    let (x, y) = cast_point_or_caster(g, caster);
    let due = g.ticks() + FLARE_PERIOD;
    g.r.m.area_spells.active.push(Mark { kind: Kind::Flare { left: FLARE_PULSES }, caster, x, y, rank, due });
}

fn start_bonds(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, BONDS);
    let Some(target) = g.cast_target(caster) else { return };
    if rank == 0 || !g.alive(target) {
        return;
    }
    let (x, y) = g.position(target);
    let owner = g.owner(caster);
    let limit = usize::try_from(rank + 3).unwrap_or(0);
    let mut members = vec![target];
    for unit in enemies(g, owner, x, y, BONDS_RADIUS) {
        if unit != target && members.len() < limit {
            members.push(unit);
        }
    }
    let now = g.ticks();
    let id = now * BOND_IDS_PER_TICK + caster as i64 + 1;
    let until = now + BONDS_DURATION;
    for &unit in &members {
        g.set_counter(unit, "bond_id", id);
        g.set_counter(unit, "bond_caster", caster as i64);
        g.set_counter(unit, "bond_due", until);
    }
    let bonds = &mut g.r.m.area_spells.bonds;
    bonds.retain(|_, bond| bond.until > now);
    bonds.insert(id, Bond { until, members });
}

fn share_bonds(g: &mut Game, victim: usize, dealt: i64) {
    let id = g.counter(victim, "bond_id");
    let now = g.ticks();
    if id == 0 || now >= g.counter(victim, "bond_due") || g.counter(victim, "bond_skip") == now {
        return;
    }
    if dealt <= BONDS_SMALLEST * WHOLE || dealt >= BONDS_LARGEST * WHOLE {
        return;
    }
    let caster = g.counter(victim, "bond_caster") as usize;
    let amount = dealt * BONDS_SHARE_PCT / (100 * WHOLE);
    let members = g.r.m.area_spells.bonds.get(&id).map(|bond| bond.members.clone()).unwrap_or_default();
    for other in members {
        if other != victim && g.alive(other) && g.counter(other, "bond_id") == id {
            g.set_counter(other, "bond_skip", now + 1);
            g.spell_damage(caster, other, amount, MAGICAL);
        }
    }
}

fn place_wall(g: &mut Game, caster: usize) {
    let (x, y) = cast_point_or_caster(g, caster);
    g.blocker_add(x.div_euclid(WHOLE) - 1, y.div_euclid(WHOLE) - 1, SHARDS_CELLS, SHARDS_CELLS, SHARDS_SECONDS);
}

fn destroy(g: &mut Game, unit: usize) {
    g.spell_damage(unit, unit, MAX_HIT, PURE);
}

fn step(g: &mut Game, mark: &mut Mark) -> bool {
    let now = g.ticks();
    match &mut mark.kind {
        Kind::March { until } => {
            let owner = g.owner(mark.caster);
            let damage = by_rank(&MARCH_DAMAGE, mark.rank) * MARCH_ROBOTS_PER_HIT;
            for unit in enemies(g, owner, mark.x, mark.y, MARCH_RADIUS) {
                g.spell_damage(mark.caster, unit, damage, MAGICAL);
            }
            mark.due += MARCH_PERIOD;
            now < *until
        }
        Kind::Sigil { unit, until, slowed } => {
            let sigil = *unit;
            if !g.alive(sigil) || now >= *until {
                if g.alive(sigil) {
                    destroy(g, sigil);
                }
                return false;
            }
            let (x, y) = g.position(sigil);
            let owner = g.owner(sigil);
            let keep = WHOLE * by_rank(&SIGIL_MOVE_KEEP, mark.rank) / 100;
            let cut = by_rank(&SIGIL_ATTACK_CUT, mark.rank);
            for enemy in enemies(g, owner, x, y, SIGIL_RADIUS) {
                g.apply_slow(enemy, SIGIL_SLOW_TICKS, keep);
                if g.counter(enemy, "sigil_due") == 0 {
                    g.set_counter(enemy, "sigil_cut", cut);
                    g.add_stat(enemy, S_ATTACK_SPEED, -cut);
                }
                g.set_counter(enemy, "sigil_due", now + SIGIL_SLOW_TICKS + 1);
                slowed.insert(enemy);
            }
            mark.due = now + SIGIL_REFRESH;
            true
        }
        Kind::Tomb { unit, until, zombies } => {
            let tomb = *unit;
            let standing = g.alive(tomb) && g.counter(tomb, "tomb_hits") > 0 && now < *until;
            for zombie in std::mem::take(zombies) {
                if !g.alive(zombie) {
                    continue;
                }
                if standing {
                    zombies.push(zombie);
                } else {
                    destroy(g, zombie);
                }
            }
            if !standing {
                if g.alive(tomb) {
                    destroy(g, tomb);
                }
                return false;
            }
            let (x, y) = g.position(tomb);
            let owner = g.owner(tomb);
            for target in enemies(g, owner, x, y, TOMBSTONE_RADIUS) {
                if zombies.len() >= ZOMBIE_CAP {
                    break;
                }
                let (tx, ty) = g.position(target);
                if let Some(zombie) = g.spawn(owner, ZOMBIE_UNIT, tx, ty) {
                    bind(g, zombie, *until - now + SUMMON_GRACE);
                    zombies.push(zombie);
                }
            }
            mark.due = now + TOMBSTONE_PERIOD;
            true
        }
        Kind::Flare { left } => {
            let owner = g.owner(mark.caster);
            let mut heroes = enemies(g, owner, mark.x, mark.y, FLARE_RADIUS);
            heroes.retain(|&u| g.is_attributed(u));
            if !heroes.is_empty() {
                let each = by_rank(&FLARE_DAMAGE, mark.rank) / (FLARE_PULSES * heroes.len() as i64);
                for unit in heroes {
                    g.spell_damage(mark.caster, unit, each, MAGICAL);
                }
            }
            *left -= 1;
            mark.due += FLARE_PERIOD;
            *left > 0
        }
    }
}

fn release_slowed(g: &mut Game, kind: Kind) {
    let Kind::Sigil { slowed, .. } = kind else { return };
    for unit in slowed {
        if g.counter(unit, "sigil_due") != 0 {
            let cut = g.counter(unit, "sigil_cut");
            g.add_stat(unit, S_ATTACK_SPEED, cut);
            g.set_counter(unit, "sigil_due", 0);
        }
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        MARCH => start_march(g, caster),
        SIGIL => start_sigil(g, caster),
        TOMBSTONE => start_tombstone(g, caster),
        FLARE => start_flare(g, caster),
        BONDS => start_bonds(g, caster),
        SHARDS => place_wall(g, caster),
        _ => {}
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let victim = hit.victim as usize;
    share_bonds(g, victim, i64::from(hit.dealt));
    if !g.alive(victim) {
        return;
    }
    let hits = g.counter(victim, "tomb_hits");
    if hits > 0 {
        g.set_counter(victim, "tomb_hits", hits - 1);
        if hits <= 1 {
            destroy(g, victim);
        }
    }
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    if !g.r.m.area_spells.active.is_empty() {
        let mut kept = Vec::new();
        for mut mark in std::mem::take(&mut g.r.m.area_spells.active) {
            if now < mark.due || step(g, &mut mark) {
                kept.push(mark);
            } else {
                release_slowed(g, mark.kind);
            }
        }
        g.r.m.area_spells.active = kept;
    }
    let reap: Vec<usize> = g.r.m.area_spells.reap.iter().copied().collect();
    for unit in reap {
        let alive = g.alive(unit);
        if alive && now < g.counter(unit, "area_due") {
            continue;
        }
        g.r.m.area_spells.reap.remove(&unit);
        if alive {
            destroy(g, unit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::spells::field::Field;

    #[test]
    fn march_of_the_machines_hits_an_enemy_once_a_second_for_six_seconds() {
        let mut f = Field::duel();
        f.learn(MARCH, 4);
        let (caster, foe) = (f.caster, f.foe);
        f.toughen(foe);
        let (x, y) = f.game().position(foe);
        let now = f.game().ticks();
        let kind = Kind::March { until: now + MARCH_DURATION };
        f.r.m.area_spells.active.push(Mark { kind, caster, x, y, rank: 4, due: now + MARCH_PERIOD });
        let mut hits = 0;
        for _ in 0..MARCH_DURATION + 2 * MARCH_PERIOD {
            f.heal_to_full(foe);
            let before = f.w.hp[foe];
            f.w.ticks += 1;
            on_tick(&mut f.game());
            if f.w.hp[foe] < before {
                hits += 1;
            }
        }
        assert_eq!(hits, 6);
        assert!(f.r.m.area_spells.active.is_empty(), "the march ends after its duration");
    }

    #[test]
    fn bound_units_take_a_quarter_of_the_damage_dealt_to_one_of_them() {
        let mut f = Field::duel();
        let (caster, foe) = (f.caster, f.foe);
        let (x, y) = f.game().position(foe);
        let owner = f.game().owner(foe);
        let other = f.game().spawn(owner, "axe", x, y).expect("a second enemy");
        let now = f.game().ticks();
        let until = now + BONDS_DURATION;
        for unit in [foe, other] {
            let mut g = f.game();
            g.set_counter(unit, "bond_id", 7);
            g.set_counter(unit, "bond_caster", caster as i64);
            g.set_counter(unit, "bond_due", until);
        }
        f.r.m.area_spells.bonds.insert(7, Bond { until, members: vec![foe, other] });
        let before = f.w.hp[other];
        let hit = f.attack(100);
        on_hit(&mut f.game(), &hit);
        assert!(f.w.hp[other] < before, "the other member is hurt");
        assert_eq!(f.game().counter(other, "bond_skip"), now + 1, "the shared damage is not shared again");
        let small = f.attack(BONDS_SMALLEST);
        let hurt = f.w.hp[other];
        on_hit(&mut f.game(), &small);
        assert_eq!(f.w.hp[other], hurt, "a hit of ten or less is not shared");
    }

    #[test]
    fn a_tombstone_falls_after_its_count_of_hits_whatever_they_deal() {
        let mut f = Field::duel();
        let foe = f.foe;
        let (x, y) = f.game().position(foe);
        let owner = f.game().owner(foe);
        let tomb = f.game().spawn(owner, TOMBSTONE_UNIT, x, y).expect("a tombstone");
        f.game().set_counter(tomb, "tomb_hits", 2);
        let hit = HitRecord { attacker: f.caster as i32, victim: tomb as u32, dealt: 1, attack: true };
        on_hit(&mut f.game(), &hit);
        assert!(f.game().alive(tomb), "one hit is left");
        on_hit(&mut f.game(), &hit);
        assert!(!f.game().alive(tomb), "the last hit destroys it");
    }
}
