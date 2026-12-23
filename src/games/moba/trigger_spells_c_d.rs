use std::collections::{BTreeMap, BTreeSet, VecDeque};

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Game, TICKS, WHOLE};
use super::spell_lib::{agility_of, enemies_around, enemy_of, held, heroes, rank_of, scepter, strength_of, targetable_enemy};

const PHYSICAL: i64 = 1;
const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const MAX_HIT: i64 = 32_767;
const S_DAMAGE: usize = 0;
const S_ARMOR: usize = 1;
const S_SPEED_PCT: usize = 19;
const S_AGILITY: usize = 23;

#[derive(Default)]
pub struct State {
    pending_home: BTreeSet<usize>,
    surging: BTreeSet<usize>,
    shelled: BTreeSet<usize>,
    history: BTreeMap<usize, VecDeque<(i64, i64)>>,
    weaving: BTreeSet<usize>,
    persuaded: BTreeMap<usize, Vec<usize>>,
    storms: Vec<Storm>,
    stampeders: BTreeSet<usize>,
    frostbitten: BTreeSet<usize>,
    rifting: BTreeSet<usize>,
    strikes: Vec<Strikes>,
    poisoned: BTreeSet<usize>,
    walls: Vec<Wall>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State {
            pending_home,
            surging,
            shelled,
            history,
            weaving,
            persuaded,
            storms,
            stampeders,
            frostbitten,
            rifting,
            strikes,
            poisoned,
            walls,
        } = self;
        for units in [pending_home, surging, shelled, weaving, stampeders, frostbitten, rifting, poisoned] {
            units.remove(&unit);
        }
        history.remove(&unit);
        persuaded.remove(&unit);
        for followers in persuaded.values_mut() {
            followers.retain(|&follower| follower != unit);
        }
        storms.retain(|storm| storm.caster != unit);
        strikes.retain(|strike| strike.caster != unit && strike.target != unit);
        walls.retain(|wall| wall.caster != unit);
        for wall in walls {
            wall.hit.remove(&unit);
        }
    }
}

fn state<'g>(g: &'g mut Game<'_>) -> &'g mut State {
    &mut g.r.m.trigger_spells_c_d
}

fn ids(set: &BTreeSet<usize>) -> Vec<usize> {
    set.iter().copied().collect()
}

fn by_rank<T: Copy>(row: &[T], rank: i64) -> T {
    row[(rank.clamp(1, row.len() as i64) - 1) as usize]
}

fn immune(g: &Game, unit: usize) -> bool {
    held(g, unit, "spell_immunity")
}

fn aimed_enemy(g: &Game, caster: usize) -> Option<usize> {
    let target = g.cast_target(caster);
    if targetable_enemy(g, caster, target) { target } else { None }
}

fn aimed_unit(g: &Game, caster: usize) -> Option<usize> {
    g.cast_target(caster).filter(|&target| g.alive(target))
}

fn alive_source(g: &Game, unit: usize, counter: &str) -> Option<usize> {
    usize::try_from(g.counter(unit, counter) - 1).ok().filter(|&source| g.alive(source))
}

const CHAOS_BOLT: &str = "chaos_knight_chaos_bolt";
const CHAOS_BOLT_DAMAGE: [(i64, i64); 4] = [(75, 200), (100, 225), (125, 250), (150, 275)];
const CHAOS_BOLT_STUN_SECONDS: [(i64, i64); 4] = [(1, 2), (1, 3), (1, 4), (2, 4)];

fn chaos_bolt_damage(rank: i64, stun: i64) -> i64 {
    let (low, high) = by_rank(&CHAOS_BOLT_DAMAGE, rank);
    let (shortest, longest) = by_rank(&CHAOS_BOLT_STUN_SECONDS, rank);
    high - ((stun - shortest * TICKS) * (high - low)).div_euclid((longest - shortest) * TICKS)
}

fn chaos_bolt(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, CHAOS_BOLT);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let (shortest, longest) = by_rank(&CHAOS_BOLT_STUN_SECONDS, rank);
    let stun = shortest * TICKS + g.random((longest - shortest) * TICKS + 1);
    if !g.spell_damage(caster, target, chaos_bolt_damage(rank, stun), MAGICAL) {
        g.apply_status(target, "stun", stun);
    }
}

const TEST_OF_FAITH: &str = "chen_test_of_faith";
const FAITH_BASE_SECONDS: i64 = 7;
const FAITH_OWN_HERO_DELAY: i64 = 2;
const FAITH_TO_START: i64 = 0;

fn schedule_move(g: &mut Game, unit: usize, delay: i64, destination: i64) {
    let due = g.ticks() + delay;
    g.set_counter(unit, "faith_due", due);
    g.set_counter(unit, "faith_to", destination);
    state(g).pending_home.insert(unit);
}

fn send_to_start(g: &mut Game, unit: usize) {
    if let Some((x, y)) = g.seat_start(g.owner(unit)) {
        g.teleport(unit, x, y);
    }
}

fn test_of_faith(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, TEST_OF_FAITH);
    let Some(target) = aimed_unit(g, caster) else { return };
    if rank == 0 {
        return;
    }
    if enemy_of(g, caster, target) {
        if !immune(g, target) {
            let damage = 50 * rank + g.random(50 * rank + 1);
            g.spell_damage(caster, target, damage, PURE);
        }
        return;
    }
    let delay = (FAITH_BASE_SECONDS - rank) * TICKS;
    let player = g.owner(caster);
    let own = g.owner(target) == player;
    if g.is_hero(target) {
        if target == caster {
            for unit in g.units(Some(player)) {
                if unit != caster && !g.is_hero(unit) && g.is_summoned(unit) {
                    schedule_move(g, unit, delay, caster as i64 + 1);
                }
            }
        } else if own {
            schedule_move(g, target, FAITH_OWN_HERO_DELAY, FAITH_TO_START);
        } else {
            schedule_move(g, target, delay, FAITH_TO_START);
        }
    } else if own {
        send_to_start(g, target);
    }
}

fn move_pending(g: &mut Game) {
    for unit in ids(&state(g).pending_home) {
        if g.counter(unit, "faith_due") > g.ticks() && g.alive(unit) {
            continue;
        }
        let to = g.counter(unit, "faith_to");
        g.set_counter(unit, "faith_due", 0);
        state(g).pending_home.remove(&unit);
        if !g.alive(unit) {
            continue;
        }
        if to == FAITH_TO_START {
            send_to_start(g, unit);
        } else if let Some(host) = alive_source(g, unit, "faith_to") {
            let (x, y) = g.position(host);
            g.teleport(unit, x, y);
        }
    }
}

const HAND_OF_GOD: &str = "chen_hand_of_god";

fn hand_of_god(g: &mut Game, caster: usize) {
    for unit in g.units(Some(g.owner(caster))) {
        if !g.is_hero(unit) && !g.is_structure(unit) {
            g.set_hp(unit, MAX_HIT * WHOLE);
        }
    }
}

const MARKSMANSHIP: &str = "drow_ranger_marksmanship";
const MARKSMANSHIP_AGILITY: [i64; 3] = [40, 60, 80];
const MARKSMANSHIP_RADIUS_MILLI: i64 = 6_641;
const MARKSMANSHIP_PERIOD: i64 = 8;

fn marksmanship_bonus(g: &Game, hero: usize) -> i64 {
    if !g.alive(hero) {
        return 0;
    }
    let rank = rank_of(g, hero, MARKSMANSHIP);
    if rank <= 0 || held(g, hero, "break") {
        return 0;
    }
    let (x, y) = g.position(hero);
    if enemies_around(g, hero, x, y, MARKSMANSHIP_RADIUS_MILLI).into_iter().any(|unit| g.is_hero(unit)) {
        return 0;
    }
    by_rank(&MARKSMANSHIP_AGILITY, rank)
}

fn marksmanship_scan(g: &mut Game) {
    for hero in heroes(g) {
        let bonus = marksmanship_bonus(g, hero);
        let have = g.counter(hero, "marksman_agility");
        if bonus != have {
            g.add_stat(hero, S_AGILITY, bonus - have);
            g.set_counter(hero, "marksman_agility", bonus);
        }
    }
}

const SURGE: &str = "dark_seer_surge";
const SURGE_TICKS: [i64; 4] = [48, 72, 96, 120];
const SURGE_BOOST_PERCENT: i64 = 1000;

fn end_speed_boost(g: &mut Game, unit: usize, speed: &str, due: &str) {
    let boost = g.counter(unit, speed);
    g.add_stat(unit, S_SPEED_PCT, -boost);
    g.set_counter(unit, speed, 0);
    g.set_counter(unit, due, 0);
}

fn surge(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, SURGE);
    let Some(target) = aimed_unit(g, caster) else { return };
    if rank == 0 {
        return;
    }
    if g.counter(target, "surge_speed") == 0 {
        g.add_stat(target, S_SPEED_PCT, SURGE_BOOST_PERCENT);
        g.set_counter(target, "surge_speed", SURGE_BOOST_PERCENT);
    }
    let due = g.ticks() + by_rank(&SURGE_TICKS, rank);
    g.set_counter(target, "surge_due", due);
    state(g).surging.insert(target);
}

fn expire_surges(g: &mut Game) {
    for unit in ids(&state(g).surging) {
        if g.ticks() >= g.counter(unit, "surge_due") || !g.alive(unit) {
            end_speed_boost(g, unit, "surge_speed", "surge_due");
            state(g).surging.remove(&unit);
        }
    }
}

const ION_SHELL: &str = "dark_seer_ion_shell";
const ION_SHELL_RADIUS_MILLI: i64 = 4_297;
const ION_SHELL_PER_PULSE: [i64; 4] = [15, 25, 35, 45];
const ION_SHELL_PERIOD: i64 = 8;
const ION_SHELL_TICKS: i64 = 25 * TICKS;

fn ion_shell(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, ION_SHELL).min(ION_SHELL_PER_PULSE.len() as i64);
    let Some(target) = aimed_unit(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let now = g.ticks();
    g.set_counter(target, "ion_source", caster as i64 + 1);
    g.set_counter(target, "ion_rank", rank);
    g.set_counter(target, "ion_due", now + ION_SHELL_TICKS);
    g.set_counter(target, "ion_next", now + ION_SHELL_PERIOD);
    state(g).shelled.insert(target);
}

fn pulse_shells(g: &mut Game) {
    for unit in ids(&state(g).shelled) {
        let now = g.ticks();
        let source = alive_source(g, unit, "ion_source").filter(|_| g.alive(unit) && now < g.counter(unit, "ion_due"));
        let Some(source) = source else {
            g.set_counter(unit, "ion_source", 0);
            state(g).shelled.remove(&unit);
            continue;
        };
        if now < g.counter(unit, "ion_next") {
            continue;
        }
        g.set_counter(unit, "ion_next", now + ION_SHELL_PERIOD);
        let damage = by_rank(&ION_SHELL_PER_PULSE, g.counter(unit, "ion_rank"));
        let (x, y) = g.position(unit);
        for enemy in enemies_around(g, source, x, y, ION_SHELL_RADIUS_MILLI) {
            if !immune(g, enemy) {
                g.spell_damage(source, enemy, damage, MAGICAL);
            }
        }
    }
}

const GLIMPSE: &str = "disruptor_glimpse";
const GLIMPSE_SAMPLES: usize = 5;
const GLIMPSE_PERIOD: i64 = TICKS;

fn sample_positions(g: &mut Game) {
    for hero in heroes(g) {
        if !g.alive(hero) {
            continue;
        }
        let here = g.position(hero);
        let trail = state(g).history.entry(hero).or_default();
        trail.push_front(here);
        trail.truncate(GLIMPSE_SAMPLES);
    }
}

fn glimpse(g: &mut Game, caster: usize) {
    let Some(target) = aimed_enemy(g, caster) else { return };
    let back = state(g).history.get(&target).and_then(|trail| trail.back().copied());
    if let Some((x, y)) = back {
        g.teleport(target, x, y);
    }
}

const WEAVE: &str = "dazzle_weave";
const WEAVE_RADIUS_MILLI: i64 = 9_375;
const WEAVE_TICKS: i64 = 24 * TICKS;
const WEAVE_BASE_MILLI: i64 = 500;
const WEAVE_PER_RANK_MILLI: i64 = 250;

fn set_weave_armor(g: &mut Game, unit: usize, armor: i64) {
    let have = g.counter(unit, "weave_armor");
    g.add_stat(unit, S_ARMOR, armor - have);
    g.set_counter(unit, "weave_armor", armor);
}

fn weave(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, WEAVE);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let per_milli = WEAVE_BASE_MILLI + WEAVE_PER_RANK_MILLI * rank;
    let owner = g.owner(caster);
    let now = g.ticks();
    for unit in g.units_near(x, y, milli(WEAVE_RADIUS_MILLI)) {
        if !g.alive(unit) || !(g.is_hero(unit) || g.is_summoned(unit)) {
            continue;
        }
        let sign = if g.hostile(owner, g.owner(unit)) { -1 } else { 1 };
        set_weave_armor(g, unit, 0);
        g.set_counter(unit, "weave_sign", sign);
        g.set_counter(unit, "weave_per", per_milli);
        g.set_counter(unit, "weave_acc", 0);
        g.set_counter(unit, "weave_next", now + TICKS);
        g.set_counter(unit, "weave_end", now + WEAVE_TICKS);
        state(g).weaving.insert(unit);
    }
}

fn pulse_weaves(g: &mut Game) {
    for unit in ids(&state(g).weaving) {
        let now = g.ticks();
        if now >= g.counter(unit, "weave_end") || !g.alive(unit) {
            set_weave_armor(g, unit, 0);
            g.set_counter(unit, "weave_end", 0);
            state(g).weaving.remove(&unit);
        } else if now >= g.counter(unit, "weave_next") {
            let gathered = g.counter(unit, "weave_acc") + g.counter(unit, "weave_per");
            g.set_counter(unit, "weave_acc", gathered);
            g.set_counter(unit, "weave_next", now + TICKS);
            let armor = g.counter(unit, "weave_sign") * gathered.div_euclid(1000);
            set_weave_armor(g, unit, armor);
        }
    }
}

const PERSUASION: &str = "chen_holy_persuasion";
const PERSUASION_LIFE_BASE: i64 = 600;
const PERSUASION_LIFE_PER_RANK: i64 = 100;

fn holy_persuasion(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, PERSUASION);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 || g.is_hero(target) || g.is_structure(target) {
        return;
    }
    let mark = caster as i64 + 1;
    let mut kept = state(g).persuaded.remove(&caster).unwrap_or_default();
    kept.retain(|&unit| g.alive(unit) && g.counter(unit, "persuaded_by") == mark);
    while kept.len() as i64 >= rank {
        let oldest = kept.remove(0);
        g.set_counter(oldest, "persuaded_by", 0);
        g.spell_damage(caster, oldest, MAX_HIT, PURE);
    }
    g.cmd_set_owner(target, g.owner(caster));
    g.raise_max_hp(target, PERSUASION_LIFE_BASE + PERSUASION_LIFE_PER_RANK * rank);
    g.set_counter(target, "persuaded_by", mark);
    kept.push(target);
    state(g).persuaded.insert(caster, kept);
}

const DEVOUR: &str = "doom_bringer_devour";
const DEVOUR_GOLD_PER_RANK: i64 = 25;

fn devour(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, DEVOUR);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 || g.is_hero(target) || g.is_structure(target) {
        return;
    }
    g.spell_damage(caster, target, MAX_HIT, PURE);
    g.cmd_add_gold(g.owner(caster), DEVOUR_GOLD_PER_RANK * rank);
}

const STATIC_STORM: &str = "disruptor_static_storm";
const STATIC_STORM_DAMAGE_RADIUS_MILLI: i64 = 7_422;
const STATIC_STORM_SILENCE_RADIUS_MILLI: i64 = 7_031;
const STATIC_STORM_PULSES: i64 = 20;
const STATIC_STORM_PERIOD: i64 = 4;
const STATIC_STORM_PULSES_PER_SECOND: i64 = 4;

struct Storm {
    caster: usize,
    rank: i64,
    x: i64,
    y: i64,
    pulse: i64,
    next: i64,
}

fn static_storm(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, STATIC_STORM);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let next = g.ticks() + STATIC_STORM_PERIOD;
    state(g).storms.push(Storm { caster, rank, x, y, pulse: 0, next });
}

fn storm_damage(rank: i64, pulse: i64) -> i64 {
    ((150 + 50 * rank) * pulse).div_euclid(STATIC_STORM_PULSES_PER_SECOND * STATIC_STORM_PULSES)
}

fn step_storm(g: &mut Game, storm: &mut Storm) -> bool {
    if !g.alive(storm.caster) {
        return false;
    }
    let now = g.ticks();
    if now >= storm.next {
        storm.pulse += 1;
        storm.next = now + STATIC_STORM_PERIOD;
        let damage = storm_damage(storm.rank, storm.pulse);
        for unit in g.units_near(storm.x, storm.y, milli(STATIC_STORM_DAMAGE_RADIUS_MILLI)) {
            if !g.alive(unit) || !enemy_of(g, storm.caster, unit) || g.is_structure(unit) || immune(g, unit) {
                continue;
            }
            g.spell_damage(storm.caster, unit, damage, MAGICAL);
            if g.within(unit, storm.x, storm.y, STATIC_STORM_SILENCE_RADIUS_MILLI) {
                g.apply_status(unit, "silence", STATIC_STORM_PERIOD + 2);
            }
        }
    }
    storm.pulse < STATIC_STORM_PULSES
}

fn run_storms(g: &mut Game) {
    let mut storms = std::mem::take(&mut state(g).storms);
    storms.retain_mut(|storm| step_storm(g, storm));
    state(g).storms = storms;
}

const STAMPEDE: &str = "centaur_stampede";
const STAMPEDE_TICKS: i64 = 60;
const STAMPEDE_BOOST_PERCENT: i64 = 1000;
const STAMPEDE_RADIUS_MILLI: i64 = 2_031;
const STAMPEDE_SLOW_TICKS: i64 = 24;
const STAMPEDE_SLOW_MUL: i64 = 39_322;

fn stampede(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, STAMPEDE);
    if rank == 0 {
        return;
    }
    let team = g.team(g.owner(caster));
    let due = g.ticks() + STAMPEDE_TICKS;
    for unit in heroes(g) {
        if !g.alive(unit) || g.team(g.owner(unit)) != team {
            continue;
        }
        if g.counter(unit, "stampede_speed") == 0 {
            g.add_stat(unit, S_SPEED_PCT, STAMPEDE_BOOST_PERCENT);
            g.set_counter(unit, "stampede_speed", STAMPEDE_BOOST_PERCENT);
        }
        g.set_counter(unit, "stampede_due", due);
        g.set_counter(unit, "stampede_source", caster as i64 + 1);
        g.set_counter(unit, "stampede_rank", rank);
        state(g).stampeders.insert(unit);
    }
}

fn run_stampede(g: &mut Game) {
    for unit in ids(&state(g).stampeders) {
        let now = g.ticks();
        if now >= g.counter(unit, "stampede_due") || !g.alive(unit) {
            end_speed_boost(g, unit, "stampede_speed", "stampede_due");
            state(g).stampeders.remove(&unit);
            continue;
        }
        let (x, y) = g.position(unit);
        for enemy in enemies_around(g, unit, x, y, STAMPEDE_RADIUS_MILLI) {
            if g.counter(enemy, "stampede_hit") > now || immune(g, enemy) {
                continue;
            }
            g.set_counter(enemy, "stampede_hit", now + STAMPEDE_TICKS);
            if let Some(source) = alive_source(g, unit, "stampede_source") {
                let damage = g.counter(unit, "stampede_rank") * strength_of(g, source);
                g.spell_damage(source, enemy, damage.min(MAX_HIT), MAGICAL);
            }
            g.apply_slow(enemy, STAMPEDE_SLOW_TICKS, STAMPEDE_SLOW_MUL);
        }
    }
}

const FROSTBITE: &str = "crystal_maiden_frostbite";
const FROSTBITE_HERO_TICKS: [i64; 4] = [24, 32, 40, 48];
const FROSTBITE_TICKS: i64 = 160;
const FROSTBITE_PERIOD: i64 = 8;
const FROSTBITE_DAMAGE: i64 = 50;

fn frostbite(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, FROSTBITE);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 || g.is_hero(target) {
        return;
    }
    let now = g.ticks();
    g.apply_status(target, "root", FROSTBITE_TICKS);
    g.apply_status(target, "disarm", FROSTBITE_TICKS);
    g.set_counter(target, "frost_source", caster as i64 + 1);
    g.set_counter(target, "frost_due", now + FROSTBITE_TICKS);
    g.set_counter(target, "frost_next", now + by_rank(&FROSTBITE_HERO_TICKS, rank) + FROSTBITE_PERIOD);
    state(g).frostbitten.insert(target);
}

fn pulse_frostbite(g: &mut Game) {
    for unit in ids(&state(g).frostbitten) {
        let now = g.ticks();
        if !g.alive(unit) || now >= g.counter(unit, "frost_due") {
            g.set_counter(unit, "frost_due", 0);
            state(g).frostbitten.remove(&unit);
        } else if now >= g.counter(unit, "frost_next") {
            g.set_counter(unit, "frost_next", now + FROSTBITE_PERIOD);
            if let Some(source) = alive_source(g, unit, "frost_source") {
                g.spell_damage(source, unit, FROSTBITE_DAMAGE, MAGICAL);
            }
        }
    }
}

const TRUESHOT: &str = "drow_ranger_trueshot_aura";
const TRUESHOT_PERCENT: [i64; 4] = [20, 26, 32, 38];
const TRUESHOT_MELEE_MILLI: i64 = 1_562;
const TRUESHOT_PERIOD: i64 = 8;

fn trueshot_owners(g: &Game, heroes: &[usize]) -> Vec<(i64, i64)> {
    let mut owners = Vec::new();
    for &hero in heroes {
        if !g.alive(hero) {
            continue;
        }
        let rank = rank_of(g, hero, TRUESHOT);
        if rank > 0 && !held(g, hero, "break") {
            let bonus = (agility_of(g, hero) * by_rank(&TRUESHOT_PERCENT, rank)).div_euclid(100);
            owners.push((g.team(g.owner(hero)), bonus));
        }
    }
    owners
}

fn trueshot_bonus(g: &Game, hero: usize, owners: &[(i64, i64)]) -> i64 {
    if owners.is_empty() || !g.alive(hero) || g.weapon(hero).map_or(0, |weapon| weapon.range) <= milli(TRUESHOT_MELEE_MILLI) {
        return 0;
    }
    let team = g.team(g.owner(hero));
    owners.iter().filter(|owner| owner.0 == team).map(|owner| owner.1).fold(0, i64::max)
}

fn trueshot_scan(g: &mut Game) {
    let heroes = heroes(g);
    let owners = trueshot_owners(g, &heroes);
    for &hero in &heroes {
        let bonus = trueshot_bonus(g, hero, &owners);
        let have = g.counter(hero, "trueshot_damage");
        if bonus != have {
            g.add_stat(hero, S_DAMAGE, bonus - have);
            g.set_counter(hero, "trueshot_damage", bonus);
        }
    }
}

const REALITY_RIFT: &str = "chaos_knight_reality_rift";
const REALITY_RIFT_BONUS: [i64; 4] = [60, 80, 100, 120];
const REALITY_RIFT_TICKS: i64 = 19;
const REALITY_RIFT_BESIDE_MILLI: i64 = 391;

fn reality_rift(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, REALITY_RIFT);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let (cx, cy) = g.position(caster);
    let (tx, ty) = g.position(target);
    let (dx, dy) = (tx - cx, ty - cy);
    let length = ((dx * dx + dy * dy) as f64).sqrt().floor();
    if length == 0.0 {
        return;
    }
    let share = (300 + g.random(501)) as f64 / 1000.0;
    let jump = (length * share).floor() as i64;
    let beside = (jump - milli(REALITY_RIFT_BESIDE_MILLI)).max(0);
    let along = |reach: i64| {
        let step = |delta: i64| (delta as f64 / length * reach as f64).floor() as i64;
        (cx + step(dx), cy + step(dy))
    };
    let (jump_x, jump_y) = along(jump);
    let (beside_x, beside_y) = along(beside);
    g.teleport(caster, jump_x, jump_y);
    g.teleport(target, beside_x, beside_y);
    if g.counter(caster, "rift_bonus") == 0 {
        let bonus = by_rank(&REALITY_RIFT_BONUS, rank);
        g.add_stat(caster, S_DAMAGE, bonus);
        g.set_counter(caster, "rift_bonus", bonus);
    }
    let due = g.ticks() + REALITY_RIFT_TICKS;
    g.set_counter(caster, "rift_due", due);
    state(g).rifting.insert(caster);
}

fn expire_rifts(g: &mut Game) {
    for unit in ids(&state(g).rifting) {
        if g.ticks() >= g.counter(unit, "rift_due") || !g.alive(unit) {
            let bonus = g.counter(unit, "rift_bonus");
            g.add_stat(unit, S_DAMAGE, -bonus);
            g.set_counter(unit, "rift_bonus", 0);
            g.set_counter(unit, "rift_due", 0);
            state(g).rifting.remove(&unit);
        }
    }
}

const THUNDER_STRIKE: &str = "disruptor_thunder_strike";
const THUNDER_STRIKE_RADIUS_MILLI: i64 = 4_141;
const THUNDER_STRIKE_PERIOD: i64 = 32;
const THUNDER_STRIKE_COUNT: i64 = 4;

struct Strikes {
    caster: usize,
    target: usize,
    rank: i64,
    left: i64,
    next: i64,
}

fn strike_around(g: &mut Game, strike: &Strikes) {
    let (x, y) = g.position(strike.target);
    for unit in enemies_around(g, strike.caster, x, y, THUNDER_STRIKE_RADIUS_MILLI) {
        if unit != strike.target && !immune(g, unit) {
            g.spell_damage(strike.caster, unit, 20 * strike.rank + 20, MAGICAL);
        }
    }
}

fn thunder_strike(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, THUNDER_STRIKE).min(4);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let next = g.ticks() + THUNDER_STRIKE_PERIOD;
    let strike = Strikes { caster, target, rank, left: THUNDER_STRIKE_COUNT - 1, next };
    strike_around(g, &strike);
    state(g).strikes.push(strike);
}

fn step_strikes(g: &mut Game, strike: &mut Strikes) -> bool {
    if !g.alive(strike.caster) || !g.alive(strike.target) {
        return false;
    }
    let now = g.ticks();
    if now >= strike.next {
        strike.left -= 1;
        strike.next = now + THUNDER_STRIKE_PERIOD;
        strike_around(g, strike);
    }
    strike.left > 0
}

fn run_strikes(g: &mut Game) {
    let mut strikes = std::mem::take(&mut state(g).strikes);
    strikes.retain_mut(|strike| step_strikes(g, strike));
    state(g).strikes = strikes;
}

const POISON_TOUCH: &str = "dazzle_poison_touch";
const POISON_TOUCH_DAMAGE: [i64; 4] = [14, 20, 26, 36];
const POISON_TOUCH_SECONDS: i64 = 8;

#[derive(Clone, Copy)]
enum PoisonStage {
    Slow(i64),
    Stun,
}

const POISON_TOUCH_STAGES: [[PoisonStage; 2]; 4] = [
    [PoisonStage::Slow(43_909), PoisonStage::Slow(43_909)],
    [PoisonStage::Slow(43_909), PoisonStage::Slow(22_282)],
    [PoisonStage::Slow(22_282), PoisonStage::Slow(0)],
    [PoisonStage::Slow(22_282), PoisonStage::Stun],
];

fn poison_touch(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, POISON_TOUCH).min(POISON_TOUCH_DAMAGE.len() as i64);
    let Some(target) = aimed_enemy(g, caster) else { return };
    if rank == 0 {
        return;
    }
    let next = g.ticks() + TICKS;
    g.set_counter(target, "poison_source", caster as i64 + 1);
    g.set_counter(target, "poison_rank", rank);
    g.set_counter(target, "poison_step", 0);
    g.set_counter(target, "poison_next", next);
    state(g).poisoned.insert(target);
}

fn pulse_poison(g: &mut Game) {
    for unit in ids(&state(g).poisoned) {
        let now = g.ticks();
        let step = g.counter(unit, "poison_step") + 1;
        if !g.alive(unit) || step > POISON_TOUCH_SECONDS {
            g.set_counter(unit, "poison_next", 0);
            state(g).poisoned.remove(&unit);
            continue;
        }
        if now < g.counter(unit, "poison_next") {
            continue;
        }
        g.set_counter(unit, "poison_step", step);
        g.set_counter(unit, "poison_next", now + TICKS);
        let rank = g.counter(unit, "poison_rank");
        let stages = by_rank(&POISON_TOUCH_STAGES, rank);
        match stages.get((step - 1) as usize) {
            Some(PoisonStage::Stun) => {
                g.apply_status(unit, "stun", TICKS);
            }
            Some(&PoisonStage::Slow(keep)) => {
                g.apply_slow(unit, TICKS + 2, keep);
            }
            None => {
                if let Some(source) = alive_source(g, unit, "poison_source") {
                    g.spell_damage(source, unit, by_rank(&POISON_TOUCH_DAMAGE, rank), PHYSICAL);
                }
            }
        }
    }
}

const SHADOW_WAVE: &str = "dazzle_shadow_wave";
const SHADOW_WAVE_UNITS: [i64; 4] = [3, 4, 5, 6];
const SHADOW_WAVE_REACH_MILLI: i64 = 7_813;
const SHADOW_WAVE_SPLASH_MILLI: i64 = 3_281;

fn wounded_ally(g: &Game, caster: usize, from: usize, visited: &BTreeSet<usize>) -> Option<usize> {
    let (x, y) = g.position(from);
    let mut best: Option<(usize, bool, i64)> = None;
    for unit in g.units_near(x, y, milli(SHADOW_WAVE_REACH_MILLI)) {
        if visited.contains(&unit) || !g.alive(unit) || enemy_of(g, caster, unit) || g.is_structure(unit) {
            continue;
        }
        let hp = g.hp(unit);
        if hp >= g.max_hp(unit) {
            continue;
        }
        let hero = g.is_hero(unit);
        let better = best.is_none_or(|(_, best_hero, best_hp)| (hero && !best_hero) || (hero == best_hero && hp < best_hp));
        if better {
            best = Some((unit, hero, hp));
        }
    }
    best.map(|(unit, _, _)| unit)
}

fn shadow_wave(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, SHADOW_WAVE).min(SHADOW_WAVE_UNITS.len() as i64);
    let Some(target) = aimed_unit(g, caster) else { return };
    if rank != 0 {
        bounce_shadow_wave(g, caster, target, rank);
    }
}

fn bounce_shadow_wave(g: &mut Game, caster: usize, target: usize, rank: i64) {
    let amount = 60 + 20 * rank;
    let mut visited = BTreeSet::from([caster, target]);
    let mut current = target;
    for _ in 3..=by_rank(&SHADOW_WAVE_UNITS, rank) {
        let Some(next) = wounded_ally(g, caster, current, &visited) else { return };
        current = next;
        visited.insert(current);
        let healed = g.hp(current) + amount * WHOLE;
        g.set_hp(current, healed);
        let (x, y) = g.position(current);
        for enemy in enemies_around(g, caster, x, y, SHADOW_WAVE_SPLASH_MILLI) {
            g.spell_damage(caster, enemy, amount, PHYSICAL);
        }
    }
}

const EXORCISM_GHOST: &str = "death_prophet_ghost";
const EXORCISM_PERCENT: i64 = 25;

fn is_ghost(g: &Game, unit: usize) -> bool {
    let kind = g.w.type_of.get(unit).and_then(|&kind| usize::try_from(kind).ok());
    kind.and_then(|kind| g.w.cat.units.get(kind)).is_some_and(|row| g.w.cat.name(row.name) == EXORCISM_GHOST)
}

fn exorcism_hit(g: &mut Game, attacker: usize, dealt: i64) {
    if !g.alive(attacker) {
        return;
    }
    if !is_ghost(g, attacker) {
        return;
    }
    let prophet = g.units(Some(g.owner(attacker))).into_iter().find(|&unit| g.is_hero(unit) && g.alive(unit));
    if let Some(prophet) = prophet {
        let healed = g.hp(prophet) + (dealt * EXORCISM_PERCENT).div_euclid(100);
        g.set_hp(prophet, healed);
    }
}

const PHANTASM: &str = "chaos_knight_phantasm";
const PHANTASM_LIFE: i64 = 672;
const PHANTASM_OUT_PERCENT: i64 = 100;
const PHANTASM_IN_PERCENT: i64 = 200;
const PHANTASM_OFFSET_MILLI: i64 = 3_000;

fn phantasm(g: &mut Game, caster: usize) {
    if !scepter(g, caster) || g.random(2) != 0 {
        return;
    }
    let (x, y) = g.position(caster);
    let image = g.spawn_image(caster, x + milli(PHANTASM_OFFSET_MILLI), y, PHANTASM_LIFE, PHANTASM_OUT_PERCENT, PHANTASM_IN_PERCENT);
    if image.is_some() {
        let extra = g.counter(caster, "phantasm_extra") + 1;
        g.set_counter(caster, "phantasm_extra", extra);
    }
}

const WALL_OF_REPLICA: &str = "dark_seer_wall_of_replica";
const WALL_HALF_MILLI: i64 = 7_813;
const WALL_REACH_MILLI: i64 = 265;
const WALL_TICKS: i64 = 720;
const WALL_DAMAGE: i64 = 150;
const WALL_OUT_PERCENT: [i64; 3] = [60, 75, 90];
const WALL_IN_PERCENT: i64 = 300;
const WALL_IMAGE_LIFE: i64 = 480;
const WALL_PERIOD: i64 = 4;

struct Wall {
    caster: usize,
    rank: i64,
    x: i64,
    y: i64,
    along: (f64, f64),
    due: i64,
    hit: BTreeSet<usize>,
}

impl Wall {
    fn touches(&self, x: i64, y: i64) -> bool {
        let (px, py) = ((x - self.x) as f64, (y - self.y) as f64);
        let along = px * self.along.0 + py * self.along.1;
        let across = px * self.along.1 - py * self.along.0;
        along.abs() <= milli(WALL_HALF_MILLI) as f64 && across.abs() <= milli(WALL_REACH_MILLI) as f64
    }
}

fn wall_of_replica(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, WALL_OF_REPLICA);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let (cx, cy) = g.position(caster);
    let (dx, dy) = (x - cx, y - cy);
    let length = ((dx * dx + dy * dy) as f64).sqrt();
    if length == 0.0 {
        return;
    }
    let due = g.ticks() + WALL_TICKS;
    let along = (-dy as f64 / length, dx as f64 / length);
    state(g).walls.push(Wall { caster, rank, x, y, along, due, hit: BTreeSet::new() });
}

fn step_wall(g: &mut Game, wall: &mut Wall) -> bool {
    let now = g.ticks();
    if !g.alive(wall.caster) || now >= wall.due {
        return false;
    }
    if now % WALL_PERIOD != 0 {
        return true;
    }
    for hero in heroes(g) {
        if wall.hit.contains(&hero) || !g.alive(hero) || !enemy_of(g, wall.caster, hero) || immune(g, hero) {
            continue;
        }
        let (x, y) = g.position(hero);
        if !wall.touches(x, y) {
            continue;
        }
        wall.hit.insert(hero);
        g.spell_damage(wall.caster, hero, WALL_DAMAGE, MAGICAL);
        if let Some(image) = g.spawn_image(hero, x, y, WALL_IMAGE_LIFE, by_rank(&WALL_OUT_PERCENT, wall.rank), WALL_IN_PERCENT) {
            g.cmd_set_owner(image, g.owner(wall.caster));
        }
    }
    true
}

fn run_walls(g: &mut Game) {
    let mut walls = std::mem::take(&mut state(g).walls);
    walls.retain_mut(|wall| step_wall(g, wall));
    state(g).walls = walls;
}

const DOOM: &str = "doom_bringer_doom_basic";
const DOOM_TICKS: i64 = 240;

fn doom(g: &mut Game, caster: usize) {
    if let Some(target) = aimed_enemy(g, caster) {
        if scepter(g, caster) {
            g.apply_status(target, "break", DOOM_TICKS);
        }
    }
}

const KINETIC_FIELD: &str = "disruptor_kinetic_field";
const KINETIC_FIELD_SECONDS: [f64; 4] = [2.6, 3.2, 3.8, 4.4];

fn kinetic_field(g: &mut Game, caster: usize) {
    let rank = rank_of(g, caster, KINETIC_FIELD);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    let (cx, cy) = (x.div_euclid(WHOLE), y.div_euclid(WHOLE));
    let seconds = by_rank(&KINETIC_FIELD_SECONDS, rank);
    g.blocker_add(cx - 2, cy - 2, 5, 1, seconds);
    g.blocker_add(cx - 2, cy + 2, 5, 1, seconds);
    g.blocker_add(cx - 2, cy - 1, 1, 3, seconds);
    g.blocker_add(cx + 2, cy - 1, 1, 3, seconds);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    match ability {
        CHAOS_BOLT => chaos_bolt(g, caster),
        TEST_OF_FAITH => test_of_faith(g, caster),
        HAND_OF_GOD => hand_of_god(g, caster),
        SURGE => surge(g, caster),
        ION_SHELL => ion_shell(g, caster),
        GLIMPSE => glimpse(g, caster),
        WEAVE => weave(g, caster),
        PERSUASION => holy_persuasion(g, caster),
        DEVOUR => devour(g, caster),
        STATIC_STORM => static_storm(g, caster),
        STAMPEDE => stampede(g, caster),
        FROSTBITE => frostbite(g, caster),
        REALITY_RIFT => reality_rift(g, caster),
        THUNDER_STRIKE => thunder_strike(g, caster),
        POISON_TOUCH => poison_touch(g, caster),
        SHADOW_WAVE => shadow_wave(g, caster),
        PHANTASM => phantasm(g, caster),
        WALL_OF_REPLICA => wall_of_replica(g, caster),
        DOOM => doom(g, caster),
        KINETIC_FIELD => kinetic_field(g, caster),
        _ => {}
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    if let Ok(attacker) = usize::try_from(hit.attacker) {
        exorcism_hit(g, attacker, i64::from(hit.dealt));
    }
}

pub fn on_tick(g: &mut Game) {
    move_pending(g);
    expire_surges(g);
    pulse_shells(g);
    pulse_weaves(g);
    run_storms(g);
    run_stampede(g);
    pulse_frostbite(g);
    expire_rifts(g);
    run_strikes(g);
    pulse_poison(g);
    run_walls(g);
    let tick = g.ticks();
    if tick % MARKSMANSHIP_PERIOD == 0 {
        marksmanship_scan(g);
    }
    if tick % TRUESHOT_PERIOD == TRUESHOT_PERIOD / 2 {
        trueshot_scan(g);
    }
    if tick % GLIMPSE_PERIOD == 0 {
        sample_positions(g);
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::bots::BotWorld;
    use jayzee_engine::hits::HitRecord;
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

    fn enemy_player(g: &Game) -> u8 {
        (0..16).find(|&player| g.hostile(PLAYER, player)).expect("a hostile player")
    }

    fn place(g: &mut Game, player: u8, kind: &str, cells: i64) -> usize {
        let (x, y) = g.w.base_of(PLAYER).expect("the player has a base");
        g.spawn(player, kind, i64::from(x) + cells * WHOLE, i64::from(y)).expect("the unit spawns")
    }

    fn hero(g: &mut Game, player: u8, kind: &str, cells: i64) -> usize {
        let unit = place(g, player, kind, cells);
        let (x, y) = g.position(unit);
        g.enroll(unit, x, y);
        unit
    }

    fn learn(g: &mut Game, unit: usize, ability: &str) {
        let slot = slot_of(g, unit, ability).expect("the hero has the ability");
        g.set_skill_rank(unit, slot, 1);
        assert_eq!(rank_of(g, unit, ability), 1);
    }

    #[test]
    fn the_longer_chaos_bolt_stuns_the_less_it_hurts() {
        assert_eq!(chaos_bolt_damage(1, 16), 200);
        assert_eq!(chaos_bolt_damage(1, 32), 75);
        assert_eq!(chaos_bolt_damage(4, 48), 213);
    }

    #[test]
    fn hand_of_god_fills_the_life_of_own_creeps_but_not_of_heroes() {
        with_game(|g| {
            let chen = hero(g, PLAYER, "chen", 3);
            let creep = place(g, PLAYER, "sentinel_creep", 4);
            g.set_hp(chen, 10 * WHOLE);
            g.set_hp(creep, 10 * WHOLE);
            on_cast(g, chen, HAND_OF_GOD);
            assert_eq!(g.hp(creep), g.max_hp(creep));
            assert_eq!(g.hp(chen), 10 * WHOLE);
        });
    }

    #[test]
    fn stampede_boosts_every_allied_hero_and_takes_the_boost_back_when_it_ends() {
        with_game(|g| {
            let centaur = hero(g, PLAYER, "centaur", 3);
            learn(g, centaur, STAMPEDE);
            let before = g.stat_value(centaur, S_SPEED_PCT);
            on_cast(g, centaur, STAMPEDE);
            assert_eq!(g.stat_value(centaur, S_SPEED_PCT), before + STAMPEDE_BOOST_PERCENT);
            let now = g.ticks();
            g.set_counter(centaur, "stampede_due", now);
            on_tick(g);
            assert_eq!(g.stat_value(centaur, S_SPEED_PCT), before);
        });
    }

    #[test]
    fn a_ghosts_hit_heals_its_death_prophet_by_a_quarter_of_the_damage() {
        with_game(|g| {
            let prophet = hero(g, PLAYER, "death_prophet", 3);
            let ghost = place(g, PLAYER, EXORCISM_GHOST, 4);
            g.set_hp(prophet, 100 * WHOLE);
            on_hit(g, &HitRecord { attacker: ghost as i32, victim: prophet as u32, dealt: (40 * WHOLE) as i32, attack: true });
            assert_eq!(g.hp(prophet), 110 * WHOLE);
        });
    }

    #[test]
    fn poison_touch_ends_after_its_eighth_second() {
        with_game(|g| {
            let foe = enemy_player(g);
            let victim = hero(g, foe, "sven", 5);
            g.set_counter(victim, "poison_rank", 1);
            state(g).poisoned.insert(victim);
            for second in 1..=POISON_TOUCH_SECONDS {
                g.set_counter(victim, "poison_next", 0);
                on_tick(g);
                assert_eq!(g.counter(victim, "poison_step"), second);
            }
            on_tick(g);
            assert!(state(g).poisoned.is_empty());
        });
    }

    #[test]
    fn shadow_wave_prefers_a_wounded_hero_to_a_weaker_creep() {
        with_game(|g| {
            let dazzle = hero(g, PLAYER, "dazzle", 3);
            let friend = hero(g, PLAYER, "axe", 4);
            let creep = place(g, PLAYER, "sentinel_creep", 5);
            assert!(g.w.set_health(friend, (100 * WHOLE) as i32, (2000 * WHOLE) as i32));
            g.set_hp(creep, WHOLE);
            bounce_shadow_wave(g, dazzle, dazzle, 1);
            assert_eq!(g.hp(friend), 180 * WHOLE);
            assert_eq!(g.hp(creep), WHOLE);
        });
    }

    #[test]
    fn a_wall_touches_what_stands_on_its_line_and_misses_what_stands_beside_it() {
        let wall = Wall { caster: 0, rank: 1, x: 0, y: 0, along: (1.0, 0.0), due: 1, hit: BTreeSet::new() };
        assert!(wall.touches(milli(WALL_HALF_MILLI), 0));
        assert!(!wall.touches(milli(WALL_HALF_MILLI) + 1, 0));
        assert!(!wall.touches(0, milli(WALL_REACH_MILLI) + 1));
    }

    #[test]
    fn the_static_storm_grows_to_its_full_quarter_second_damage_at_the_last_pulse() {
        assert_eq!(storm_damage(1, 1), 2);
        assert_eq!(storm_damage(1, STATIC_STORM_PULSES), 50);
    }
}
