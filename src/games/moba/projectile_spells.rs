use std::collections::{BTreeMap, BTreeSet};

use super::game::{direction, milli, Game, WHOLE};
use super::spell_lib::rank_of;

const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const MAX_HIT: i64 = 32_767;
const WAR3_UNITS_PER_CELL: i64 = 64;
const WAR3_UNIT: i64 = WHOLE / WAR3_UNITS_PER_CELL;

const ARROW: &str = "mirana_elune_s_arrow";
const ARROW_STEP: i64 = 125 * WAR3_UNIT / 2;
const ARROW_RADIUS_MILLI: i64 = 2_188;
const ARROW_BUCKET: i64 = 150 * WAR3_UNIT;
const ARROW_BUCKET_CAP: i64 = 11;
const ARROW_DAMAGE_PER_RANK: i64 = 90;
const ARROW_DAMAGE_BASE: i64 = -40;
const ARROW_DAMAGE_PER_BUCKET: i64 = 14;
const ARROW_STUN_TICKS_PER_BUCKET: i64 = 8;
const ARROW_SPARED_LIFE: i64 = 2_500 * WHOLE;

const SONIC_WAVE: &str = "queenofpain_sonic_wave";
const SONIC_WAVE_STEP: i64 = 50 * WAR3_UNIT;
const SONIC_WAVE_REACH: i64 = 800 * WAR3_UNIT;
const SONIC_WAVE_RADIUS_START: i64 = 100 * WAR3_UNIT;
const SONIC_WAVE_RADIUS_END: i64 = 450 * WAR3_UNIT;
const SONIC_WAVE_BASE: i64 = 200;
const SONIC_WAVE_PER_RANK: i64 = 90;

const DEATH_PULSE: &str = "necrolyte_death_pulse";
const DEATH_PULSE_STEP: i64 = 25 * WAR3_UNIT;
const DEATH_PULSE_REACH: i64 = 500 * WAR3_UNIT;
const DEATH_PULSE_DAMAGE_BASE: i64 = 75;
const DEATH_PULSE_DAMAGE_PER_RANK: i64 = 50;
const DEATH_PULSE_HEAL_BASE: i64 = 50;
const DEATH_PULSE_HEAL_PER_RANK: i64 = 20;

const HOOKSHOT: &str = "rattletrap_hookshot";
const HOOKSHOT_STEP: i64 = 125 * WAR3_UNIT;
const HOOKSHOT_RADIUS_MILLI: i64 = 1_562;
const HOOKSHOT_DAMAGE: [i64; 3] = [100, 200, 300];
const HOOKSHOT_STUN_TICKS: [i64; 3] = [16, 24, 32];

const ILLUSORY_ORB: &str = "puck_illusory_orb";
const ORB_STEP: i64 = 75 * WAR3_UNIT / 2;
const ORB_REACH: i64 = 1_950 * WAR3_UNIT;
const ORB_RADIUS_MILLI: i64 = 2_344;
const ORB_DAMAGE: [i64; 4] = [70, 140, 210, 280];
const ORB_COOLDOWN: i64 = 176;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Arrow,
    SonicWave,
    DeathPulse,
    Hookshot,
    IllusoryOrb,
}

impl Kind {
    fn step(self) -> i64 {
        match self {
            Kind::Arrow => ARROW_STEP,
            Kind::SonicWave => SONIC_WAVE_STEP,
            Kind::DeathPulse => DEATH_PULSE_STEP,
            Kind::Hookshot => HOOKSHOT_STEP,
            Kind::IllusoryOrb => ORB_STEP,
        }
    }

    fn radius(self, flown: i64) -> i64 {
        match self {
            Kind::Arrow => milli(ARROW_RADIUS_MILLI),
            Kind::SonicWave => SONIC_WAVE_RADIUS_START + ((SONIC_WAVE_RADIUS_END - SONIC_WAVE_RADIUS_START) * flown).div_euclid(SONIC_WAVE_REACH),
            Kind::DeathPulse => flown,
            Kind::Hookshot => milli(HOOKSHOT_RADIUS_MILLI),
            Kind::IllusoryOrb => milli(ORB_RADIUS_MILLI),
        }
    }

    fn stops_at_first(self) -> bool {
        matches!(self, Kind::Arrow | Kind::Hookshot)
    }
}

struct Flight {
    serial: u64,
    kind: Kind,
    caster: usize,
    rank: i64,
    from: (i64, i64),
    heading: (f64, f64),
    flown: i64,
    reach: f64,
    ended: bool,
    hit: BTreeSet<usize>,
}

impl Flight {
    fn at(&self) -> (i64, i64) {
        let along = |start: i64, share: f64| (start as f64 + share * self.flown as f64).floor() as i64;
        (along(self.from.0, self.heading.0), along(self.from.1, self.heading.1))
    }
}

struct Orb {
    serial: u64,
    at: (i64, i64),
}

#[derive(Default)]
pub struct State {
    flights: Vec<Flight>,
    orbs: BTreeMap<usize, Orb>,
    launched: u64,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { flights, orbs, launched: _ } = self;
        orbs.remove(&unit);
        flights.retain(|flight| flight.caster != unit);
        for flight in flights {
            flight.hit.remove(&unit);
        }
    }
}

fn state<'g>(g: &'g mut Game<'_>) -> &'g mut State {
    &mut g.r.m.projectile_spells
}

fn by_rank(row: &[i64], rank: i64) -> i64 {
    row[(rank.clamp(1, row.len() as i64) - 1) as usize]
}

fn launch(g: &mut Game, kind: Kind, caster: usize, rank: i64, heading: (f64, f64), reach: f64) -> u64 {
    let from = g.position(caster);
    let state = state(g);
    state.launched += 1;
    let serial = state.launched;
    state.flights.push(Flight { serial, kind, caster, rank, from, heading, flown: 0, reach, ended: false, hit: BTreeSet::new() });
    serial
}

fn aim(g: &Game, caster: usize) -> ((f64, f64), f64) {
    let (x, y) = g.position(caster);
    let (tx, ty) = g.cast_point(caster);
    let (dx, dy) = (tx - x, ty - y);
    (direction(x, y, tx, ty), ((dx * dx + dy * dy) as f64).sqrt())
}

fn start_to_point(g: &mut Game, kind: Kind, caster: usize, ability: &str) {
    let rank = rank_of(g, caster, ability);
    if rank != 0 {
        let (heading, reach) = aim(g, caster);
        launch(g, kind, caster, rank, heading, reach);
    }
}

fn start_sonic_wave(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, SONIC_WAVE);
    if rank != 0 {
        let (heading, _) = aim(g, caster);
        launch(g, Kind::SonicWave, caster, rank, heading, SONIC_WAVE_REACH as f64);
    }
}

fn start_death_pulse(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, DEATH_PULSE);
    if rank != 0 {
        launch(g, Kind::DeathPulse, caster, rank, (0.0, 0.0), DEATH_PULSE_REACH as f64);
    }
}

fn set_orb_cooldown(g: &mut Game, caster: usize, ticks: i64) {
    for row in g.unit_abilities(caster) {
        if row.name == ILLUSORY_ORB {
            g.start_cooldown(caster, row.slot, ticks);
        }
    }
}

fn ride_orb(g: &mut Game, caster: usize) -> bool {
    let Some(orb) = state(g).orbs.remove(&caster) else { return false };
    g.teleport(caster, orb.at.0, orb.at.1);
    if let Some(flight) = state(g).flights.iter_mut().find(|flight| flight.serial == orb.serial) {
        flight.ended = true;
    }
    set_orb_cooldown(g, caster, ORB_COOLDOWN);
    true
}

fn start_orb(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, ILLUSORY_ORB);
    if rank == 0 || ride_orb(g, caster) {
        return;
    }
    let (heading, _) = aim(g, caster);
    let serial = launch(g, Kind::IllusoryOrb, caster, rank, heading, ORB_REACH as f64);
    let at = g.position(caster);
    state(g).orbs.insert(caster, Orb { serial, at });
    set_orb_cooldown(g, caster, 0);
}

fn arrow_hit(g: &mut Game, flight: &Flight, victim: usize) {
    let bucket = flight.flown.div_euclid(ARROW_BUCKET).min(ARROW_BUCKET_CAP);
    let past = (bucket - 1).max(0);
    let damage = if g.is_hero(victim) {
        ARROW_DAMAGE_PER_RANK * flight.rank + ARROW_DAMAGE_BASE + ARROW_DAMAGE_PER_BUCKET * past
    } else if g.max_hp(victim) < ARROW_SPARED_LIFE {
        MAX_HIT
    } else {
        return;
    };
    g.spell_damage(flight.caster, victim, damage, MAGICAL);
    g.apply_status(victim, "stun", (ARROW_STUN_TICKS_PER_BUCKET * past).max(1));
}

fn pulse_hit(g: &mut Game, flight: &Flight, victim: usize) {
    if g.hostile(g.owner(flight.caster), g.owner(victim)) {
        g.spell_damage(flight.caster, victim, DEATH_PULSE_DAMAGE_BASE + DEATH_PULSE_DAMAGE_PER_RANK * flight.rank, MAGICAL);
    } else {
        let healed = g.hp(victim) + (DEATH_PULSE_HEAL_BASE + DEATH_PULSE_HEAL_PER_RANK * flight.rank) * WHOLE;
        g.set_hp(victim, healed);
    }
}

fn hookshot_hit(g: &mut Game, flight: &Flight, victim: usize) {
    g.spell_damage(flight.caster, victim, by_rank(&HOOKSHOT_DAMAGE, flight.rank), MAGICAL);
    g.apply_status(victim, "stun", by_rank(&HOOKSHOT_STUN_TICKS, flight.rank));
    let (x, y) = g.position(victim);
    let beside = |at: i64, share: f64| (at as f64 - share * WHOLE as f64).floor() as i64;
    g.teleport(flight.caster, beside(x, flight.heading.0), beside(y, flight.heading.1));
}

fn strike(g: &mut Game, flight: &Flight, victim: usize) {
    match flight.kind {
        Kind::Arrow => arrow_hit(g, flight, victim),
        Kind::SonicWave => {
            g.spell_damage(flight.caster, victim, SONIC_WAVE_BASE + SONIC_WAVE_PER_RANK * flight.rank, PURE);
        }
        Kind::DeathPulse => pulse_hit(g, flight, victim),
        Kind::Hookshot => hookshot_hit(g, flight, victim),
        Kind::IllusoryOrb => {
            g.spell_damage(flight.caster, victim, by_rank(&ORB_DAMAGE, flight.rank), MAGICAL);
        }
    }
}

fn sweep(g: &mut Game, flight: &mut Flight) -> bool {
    let (x, y) = flight.at();
    let owner = g.owner(flight.caster);
    let ring = flight.kind == Kind::DeathPulse;
    for unit in g.units_near(x, y, flight.kind.radius(flight.flown)) {
        if !g.alive(unit) || g.is_structure(unit) || flight.hit.contains(&unit) {
            continue;
        }
        if !ring && (unit == flight.caster || !g.hostile(owner, g.owner(unit))) {
            continue;
        }
        flight.hit.insert(unit);
        strike(g, flight, unit);
        if flight.kind.stops_at_first() {
            return true;
        }
    }
    false
}

fn step_flight(g: &mut Game, flight: &mut Flight) -> bool {
    flight.flown += flight.kind.step();
    let stopped = sweep(g, flight);
    let done = stopped || flight.ended || flight.flown as f64 >= flight.reach;
    if flight.kind == Kind::IllusoryOrb {
        follow_orb(g, flight, done);
    }
    !done && g.alive(flight.caster)
}

fn follow_orb(g: &mut Game, flight: &Flight, done: bool) {
    let at = flight.at();
    let orbs = &mut state(g).orbs;
    let Some(orb) = orbs.get_mut(&flight.caster).filter(|orb| orb.serial == flight.serial) else { return };
    orb.at = at;
    if done {
        orbs.remove(&flight.caster);
        set_orb_cooldown(g, flight.caster, ORB_COOLDOWN);
    }
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        ARROW => start_to_point(g, Kind::Arrow, caster, ARROW),
        SONIC_WAVE => start_sonic_wave(g, caster),
        DEATH_PULSE => start_death_pulse(g, caster),
        HOOKSHOT => start_to_point(g, Kind::Hookshot, caster, HOOKSHOT),
        ILLUSORY_ORB => start_orb(g, caster),
        _ => {}
    }
}

pub fn on_tick(g: &mut Game) {
    let mut flights = std::mem::take(&mut state(g).flights);
    flights.retain_mut(|flight| step_flight(g, flight));
    state(g).flights = flights;
}

#[cfg(test)]
mod tests {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;
    use jayzee_engine::world::EngineWorld;

    use super::*;
    use crate::games::moba::rules::MobaRules;
    use crate::games::moba::spell_lib::{held, slot_of};
    use crate::games::moba::witness::MOBA;

    const PLAYER: u8 = 0;

    fn with_game(run: impl FnOnce(&mut Game)) {
        let mut world: EngineWorld = load_native(MOBA.image, MOBA.rules, 1024).expect("moba loads");
        let mut rules = MobaRules::default();
        run(&mut Game { w: &mut world, r: &mut rules });
    }

    fn enemy_player(g: &Game) -> u8 {
        (0..16).find(|&player| g.hostile(PLAYER, player)).expect("a hostile player")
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

    fn fly(g: &mut Game, kind: Kind, caster: usize, target: usize) {
        let (x, y) = g.position(caster);
        let (tx, ty) = g.position(target);
        launch(g, kind, caster, 1, direction(x, y, tx, ty), ORB_REACH as f64);
    }

    #[test]
    fn a_death_pulse_heals_allies_and_hurts_enemies_once_each_and_then_ends() {
        with_game(|g| {
            let foe = enemy_player(g);
            let necro = hero(g, PLAYER, "necrolyte", 3);
            learn(g, necro, DEATH_PULSE);
            let friend = hero(g, PLAYER, "axe", 4);
            let victim = hero(g, foe, "sven", 5);
            assert!(g.w.set_health(friend, (100 * WHOLE) as i32, (2000 * WHOLE) as i32));
            on_cast(g, necro, DEATH_PULSE);
            for _ in 0..DEATH_PULSE_REACH / DEATH_PULSE_STEP {
                on_tick(g);
            }
            assert_eq!(g.hp(friend), 170 * WHOLE);
            assert!(g.hp(victim) < g.max_hp(victim));
            assert!(state(g).flights.is_empty());
        });
    }

    #[test]
    fn a_hookshot_stops_at_the_first_enemy_and_pulls_the_caster_beside_it() {
        with_game(|g| {
            let foe = enemy_player(g);
            let clock = hero(g, PLAYER, "rattletrap", 3);
            let near = hero(g, foe, "sven", 9);
            let far = hero(g, foe, "lina", 14);
            fly(g, Kind::Hookshot, clock, near);
            for _ in 0..12 {
                on_tick(g);
            }
            assert!(held(g, near, "stun"));
            assert!(!held(g, far, "stun"));
            let (x, y) = g.position(near);
            assert!(g.within(clock, x, y, 2_000), "the caster stands beside its victim");
        });
    }

    #[test]
    fn a_second_cast_rides_the_orb_and_starts_its_cooldown() {
        with_game(|g| {
            let puck = hero(g, PLAYER, "puck", 3);
            learn(g, puck, ILLUSORY_ORB);
            let slot = slot_of(g, puck, ILLUSORY_ORB).expect("slot");
            on_cast(g, puck, ILLUSORY_ORB);
            assert_eq!(g.unit_cooldown(puck, slot), 0);
            on_tick(g);
            assert!(state(g).orbs.contains_key(&puck));
            on_cast(g, puck, ILLUSORY_ORB);
            assert_eq!(g.unit_cooldown(puck, slot), ORB_COOLDOWN);
            on_tick(g);
            assert!(state(g).flights.is_empty());
        });
    }

    #[test]
    fn the_sonic_wave_widens_from_its_start_radius_to_its_end_radius() {
        assert_eq!(Kind::SonicWave.radius(0), SONIC_WAVE_RADIUS_START);
        assert_eq!(Kind::SonicWave.radius(SONIC_WAVE_REACH), SONIC_WAVE_RADIUS_END);
    }
}
