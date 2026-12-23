use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::hits::HitRecord;

use super::game::{milli, Death, Game, PLAYERS, TICKS, WHOLE};

const S_DAMAGE: usize = 0;
const S_ARMOR: usize = 1;
const S_HEALTH: usize = 2;
const S_ATTACK_SPEED: usize = 12;
const S_HEALTH_REGEN: usize = 14;
const S_SPEED_PCT: usize = 19;
pub(super) const S_STRENGTH_BONUS: usize = 22;
const MAGICAL: i64 = 2;
const PURE: i64 = 3;
const MAX_HIT: i64 = 32767;

const PACT_ABILITY: &str = "clinkz_death_pact";
const PACT_DAMAGE_PERMILLE: [i64; 3] = [50, 65, 80];
const PACT_HEALTH_PERMILLE: [i64; 3] = [500, 650, 800];
const PACT_TICKS: i64 = 35 * TICKS;

const STATIC_FIELD_ABILITY: &str = "zuus_static_field";
const STATIC_FIELD_RADIUS: i64 = 19141;
const STATIC_FIELD_PERCENT_BASE: i64 = 3;
const STATIC_FIELD_PERCENT_PER_RANK: i64 = 2;

const AFTERSHOCK_ABILITY: &str = "earthshaker_aftershock";
const AFTERSHOCK_RADIUS: i64 = 4688;
const AFTERSHOCK_DAMAGE: [i64; 4] = [50, 75, 100, 125];
const AFTERSHOCK_STUN_TICKS: [i64; 4] = [10, 14, 19, 24];

const FIERY_ABILITY: &str = "lina_fiery_soul";
const FIERY_MAX_STACKS: i64 = 3;
const FIERY_ATTACK_BASE: i64 = 25;
const FIERY_ATTACK_PER_RANK: i64 = 15;
const FIERY_MOVE_BASE: i64 = 4;
const FIERY_MOVE_PER_RANK: i64 = 1;
const FIERY_TICKS: i64 = 10 * TICKS;

const WARPATH_ABILITY: &str = "bristleback_warpath";
const WARPATH_STACK_TICKS: i64 = 14 * TICKS;
const WARPATH_BASE_STACKS: i64 = 4;
const WARPATH_DAMAGE_BASE: i64 = 15;
const WARPATH_DAMAGE_PER_RANK: i64 = 5;
const WARPATH_MOVE_BASE: i64 = 2;
const WARPATH_MOVE_PER_RANK: i64 = 1;
const WARPATH_ATTACK_SPEED: i64 = 15;
const WARPATH_ATTACK_SPEED_FROM_STACK: [i64; 3] = [3, 1, 1];

const KRAKEN_ABILITY: &str = "tidehunter_kraken_shell";
const KRAKEN_THRESHOLD_BASE: i64 = 650;
const KRAKEN_THRESHOLD_PER_RANK: i64 = 50;
const KRAKEN_RESET_TICKS: i64 = 6 * TICKS;
const KRAKEN_DISPELLED: [&str; 7] = ["slow", "silence", "root", "taunt", "disarm", "mute", "break"];

const REACTIVE_ABILITY: &str = "shredder_reactive_armor";
const REACTIVE_STACKS_PER_RANK: i64 = 5;
const REACTIVE_TICKS: i64 = 16 * TICKS;
const REACTIVE_ARMOR_PER_STACK: i64 = 1;
const REACTIVE_REGEN_PER_STACK: i64 = 100;

const FLESH_ABILITY: &str = "pudge_flesh_heap";
const FLESH_KINDS: [&str; 2] = ["pudge", "sanic"];
const FLESH_RADIUS: i64 = 7422;
const FLESH_REFRESH_TICKS: i64 = TICKS / 2;

const NECRO_ABILITY: &str = "nevermore_necromastery";
const NECRO_KINDS: [&str; 2] = ["nevermore", "cole"];
const NECRO_LIMIT: [i64; 4] = [15, 22, 29, 36];
const NECRO_HERO_SOULS: i64 = 12;
pub(super) const NECRO_DAMAGE_PER_SOUL: i64 = 2;

const CAUSTIC_ABILITY: &str = "sand_king_caustic_finale";
const CAUSTIC_KINDS: [&str; 2] = ["sand_king", "shoop"];
const CAUSTIC_TICKS: i64 = 6 * TICKS;
const CAUSTIC_RADIUS: i64 = 6641;
const CAUSTIC_DAMAGE_BASE: i64 = 50;
const CAUSTIC_DAMAGE_PER_RANK: i64 = 40;
const CAUSTIC_SLOW_TICKS: i64 = 3 * TICKS;
const CAUSTIC_SLOW_MULTIPLIER: i64 = 49152;

const ROT_ABILITY: &str = "pudge_rot";
const ROT_RADIUS: i64 = 4297;
const ROT_PULSE_TICKS: i64 = 4;
const ROT_DAMAGE_PER_RANK_X10: i64 = 75;
const ROT_SLOW_TICKS: i64 = 5;
const ROT_SLOW_MULTIPLIER: i64 = 52429;

const CARAPACE_ABILITY: &str = "nyx_assassin_spiked_carapace";
const CARAPACE_TICKS: i64 = 36;
const CARAPACE_STUN_TICKS_PER_RANK_X10: i64 = 96;

const WARD_PREFIX: &str = "pugna_nether_ward_";
const WARD_HITS_TO_KILL: i64 = 4;
const WARD_RADIUS: i64 = 25000;
const WARD_DAMAGE_PER_MANA_X100: [i64; 4] = [100, 125, 150, 175];

const CATCHER_ABILITY: &str = "shadow_demon_soul_catcher";
const CATCHER_RADIUS: i64 = 7422;
const CATCHER_PERCENT: [i64; 4] = [20, 30, 40, 50];
const CATCHER_TICKS: i64 = 12 * TICKS;

const DECREPIFY_ABILITY: &str = "pugna_decrepify";
const DECREPIFY_PERCENT: [i64; 4] = [30, 40, 50, 60];
const DECREPIFY_ALLY_PERCENT: i64 = 25;
const DECREPIFY_TICKS: i64 = 56;

const MANA_SHIELD_ABILITY: &str = "medusa_mana_shield";
const MANA_SHIELD_ABSORB_PERCENT: f64 = 60.0;
const MANA_SHIELD_PER_MANA_X10: [f64; 4] = [16.0, 19.0, 22.0, 25.0];

const SADIST_ABILITY: &str = "necrolyte_sadist";
const SADIST_KINDS: [&str; 2] = ["necrolyte", "forever"];
const SADIST_PULSES: i64 = 6;
const SADIST_HERO_MULTIPLIER: i64 = 10;
const SADIST_MAX_RANK: i64 = 3;

const LINK_ABILITY: &str = "razor_static_link";
const LINK_TICKS: i64 = 8 * TICKS;
const LINK_HOLD_TICKS: i64 = 18 * TICKS;
const LINK_BREAK_RADIUS: i64 = 10938;
const LINK_PER_RANK_PER_SECOND: i64 = 7;

const MANA_BURN_ABILITY: &str = "nyx_assassin_mana_burn_nyx";
const MANA_BURN_PER_INT_X10: [i64; 4] = [35, 40, 45, 50];

const CURSE_ABILITY: &str = "silencer_curse_of_the_silent";
const CURSE_GLOBAL_ABILITY: &str = "silencer_global_silence";
const CURSE_RADIUS: i64 = 5859;
const CURSE_MANA_PER_RANK: i64 = 8;
const CURSE_DAMAGE_BASE: i64 = 5;
const CURSE_DAMAGE_PER_RANK: i64 = 15;
const CURSE_PULSES: i64 = 6;

const ESSENCE_ABILITY: &str = "obsidian_destroyer_essence_aura";
const ESSENCE_KINDS: [&str; 2] = ["obsidian_destroyer", "gothgirl"];
const ESSENCE_RADIUS: i64 = 21875;
const ESSENCE_CHANCE: i64 = 40;
const ESSENCE_PERCENT: [i64; 4] = [10, 15, 20, 25];

const PURGE_ABILITY: &str = "shadow_demon_demonic_purge";
const PURGE_DELAY: i64 = 32;

const COG_ABILITY: &str = "rattletrap_power_cog";
const COG_PREFIX: &str = "rattletrap_power_cog_";
const COG_HITS_TO_KILL: [i64; 4] = [2, 2, 2, 3];
const COG_AMOUNT: [i64; 4] = [80, 120, 160, 200];
const COG_CONTACT_RADIUS: i64 = 1562;
const COG_REPEAT_TICKS: i64 = 16;
const COG_PULSE_TICKS: i64 = 2;
const COG_SCAN_RADIUS: i64 = 6000;
const COG_SOURCE_TICKS: i64 = 8 * TICKS + 4;

const MEEPO_KINDS: [&str; 2] = ["meepo", "noscope"];
const MEEPO_ABILITY: &str = "meepo_divided_we_stand";
const MEEPO_POOF: &str = "meepo_poof";
const MEEPO_CLONE_LIFE: i64 = 2_000_000;
const MEEPO_CHECK_TICKS: i64 = TICKS;
const MEEPO_POOF_RADIUS: i64 = 6250;
const MEEPO_POOF_BASE: i64 = 60;
const MEEPO_POOF_PER_RANK: i64 = 20;
const MEEPO_CLONES_CAP: i64 = 4;

struct Pact {
    unit: usize,
    due: i64,
    damage: i64,
    health: i64,
}

#[derive(Clone, Copy)]
struct Mark {
    source: usize,
    rank: i64,
    due: i64,
}

struct Feast {
    unit: usize,
    left: i64,
    life: i64,
    mana: i64,
}

struct Link {
    razor: usize,
    target: usize,
    rank: i64,
    elapsed: i64,
    bonus_given: i64,
    hold_until: Option<i64>,
}

struct Curse {
    source: usize,
    unit: usize,
    left: i64,
    mana: i64,
    damage: i64,
}

struct Purge {
    source: usize,
    unit: usize,
    due: i64,
    damage: i64,
}

#[derive(Default)]
pub struct State {
    pacts: Vec<Pact>,
    fiery: BTreeSet<usize>,
    pub(super) warpath: BTreeMap<usize, Vec<i64>>,
    reactive: BTreeMap<usize, Vec<i64>>,
    flesh: BTreeSet<usize>,
    marked: BTreeMap<usize, Mark>,
    rotting: BTreeSet<usize>,
    reflected: BTreeMap<usize, BTreeSet<usize>>,
    sadist: Vec<Feast>,
    links: Vec<Link>,
    cursed: Vec<Curse>,
    purges: Vec<Purge>,
    cog_sources: BTreeMap<usize, i64>,
    clone_owner: BTreeMap<usize, usize>,
    clones_of: BTreeMap<usize, Vec<usize>>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State {
            pacts,
            fiery,
            warpath,
            reactive,
            flesh,
            marked,
            rotting,
            reflected,
            sadist,
            links,
            cursed,
            purges,
            cog_sources,
            clone_owner,
            clones_of,
        } = self;
        for units in [fiery, flesh, rotting] {
            units.remove(&unit);
        }
        warpath.remove(&unit);
        reactive.remove(&unit);
        cog_sources.remove(&unit);
        reflected.remove(&unit);
        clones_of.remove(&unit);
        pacts.retain(|pact| pact.unit != unit);
        marked.retain(|&held, mark| held != unit && mark.source != unit);
        for foes in reflected.values_mut() {
            foes.remove(&unit);
        }
        sadist.retain(|feast| feast.unit != unit);
        links.retain(|link| link.razor != unit && link.target != unit);
        cursed.retain(|curse| curse.source != unit && curse.unit != unit);
        purges.retain(|purge| purge.source != unit && purge.unit != unit);
        clone_owner.retain(|&clone, owner| clone != unit && *owner != unit);
        for clones in clones_of.values_mut() {
            clones.retain(|&clone| clone != unit);
        }
    }
}

pub fn kind_of<'s>(g: &'s Game<'_>, unit: usize) -> &'s str {
    g.w.type_of
        .get(unit)
        .and_then(|&kind| usize::try_from(kind).ok())
        .and_then(|kind| g.w.cat.units.get(kind))
        .map_or("", |def| g.w.cat.name(def.name))
}

pub fn is_kind(g: &Game, unit: usize, names: &[&str]) -> bool {
    names.contains(&kind_of(g, unit))
}

pub fn ranked<T: Copy>(table: &[T], rank: i64) -> Option<T> {
    let last = i64::try_from(table.len()).unwrap_or(i64::MAX);
    if rank <= 0 {
        return None;
    }
    usize::try_from(rank.min(last) - 1).ok().and_then(|at| table.get(at)).copied()
}

pub fn move_stat(g: &mut Game, unit: usize, code: usize, key: &str, value: i64) {
    let change = value - g.counter(unit, key);
    g.add_stat(unit, code, change);
    g.set_counter(unit, key, value);
}

fn numbered_kind(g: &Game, unit: usize, prefix: &str) -> Option<i64> {
    let rank: i64 = kind_of(g, unit).strip_prefix(prefix)?.parse().ok()?;
    (1..=4).contains(&rank).then_some(rank)
}

fn state<'s>(g: &'s mut Game<'_>) -> &'s mut State {
    &mut g.r.m.trigger_spells
}

fn held(g: &Game, unit: usize, status: &str) -> bool {
    g.status_left(unit, status) > 0
}

fn has_scepter(g: &Game, unit: usize) -> bool {
    g.upgrade_bits(unit) % 2 == 1
}

fn share(raw_hp: i64, numerator: i64, denominator: i64) -> i64 {
    (raw_hp * numerator).div_euclid(denominator * WHOLE)
}

fn foes_at(g: &Game, owner: u8, x: i64, y: i64, radius: i64) -> Vec<usize> {
    let mut found = g.units_near(x, y, milli(radius));
    found.retain(|&unit| g.alive(unit) && !g.is_structure(unit) && g.hostile(owner, g.owner(unit)));
    found
}

fn enemies_near(g: &Game, caster: usize, radius: i64) -> Vec<usize> {
    let (x, y) = g.position(caster);
    let mut found = foes_at(g, g.owner(caster), x, y, radius);
    found.retain(|&unit| unit != caster);
    found
}

fn death_pact(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, PACT_ABILITY);
    let (Some(damage_permille), Some(health_permille)) = (ranked(&PACT_DAMAGE_PERMILLE, rank), ranked(&PACT_HEALTH_PERMILLE, rank)) else { return };
    let Some(target) = g.cast_target(caster) else { return };
    if !g.alive(target) || g.is_attributed(target) || g.hp(caster) <= WHOLE / 2 {
        return;
    }
    let life = g.hp(target);
    let pact = Pact {
        unit: caster,
        due: g.ticks() + PACT_TICKS,
        damage: share(life, damage_permille, 1000),
        health: share(life, health_permille, 1000),
    };
    g.add_stat(caster, S_DAMAGE, pact.damage);
    g.add_stat(caster, S_HEALTH, pact.health);
    let damage = g.counter(caster, "pact_damage") + pact.damage;
    g.set_counter(caster, "pact_damage", damage);
    let health = g.counter(caster, "pact_health") + pact.health;
    g.set_counter(caster, "pact_health", health);
    state(g).pacts.push(pact);
    g.spell_damage(caster, target, MAX_HIT, PURE);
}

fn end_pact(g: &mut Game, pact: &Pact) {
    let unit = pact.unit;
    let damage = g.counter(unit, "pact_damage") - pact.damage;
    g.set_counter(unit, "pact_damage", damage);
    let health = g.counter(unit, "pact_health") - pact.health;
    g.set_counter(unit, "pact_health", health);
    let hp = g.hp(unit);
    g.add_stat(unit, S_DAMAGE, -pact.damage);
    g.add_stat(unit, S_HEALTH, -pact.health);
    g.set_hp(unit, hp);
}

fn expire_pacts(g: &mut Game) {
    if state(g).pacts.is_empty() {
        return;
    }
    let now = g.ticks();
    let mut keep = Vec::new();
    for pact in std::mem::take(&mut state(g).pacts) {
        if now >= pact.due || !g.alive(pact.unit) {
            end_pact(g, &pact);
        } else {
            keep.push(pact);
        }
    }
    state(g).pacts = keep;
}

fn static_field(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, STATIC_FIELD_ABILITY);
    if rank == 0 || held(g, caster, "break") {
        return;
    }
    let percent = STATIC_FIELD_PERCENT_BASE + STATIC_FIELD_PERCENT_PER_RANK * rank;
    for unit in enemies_near(g, caster, STATIC_FIELD_RADIUS) {
        if !held(g, unit, "spell_immunity") {
            let amount = share(g.hp(unit), percent, 100);
            g.spell_damage(caster, unit, amount, MAGICAL);
        }
    }
}

fn aftershock(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, AFTERSHOCK_ABILITY);
    let (Some(damage), Some(stun)) = (ranked(&AFTERSHOCK_DAMAGE, rank), ranked(&AFTERSHOCK_STUN_TICKS, rank)) else { return };
    if held(g, caster, "break") {
        return;
    }
    for unit in enemies_near(g, caster, AFTERSHOCK_RADIUS) {
        if !held(g, unit, "spell_immunity") {
            g.spell_damage(caster, unit, damage, MAGICAL);
            g.apply_status(unit, "stun", stun);
        }
    }
}

fn set_fiery(g: &mut Game, unit: usize, stacks: i64, rank: i64) {
    let attack = (FIERY_ATTACK_BASE + FIERY_ATTACK_PER_RANK * rank) * stacks;
    let speed = (FIERY_MOVE_BASE + FIERY_MOVE_PER_RANK * rank) * stacks;
    move_stat(g, unit, S_ATTACK_SPEED, "fiery_attack", attack);
    move_stat(g, unit, S_SPEED_PCT, "fiery_move", speed);
    g.set_counter(unit, "fiery_stacks", stacks);
    g.set_counter(unit, "fiery_rank", rank);
}

fn fiery_soul(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, FIERY_ABILITY);
    if rank == 0 || held(g, caster, "break") {
        return;
    }
    let stacks = g.counter(caster, "fiery_stacks");
    if stacks < FIERY_MAX_STACKS || rank != g.counter(caster, "fiery_rank") {
        set_fiery(g, caster, (stacks + 1).min(FIERY_MAX_STACKS), rank);
    }
    let due = g.ticks() + FIERY_TICKS;
    g.set_counter(caster, "fiery_due", due);
    state(g).fiery.insert(caster);
}

fn expire_fiery(g: &mut Game) {
    let units: Vec<usize> = state(g).fiery.iter().copied().collect();
    for unit in units {
        if g.ticks() >= g.counter(unit, "fiery_due") || !g.alive(unit) {
            set_fiery(g, unit, 0, 0);
            state(g).fiery.remove(&unit);
        }
    }
}

fn stacks_held(dues: &BTreeMap<usize, Vec<i64>>, unit: usize) -> i64 {
    dues.get(&unit).map_or(0, |list| list.len() as i64)
}

fn apply_warpath(g: &mut Game, unit: usize) {
    let rank = g.rank_of(unit, WARPATH_ABILITY);
    let count = stacks_held(&state(g).warpath, unit);
    let stacks = if rank > 0 { count.min(WARPATH_BASE_STACKS + rank) } else { 0 };
    let damage = stacks * (WARPATH_DAMAGE_BASE + WARPATH_DAMAGE_PER_RANK * rank);
    let speed = stacks * (WARPATH_MOVE_BASE + WARPATH_MOVE_PER_RANK * rank);
    let quickened = ranked(&WARPATH_ATTACK_SPEED_FROM_STACK, rank).is_some_and(|from| stacks >= from);
    let attack = if quickened { WARPATH_ATTACK_SPEED } else { 0 };
    move_stat(g, unit, S_DAMAGE, "warpath_damage", damage);
    move_stat(g, unit, S_SPEED_PCT, "warpath_move", speed);
    move_stat(g, unit, S_ATTACK_SPEED, "warpath_attack", attack);
    g.set_counter(unit, "warpath_count", count);
}

fn warpath(g: &mut Game, caster: usize) {
    if g.rank_of(caster, WARPATH_ABILITY) == 0 {
        return;
    }
    let due = g.ticks() + WARPATH_STACK_TICKS;
    state(g).warpath.entry(caster).or_default().push(due);
    apply_warpath(g, caster);
}

fn expire_warpath(g: &mut Game) {
    let now = g.ticks();
    let mut changed = Vec::new();
    for (&unit, dues) in state(g).warpath.iter_mut() {
        let before = dues.len();
        dues.retain(|&due| due > now);
        if dues.len() != before {
            changed.push(unit);
        }
    }
    for unit in changed {
        apply_warpath(g, unit);
        if stacks_held(&state(g).warpath, unit) == 0 {
            state(g).warpath.remove(&unit);
        }
    }
}

fn dispel(g: &mut Game, unit: usize) {
    for status in KRAKEN_DISPELLED {
        g.clear_status(unit, status);
    }
    g.clear_dots(unit);
    g.clear_timed_mods(unit, 0);
}

fn kraken_hit(g: &mut Game, attacker: Option<usize>, victim: usize, dealt: i64) {
    let Some(attacker) = attacker else { return };
    if !g.is_attributed(victim) || g.owner(attacker) >= PLAYERS {
        return;
    }
    let rank = g.rank_of(victim, KRAKEN_ABILITY);
    if rank == 0 || held(g, victim, "break") {
        return;
    }
    let now = g.ticks();
    let lapsed = g.counter(victim, "kraken_at") + KRAKEN_RESET_TICKS < now;
    let earlier = if lapsed { 0 } else { g.counter(victim, "kraken_taken") };
    let mut taken = earlier + dealt;
    if taken > (KRAKEN_THRESHOLD_BASE - KRAKEN_THRESHOLD_PER_RANK * rank) * WHOLE {
        taken = 0;
        dispel(g, victim);
    }
    g.set_counter(victim, "kraken_taken", taken);
    g.set_counter(victim, "kraken_at", now);
}

fn last_will_damage(kind: &str) -> Option<i64> {
    match kind {
        "necronomicon_warrior_1" => Some(550),
        "necronomicon_warrior_2" => Some(675),
        "necronomicon_warrior_3" => Some(800),
        _ => None,
    }
}

fn last_will(g: &mut Game, unit: usize, killer: Option<usize>) {
    let Some(damage) = last_will_damage(kind_of(g, unit)) else { return };
    let Some(killer) = killer else { return };
    if !g.alive(killer) || g.is_structure(killer) || !g.hostile(g.owner(unit), g.owner(killer)) {
        return;
    }
    g.spell_damage(unit, killer, damage, MAGICAL);
}

fn apply_reactive(g: &mut Game, unit: usize) {
    let rank = g.rank_of(unit, REACTIVE_ABILITY);
    let count = stacks_held(&state(g).reactive, unit);
    let stacks = count.min(REACTIVE_STACKS_PER_RANK * rank);
    move_stat(g, unit, S_ARMOR, "reactive_armor", stacks * REACTIVE_ARMOR_PER_STACK);
    move_stat(g, unit, S_HEALTH_REGEN, "reactive_regen", stacks * REACTIVE_REGEN_PER_STACK);
    g.set_counter(unit, "reactive_count", count);
}

fn reactive_hit(g: &mut Game, attacker: Option<usize>, victim: usize) {
    let Some(attacker) = attacker else { return };
    if !g.is_attributed(victim) || g.rank_of(victim, REACTIVE_ABILITY) == 0 || held(g, victim, "break") {
        return;
    }
    if !g.hostile(g.owner(attacker), g.owner(victim)) {
        return;
    }
    let due = g.ticks() + REACTIVE_TICKS;
    state(g).reactive.entry(victim).or_default().push(due);
    apply_reactive(g, victim);
}

fn expire_reactive(g: &mut Game) {
    let now = g.ticks();
    let units: Vec<usize> = state(g).reactive.keys().copied().collect();
    for unit in units {
        let alive = g.alive(unit);
        let Some(dues) = state(g).reactive.get_mut(&unit) else { continue };
        let before = dues.len();
        dues.retain(|&due| due > now && alive);
        let left = dues.len();
        if left != before {
            apply_reactive(g, unit);
            if left == 0 {
                state(g).reactive.remove(&unit);
            }
        }
    }
}

fn apply_flesh(g: &mut Game, unit: usize) {
    let rank = g.rank_of(unit, FLESH_ABILITY);
    let strength = (g.counter(unit, "flesh_deaths") * (1 + rank)).div_euclid(2);
    move_stat(g, unit, S_STRENGTH_BONUS, "flesh_strength", strength);
}

fn flesh_heap_died(g: &mut Game, unit: usize, killer: Option<usize>) {
    if !g.is_hero(unit) {
        return;
    }
    let (x, y) = g.position(unit);
    let owner = g.owner(unit);
    let mut credited = BTreeSet::new();
    for pudge in g.units_near(x, y, milli(FLESH_RADIUS)).into_iter().chain(killer) {
        if credited.contains(&pudge) || !g.alive(pudge) || !is_kind(g, pudge, &FLESH_KINDS) || !g.is_attributed(pudge) {
            continue;
        }
        if !g.hostile(owner, g.owner(pudge)) {
            continue;
        }
        credited.insert(pudge);
        let deaths = g.counter(pudge, "flesh_deaths") + 1;
        g.set_counter(pudge, "flesh_deaths", deaths);
        state(g).flesh.insert(pudge);
        apply_flesh(g, pudge);
    }
}

fn refresh_flesh(g: &mut Game) {
    if g.ticks() % FLESH_REFRESH_TICKS != 0 {
        return;
    }
    let units: Vec<usize> = state(g).flesh.iter().copied().collect();
    for unit in units {
        apply_flesh(g, unit);
    }
}

fn set_souls(g: &mut Game, unit: usize, souls: i64) {
    let change = (souls - g.counter(unit, "souls")) * NECRO_DAMAGE_PER_SOUL;
    g.add_stat(unit, S_DAMAGE, change);
    g.set_counter(unit, "souls", souls);
}

fn necromastery_died(g: &mut Game, unit: usize, killer: Option<usize>) {
    if g.is_hero(unit) && is_kind(g, unit, &NECRO_KINDS) && g.slot_of(unit, NECRO_ABILITY).is_some() {
        let kept = (g.counter(unit, "souls") + 1).div_euclid(2);
        set_souls(g, unit, kept);
    }
    let Some(killer) = killer.filter(|&killer| killer != unit) else { return };
    if !is_kind(g, killer, &NECRO_KINDS) || !g.is_attributed(killer) || !g.hostile(g.owner(killer), g.owner(unit)) {
        return;
    }
    let Some(limit) = ranked(&NECRO_LIMIT, g.rank_of(killer, NECRO_ABILITY)) else { return };
    let gain = if g.is_hero(unit) { NECRO_HERO_SOULS } else { 1 };
    let souls = limit.min(g.counter(killer, "souls") + gain);
    set_souls(g, killer, souls);
}

fn explode_caustic(g: &mut Game, victim: usize, half: bool) {
    let mark = state(g).marked.remove(&victim);
    g.set_counter(victim, "caustic_due", 0);
    let Some(mark) = mark.filter(|mark| g.alive(mark.source)) else { return };
    let full = CAUSTIC_DAMAGE_BASE + CAUSTIC_DAMAGE_PER_RANK * mark.rank;
    let amount = if half { full / 2 } else { full };
    let (x, y) = g.position(victim);
    for unit in foes_at(g, g.owner(mark.source), x, y, CAUSTIC_RADIUS) {
        g.spell_damage(mark.source, unit, amount, MAGICAL);
        g.apply_slow(unit, CAUSTIC_SLOW_TICKS, CAUSTIC_SLOW_MULTIPLIER);
    }
}

fn caustic_hit(g: &mut Game, attacker: Option<usize>, victim: usize) {
    let Some(attacker) = attacker else { return };
    if state(g).marked.contains_key(&victim) || !is_kind(g, attacker, &CAUSTIC_KINDS) || !g.is_attributed(attacker) {
        return;
    }
    if g.is_structure(victim) || !g.hostile(g.owner(attacker), g.owner(victim)) {
        return;
    }
    let rank = g.rank_of(attacker, CAUSTIC_ABILITY);
    if rank == 0 {
        return;
    }
    let due = g.ticks() + CAUSTIC_TICKS;
    state(g).marked.insert(victim, Mark { source: attacker, rank, due });
    g.set_counter(victim, "caustic_due", due);
}

fn expire_caustic(g: &mut Game) {
    let now = g.ticks();
    let due: Vec<usize> = state(g).marked.iter().filter(|(_, mark)| now >= mark.due).map(|(&victim, _)| victim).collect();
    for victim in due {
        explode_caustic(g, victim, true);
    }
}

fn rot(g: &mut Game, caster: usize) {
    if g.counter(caster, "rot_on") == 1 {
        g.set_counter(caster, "rot_on", 0);
        state(g).rotting.remove(&caster);
    } else {
        g.set_counter(caster, "rot_on", 1);
        state(g).rotting.insert(caster);
    }
}

fn rot_pulse(g: &mut Game, unit: usize) {
    let rank = g.rank_of(unit, ROT_ABILITY);
    if rank == 0 {
        g.set_counter(unit, "rot_on", 0);
        state(g).rotting.remove(&unit);
        return;
    }
    let amount = ROT_DAMAGE_PER_RANK_X10 * rank / 10;
    for other in enemies_near(g, unit, ROT_RADIUS) {
        g.spell_damage(unit, other, amount, MAGICAL);
        g.apply_slow(other, ROT_SLOW_TICKS, ROT_SLOW_MULTIPLIER);
    }
    g.spell_damage(unit, unit, amount, MAGICAL);
}

fn tick_rot(g: &mut Game) {
    if g.ticks() % ROT_PULSE_TICKS != 0 {
        return;
    }
    let units: Vec<usize> = state(g).rotting.iter().copied().collect();
    for unit in units {
        if g.alive(unit) {
            rot_pulse(g, unit);
        } else {
            g.set_counter(unit, "rot_on", 0);
            state(g).rotting.remove(&unit);
        }
    }
}

fn carapace(g: &mut Game, caster: usize) {
    let until = g.ticks() + CARAPACE_TICKS;
    g.set_counter(caster, "carapace_until", until);
    state(g).reflected.insert(caster, BTreeSet::new());
}

fn carapace_hit(g: &mut Game, attacker: Option<usize>, victim: usize, dealt: i64) {
    let Some(attacker) = attacker.filter(|&attacker| attacker != victim) else { return };
    if g.counter(victim, "carapace_until") <= g.ticks() || !g.hostile(g.owner(attacker), g.owner(victim)) || !g.alive(attacker) {
        return;
    }
    let first = state(g).reflected.get_mut(&victim).is_some_and(|seen| seen.insert(attacker));
    if !first {
        return;
    }
    let rank = g.rank_of(victim, CARAPACE_ABILITY);
    let restored = g.hp(victim) + dealt;
    g.set_hp(victim, restored);
    g.spell_damage(victim, attacker, dealt / WHOLE, MAGICAL);
    g.apply_status(attacker, "stun", (CARAPACE_STUN_TICKS_PER_RANK_X10 * rank + 9) / 10);
}

fn nether_ward_hit(g: &mut Game, attacker: Option<usize>, victim: usize, dealt: i64) {
    if numbered_kind(g, victim, WARD_PREFIX).is_none() {
        return;
    }
    let hits = g.counter(victim, "ward_hits") + 1;
    g.set_counter(victim, "ward_hits", hits);
    if hits >= WARD_HITS_TO_KILL {
        g.spell_damage(attacker.unwrap_or(victim), victim, MAX_HIT, PURE);
    } else {
        let restored = g.hp(victim) + dealt;
        g.set_hp(victim, restored);
    }
}

fn mana_cost(g: &Game, caster: usize, ability: &str) -> i64 {
    let Some(slot) = g.slot_of(caster, ability) else { return 0 };
    let Some(tree) = g.w.rank_tree(caster, slot) else { return 0 };
    ranked(&tree.energy, g.skill_rank(caster, slot)).map_or(0, i64::from)
}

fn nether_ward_cast(g: &mut Game, caster: usize, ability: &str) {
    if !g.is_attributed(caster) {
        return;
    }
    let cost = mana_cost(g, caster, ability);
    if cost <= 0 {
        return;
    }
    let (x, y) = g.position(caster);
    let owner = g.owner(caster);
    for ward in g.units_near(x, y, milli(WARD_RADIUS)) {
        let Some(per_mana) = numbered_kind(g, ward, WARD_PREFIX).and_then(|rank| ranked(&WARD_DAMAGE_PER_MANA_X100, rank)) else { continue };
        if g.alive(ward) && g.hostile(g.owner(ward), owner) {
            g.spell_damage(ward, caster, cost * per_mana / 100, MAGICAL);
        }
    }
}

fn soul_catcher(g: &mut Game, caster: usize) {
    let Some(percent) = ranked(&CATCHER_PERCENT, g.rank_of(caster, CATCHER_ABILITY)) else { return };
    let (x, y) = g.cast_point(caster);
    let until = g.ticks() + CATCHER_TICKS;
    for unit in foes_at(g, g.owner(caster), x, y, CATCHER_RADIUS) {
        g.set_counter(unit, "amp_all_pct", percent);
        g.set_counter(unit, "amp_all_until", until);
    }
}

fn decrepify(g: &mut Game, caster: usize) {
    let Some(enemy_percent) = ranked(&DECREPIFY_PERCENT, g.rank_of(caster, DECREPIFY_ABILITY)) else { return };
    let Some(target) = g.cast_target(caster).filter(|&target| g.alive(target)) else { return };
    let enemy = g.hostile(g.owner(caster), g.owner(target));
    g.set_counter(target, "amp_spell_pct", if enemy { enemy_percent } else { DECREPIFY_ALLY_PERCENT });
    let until = g.ticks() + DECREPIFY_TICKS;
    g.set_counter(target, "amp_spell_until", until);
}

fn amplify_hit(g: &mut Game, attacker: Option<usize>, victim: usize, dealt: i64, attack: bool) {
    if attacker == Some(victim) {
        return;
    }
    let now = g.ticks();
    let mut percent = 0;
    if g.counter(victim, "amp_all_until") > now {
        percent += g.counter(victim, "amp_all_pct");
    }
    if !attack && g.counter(victim, "amp_spell_until") > now {
        percent += g.counter(victim, "amp_spell_pct");
    }
    let extra = share(dealt, percent, 100);
    if extra >= 1 {
        g.spell_damage(attacker.unwrap_or(victim), victim, extra, PURE);
    }
}

fn mana_shield(g: &mut Game, caster: usize) {
    let on = 1 - g.counter(caster, "mshield_on");
    g.set_counter(caster, "mshield_on", on);
}

fn mana_shield_hit(g: &mut Game, victim: usize, dealt: i64) {
    if g.counter(victim, "mshield_on") != 1 || !g.alive(victim) {
        return;
    }
    let Some(per_mana_x10) = ranked(&MANA_SHIELD_PER_MANA_X10, g.rank_of(victim, MANA_SHIELD_ABILITY)) else {
        g.set_counter(victim, "mshield_on", 0);
        return;
    };
    let whole = WHOLE as f64;
    let absorbed = dealt as f64 * MANA_SHIELD_ABSORB_PERCENT / 100.0;
    let per_mana = per_mana_x10 / 10.0;
    let mana = g.mana(victim);
    let used = mana.min((absorbed / whole / per_mana).ceil() as i64);
    if used <= 0 {
        return;
    }
    g.set_mana(victim, mana - used);
    let healed = absorbed.min(used as f64 * per_mana * whole).floor() as i64;
    let restored = g.hp(victim) + healed;
    g.set_hp(victim, restored);
}

fn sadist_died(g: &mut Game, unit: usize, killer: Option<usize>) {
    let Some(killer) = killer.filter(|&killer| killer != unit) else { return };
    if !is_kind(g, killer, &SADIST_KINDS) || !g.is_attributed(killer) || !g.hostile(g.owner(killer), g.owner(unit)) {
        return;
    }
    let rank = g.rank_of(killer, SADIST_ABILITY).min(SADIST_MAX_RANK);
    if rank == 0 {
        return;
    }
    let scale = if g.is_hero(unit) { SADIST_HERO_MULTIPLIER } else { 1 };
    state(g).sadist.push(Feast { unit: killer, left: SADIST_PULSES, life: rank * scale, mana: 2 * rank * scale });
}

fn tick_sadist(g: &mut Game) {
    if g.ticks() % TICKS != 0 {
        return;
    }
    let mut kept = Vec::new();
    for mut feast in std::mem::take(&mut state(g).sadist) {
        if !g.alive(feast.unit) {
            continue;
        }
        let life = g.hp(feast.unit) + feast.life * WHOLE;
        g.set_hp(feast.unit, life);
        let mana = g.mana(feast.unit) + feast.mana;
        g.set_mana(feast.unit, mana);
        feast.left -= 1;
        if feast.left > 0 {
            kept.push(feast);
        }
    }
    state(g).sadist = kept;
}

fn shift_link(g: &mut Game, unit: usize, key: &str, change: i64) {
    let value = g.counter(unit, key) + change;
    move_stat(g, unit, S_DAMAGE, key, value);
}

fn link_stretched(g: &Game, link: &Link) -> bool {
    let (ax, ay) = g.position(link.razor);
    let (bx, by) = g.position(link.target);
    let reach = milli(LINK_BREAK_RADIUS);
    (ax - bx) * (ax - bx) + (ay - by) * (ay - by) > reach * reach
}

fn static_link(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, LINK_ABILITY);
    let Some(target) = g.cast_target(caster) else { return };
    if rank == 0 || !g.alive(target) || !g.is_attributed(target) {
        return;
    }
    state(g).links.push(Link { razor: caster, target, rank, elapsed: 0, bonus_given: 0, hold_until: None });
}

fn tick_links(g: &mut Game) {
    if state(g).links.is_empty() {
        return;
    }
    let now = g.ticks();
    let mut kept = Vec::new();
    for mut link in std::mem::take(&mut state(g).links) {
        let alive = g.alive(link.razor) && g.alive(link.target);
        if link.hold_until.is_none() {
            if alive && link.elapsed < LINK_TICKS && !link_stretched(g, &link) {
                link.elapsed += 1;
                let bonus = link.rank * LINK_PER_RANK_PER_SECOND * link.elapsed / TICKS;
                let gained = bonus - link.bonus_given;
                shift_link(g, link.razor, "slink_gain", gained);
                shift_link(g, link.target, "slink_loss", -gained);
                link.bonus_given = bonus;
            } else {
                link.hold_until = Some(now + LINK_HOLD_TICKS);
            }
        }
        if link.hold_until.is_some_and(|until| now >= until || !alive) {
            shift_link(g, link.razor, "slink_gain", -link.bonus_given);
            shift_link(g, link.target, "slink_loss", link.bonus_given);
        } else {
            kept.push(link);
        }
    }
    state(g).links = kept;
}

fn mana_burn(g: &mut Game, caster: usize) {
    let Some(per_int_x10) = ranked(&MANA_BURN_PER_INT_X10, g.rank_of(caster, MANA_BURN_ABILITY)) else { return };
    let Some(target) = g.cast_target(caster).filter(|&target| g.alive(target)) else { return };
    let want = (g.counter(caster, "attr_int") * per_int_x10).div_euclid(10);
    let mana = g.mana(target);
    let burned = want.min(mana);
    if burned <= 0 {
        return;
    }
    g.set_mana(target, mana - burned);
    g.spell_damage(caster, target, burned, MAGICAL);
}

fn curse_unit(g: &mut Game, caster: usize, unit: usize, rank: i64, damage: i64) {
    if g.alive(unit) && !g.is_structure(unit) && g.hostile(g.owner(caster), g.owner(unit)) {
        state(g).cursed.push(Curse { source: caster, unit, left: CURSE_PULSES, mana: CURSE_MANA_PER_RANK * rank, damage });
    }
}

fn curse_of_the_silent(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, CURSE_ABILITY);
    if rank == 0 {
        return;
    }
    let (x, y) = g.cast_point(caster);
    for unit in g.units_near(x, y, milli(CURSE_RADIUS)) {
        curse_unit(g, caster, unit, rank, 0);
    }
}

fn global_silence(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, CURSE_ABILITY);
    if rank == 0 || !has_scepter(g, caster) {
        return;
    }
    for unit in 0..g.unit_count() {
        if g.is_attributed(unit) {
            curse_unit(g, caster, unit, rank, CURSE_DAMAGE_BASE + CURSE_DAMAGE_PER_RANK * rank);
        }
    }
}

fn tick_curse(g: &mut Game) {
    if g.ticks() % TICKS != 0 {
        return;
    }
    let mut kept = Vec::new();
    for mut curse in std::mem::take(&mut state(g).cursed) {
        if !g.alive(curse.unit) {
            continue;
        }
        let mana = (g.mana(curse.unit) - curse.mana).max(0);
        g.set_mana(curse.unit, mana);
        if curse.damage > 0 {
            g.spell_damage(curse.source, curse.unit, curse.damage, MAGICAL);
        }
        curse.left -= 1;
        if curse.left > 0 {
            kept.push(curse);
        }
    }
    state(g).cursed = kept;
}

fn essence_aura(g: &mut Game, caster: usize) {
    if !g.is_attributed(caster) {
        return;
    }
    let (x, y) = g.position(caster);
    let owner = g.owner(caster);
    for other in g.units_near(x, y, milli(ESSENCE_RADIUS)) {
        if !g.alive(other) || !g.is_attributed(other) || !is_kind(g, other, &ESSENCE_KINDS) || g.hostile(owner, g.owner(other)) {
            continue;
        }
        let Some(percent) = ranked(&ESSENCE_PERCENT, g.rank_of(other, ESSENCE_ABILITY)) else { continue };
        if g.random(100) < ESSENCE_CHANCE {
            let mana = g.mana(caster) + g.max_mana(caster) * percent / 100;
            g.set_mana(caster, mana);
            return;
        }
    }
}

fn demonic_purge(g: &mut Game, caster: usize) {
    let rank = g.rank_of(caster, PURGE_ABILITY);
    if rank == 0 {
        return;
    }
    let Some(target) = g.cast_target(caster).filter(|&target| g.alive(target)) else { return };
    g.clear_timed_mods(target, 1);
    let due = g.ticks() + PURGE_DELAY;
    state(g).purges.push(Purge { source: caster, unit: target, due, damage: 4 * (25 + 25 * rank) });
}

fn tick_purges(g: &mut Game) {
    if state(g).purges.is_empty() {
        return;
    }
    let now = g.ticks();
    let mut kept = Vec::new();
    for purge in std::mem::take(&mut state(g).purges) {
        if now < purge.due {
            kept.push(purge);
        } else if g.alive(purge.unit) {
            g.spell_damage(purge.source, purge.unit, purge.damage, MAGICAL);
        }
    }
    state(g).purges = kept;
}

fn power_cog_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability == COG_ABILITY {
        let until = g.ticks() + COG_SOURCE_TICKS;
        state(g).cog_sources.insert(caster, until);
    }
}

fn power_cog_hit(g: &mut Game, attacker: Option<usize>, victim: usize) {
    let Some(hits_to_kill) = numbered_kind(g, victim, COG_PREFIX).and_then(|rank| ranked(&COG_HITS_TO_KILL, rank)) else { return };
    let hits = g.counter(victim, "cog_hits") + 1;
    g.set_counter(victim, "cog_hits", hits);
    if hits >= hits_to_kill {
        g.spell_damage(attacker.unwrap_or(victim), victim, MAX_HIT, PURE);
    } else {
        let full = g.max_hp(victim);
        g.set_hp(victim, full);
    }
}

fn shock_cog_contacts(g: &mut Game, source: usize, cog: usize, amount: i64, now: i64) {
    let (x, y) = g.position(cog);
    for enemy in foes_at(g, g.owner(source), x, y, COG_CONTACT_RADIUS) {
        if g.mana(enemy) > 0 && g.counter(enemy, "cog_shock_until") <= now {
            g.set_counter(enemy, "cog_shock_until", now + COG_REPEAT_TICKS);
            let mana = (g.mana(enemy) - amount).max(0);
            g.set_mana(enemy, mana);
            g.spell_damage(source, enemy, amount, MAGICAL);
        }
    }
}

fn tick_cogs(g: &mut Game) {
    let now = g.ticks();
    if now % COG_PULSE_TICKS != 0 || state(g).cog_sources.is_empty() {
        return;
    }
    state(g).cog_sources.retain(|_, until| now <= *until);
    let sources: Vec<usize> = state(g).cog_sources.keys().copied().collect();
    for source in sources {
        let (x, y) = g.position(source);
        for cog in g.units_near(x, y, milli(COG_SCAN_RADIUS)) {
            let Some(amount) = numbered_kind(g, cog, COG_PREFIX).and_then(|rank| ranked(&COG_AMOUNT, rank)) else { continue };
            if g.alive(cog) {
                shock_cog_contacts(g, source, cog, amount, now);
            }
        }
    }
}

fn live_clones(g: &mut Game, owner: usize) -> Vec<usize> {
    let mut live = state(g).clones_of.remove(&owner).unwrap_or_default();
    live.retain(|&clone| g.alive(clone));
    state(g).clones_of.insert(owner, live.clone());
    live
}

fn kill_unit(g: &mut Game, unit: usize) {
    if g.alive(unit) {
        g.spell_damage(unit, unit, MAX_HIT, PURE);
    }
}

fn maintain_clones(g: &mut Game) {
    if g.ticks() % MEEPO_CHECK_TICKS != 0 {
        return;
    }
    for unit in 0..g.unit_count() {
        if !g.is_attributed(unit) || !g.alive(unit) || !is_kind(g, unit, &MEEPO_KINDS) || state(g).clone_owner.contains_key(&unit) {
            continue;
        }
        let rank = g.rank_of(unit, MEEPO_ABILITY);
        let extra = i64::from(rank > 0 && has_scepter(g, unit));
        let want = MEEPO_CLONES_CAP.min(rank + extra);
        if live_clones(g, unit).len() as i64 >= want {
            continue;
        }
        let (x, y) = g.position(unit);
        if let Some(clone) = g.spawn_image(unit, x, y, MEEPO_CLONE_LIFE, 100, 100) {
            state(g).clone_owner.insert(clone, unit);
            state(g).clones_of.entry(unit).or_default().push(clone);
        }
    }
}

fn meepo_died(g: &mut Game, unit: usize) {
    let owner = state(g).clone_owner.remove(&unit);
    if let Some(owner) = owner {
        kill_unit(g, owner);
    }
    let clones = state(g).clones_of.get(&owner.unwrap_or(unit)).cloned().unwrap_or_default();
    for clone in clones {
        kill_unit(g, clone);
    }
}

fn poof_blast(g: &mut Game, caster: usize, x: i64, y: i64, damage: i64) {
    for unit in foes_at(g, g.owner(caster), x, y, MEEPO_POOF_RADIUS) {
        g.spell_damage(caster, unit, damage, MAGICAL);
    }
}

fn poof(g: &mut Game, caster: usize) {
    let owner = state(g).clone_owner.get(&caster).copied().unwrap_or(caster);
    let mut rank = g.rank_of(owner, MEEPO_POOF);
    if rank == 0 {
        rank = g.rank_of(caster, MEEPO_POOF);
    }
    if rank == 0 {
        return;
    }
    let mut bodies = vec![owner];
    bodies.extend(live_clones(g, owner));
    let (tx, ty) = match g.cast_target(caster) {
        Some(target) => g.position(target),
        None => g.cast_point(caster),
    };
    let nearest = bodies
        .into_iter()
        .filter(|&body| body != caster && g.alive(body))
        .min_by_key(|&body| {
            let (x, y) = g.position(body);
            (x - tx) * (x - tx) + (y - ty) * (y - ty)
        });
    let Some(nearest) = nearest else { return };
    let damage = MEEPO_POOF_BASE + MEEPO_POOF_PER_RANK * rank;
    let (from_x, from_y) = g.position(caster);
    let (to_x, to_y) = g.position(nearest);
    poof_blast(g, caster, from_x, from_y, damage);
    g.teleport(caster, to_x, to_y);
    poof_blast(g, caster, to_x, to_y, damage);
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    nether_ward_cast(g, caster, ability);
    essence_aura(g, caster);
    power_cog_cast(g, caster, ability);
    match ability {
        PACT_ABILITY => death_pact(g, caster),
        "zuus_lightning_bolt" | "zuus_arc_lightning" | "zuus_thundergods_wrath" => static_field(g, caster),
        "earthshaker_fissure" | "earthshaker_enchant_totem" | "earthshaker_echo_slam" => aftershock(g, caster),
        "lina_dragon_slave" | "lina_light_strike_array" | "lina_laguna_blade" => fiery_soul(g, caster),
        "bristleback_quill_spray" | "bristleback_viscous_nasal_goo" => warpath(g, caster),
        ROT_ABILITY => rot(g, caster),
        CARAPACE_ABILITY => carapace(g, caster),
        CATCHER_ABILITY => soul_catcher(g, caster),
        DECREPIFY_ABILITY => decrepify(g, caster),
        MANA_SHIELD_ABILITY => mana_shield(g, caster),
        LINK_ABILITY => static_link(g, caster),
        MANA_BURN_ABILITY => mana_burn(g, caster),
        CURSE_ABILITY => curse_of_the_silent(g, caster),
        CURSE_GLOBAL_ABILITY => global_silence(g, caster),
        PURGE_ABILITY => demonic_purge(g, caster),
        MEEPO_POOF => poof(g, caster),
        _ => {}
    }
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let attacker = usize::try_from(hit.attacker).ok();
    let victim = hit.victim as usize;
    let dealt = i64::from(hit.dealt);
    kraken_hit(g, attacker, victim, dealt);
    amplify_hit(g, attacker, victim, dealt, hit.attack);
    reactive_hit(g, attacker, victim);
    caustic_hit(g, attacker, victim);
    carapace_hit(g, attacker, victim, dealt);
    nether_ward_hit(g, attacker, victim, dealt);
    mana_shield_hit(g, victim, dealt);
    power_cog_hit(g, attacker, victim);
}

pub fn on_died(g: &mut Game, d: &Death) {
    let (unit, killer) = (d.victim, d.killer);
    last_will(g, unit, killer);
    flesh_heap_died(g, unit, killer);
    necromastery_died(g, unit, killer);
    if state(g).marked.contains_key(&unit) {
        explode_caustic(g, unit, false);
    }
    sadist_died(g, unit, killer);
    meepo_died(g, unit);
}

pub fn on_tick(g: &mut Game) {
    expire_pacts(g);
    expire_fiery(g);
    expire_warpath(g);
    expire_reactive(g);
    refresh_flesh(g);
    expire_caustic(g);
    tick_rot(g);
    tick_sadist(g);
    tick_links(g);
    tick_curse(g);
    tick_purges(g);
    tick_cogs(g);
    maintain_clones(g);
}

#[cfg(test)]
pub mod rig {
    use jayzee_engine::adapter::load_native;
    use jayzee_engine::hits::HitRecord;
    use jayzee_engine::load::enroll_attributed;
    use jayzee_engine::world::{EngineWorld, ABILITY_SLOTS};

    use crate::games::moba::game::{Death, Game};
    use crate::games::moba::rules::MobaRules;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    pub const TILE: i32 = 65_536;

    pub struct Rig {
        pub w: EngineWorld,
        pub r: MobaRules,
        pub hero: usize,
        pub foe: usize,
    }

    impl Rig {
        pub fn new(hero: &str, foe: &str) -> Rig {
            let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
            let own = w.cat.starts[0];
            let other = w.cat.starts.iter().copied().find(|start| start.team != own.team).expect("a start of the other team");
            let hero = enlist(&mut w, own.player, hero, own.x, own.y);
            let foe = enlist(&mut w, other.player, foe, other.x, other.y);
            assert!(w.set_position(foe, w.pos_x[hero] + TILE, w.pos_y[hero]), "the foe stands beside the hero");
            Rig { w, r: MobaRules::default(), hero, foe }
        }

        pub fn game(&mut self) -> Game<'_> {
            Game { w: &mut self.w, r: &mut self.r }
        }

        pub fn learn(&mut self, unit: usize, ability: &str, rank: u8) {
            let held = (0..ABILITY_SLOTS)
                .find(|&slot| self.w.ability_in_slot(unit, slot).is_some_and(|at| self.w.cat.name(self.w.cat.abilities[at].name) == ability));
            let slot = held.unwrap_or_else(|| {
                let free = (0..ABILITY_SLOTS).find(|&slot| self.w.ability_in_slot(unit, slot).is_none()).expect("a free ability slot");
                assert!(self.w.give_ability(unit, free, ability), "{ability} is in the catalogue");
                free
            });
            assert_eq!(self.w.set_skill_rank(unit, slot, rank), Some(rank), "{ability} reaches the rank");
        }

        pub fn second_foe(&mut self, kind: &str) -> usize {
            let player = self.w.player[self.foe];
            let start = self.w.cat.starts.iter().copied().find(|start| start.player == player).expect("the foe's start");
            let unit = self.spawn(player, kind, start.x, start.y);
            assert!(self.w.set_position(unit, self.w.pos_x[self.hero] - TILE, self.w.pos_y[self.hero]), "the second foe stands beside the hero");
            unit
        }

        pub fn spawn(&mut self, player: u8, kind: &str, x: i32, y: i32) -> usize {
            let at = self.w.cat.unit_index(kind).expect("a known kind") as u32;
            self.w.spawn_for(player, at, x, y).expect("the unit spawns")
        }

        pub fn toughen(&mut self, unit: usize) {
            assert!(self.w.set_health(unit, 2000 * TILE, 2000 * TILE), "the unit is alive");
        }

        pub fn hit(&self, attacker: usize, victim: usize, points: i32, attack: bool) -> HitRecord {
            HitRecord { attacker: attacker as i32, victim: victim as u32, dealt: points * TILE, attack }
        }

        pub fn death(&self, victim: usize, killer: usize) -> Death {
            Death {
                victim,
                victim_player: self.w.player[victim],
                killer: Some(killer),
                killer_player: Some(self.w.player[killer]),
                bounty: 0,
                killer_attributed: self.w.is_attributed(killer),
            }
        }
    }

    fn enlist(w: &mut EngineWorld, player: u8, kind: &str, x: i32, y: i32) -> usize {
        let at = w.cat.unit_index(kind).expect("a known hero") as u32;
        let unit = w.spawn_for(player, at, x, y).expect("the hero spawns");
        enroll_attributed(w, unit, x, y);
        unit
    }
}

#[cfg(test)]
mod tests {
    use jayzee_engine::status::{stat, status_left, SLOW, STUN};

    use super::rig::{Rig, TILE};
    use super::*;

    #[test]
    fn an_earthshaker_cast_stuns_and_hurts_the_enemy_beside_it() {
        let mut rig = Rig::new("earthshaker", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "earthshaker_aftershock", 1);
        rig.toughen(foe);
        let before = rig.w.hp[foe];
        on_cast(&mut rig.game(), hero, "earthshaker_fissure");
        assert!(rig.w.hp[foe] < before, "the stomp deals damage");
        assert_eq!(status_left(&rig.w, foe, STUN), 10, "rank one stuns for ten ticks");
    }

    #[test]
    fn static_field_takes_five_percent_of_the_enemy_life_at_rank_one() {
        let mut rig = Rig::new("zuus", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "zuus_static_field", 1);
        rig.toughen(foe);
        rig.w.magic_keep[foe] = 100;
        on_cast(&mut rig.game(), hero, "zuus_arc_lightning");
        assert_eq!(rig.w.hp[foe], 1900 * TILE);
    }

    #[test]
    fn fiery_soul_stacks_three_times_and_ends_after_ten_seconds() {
        let mut rig = Rig::new("lina", "axe");
        let hero = rig.hero;
        rig.learn(hero, "lina_fiery_soul", 1);
        let base = stat(&rig.w, hero, S_ATTACK_SPEED);
        for _ in 0..4 {
            on_cast(&mut rig.game(), hero, "lina_dragon_slave");
        }
        assert_eq!(stat(&rig.w, hero, S_ATTACK_SPEED) - base, 120, "three stacks of forty");
        rig.w.ticks += FIERY_TICKS as u32;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_ATTACK_SPEED), base, "the stacks are gone");
    }

    #[test]
    fn warpath_stacks_add_damage_and_lapse_one_by_one() {
        let mut rig = Rig::new("bristleback", "axe");
        let hero = rig.hero;
        rig.learn(hero, "bristleback_warpath", 1);
        let base = stat(&rig.w, hero, S_DAMAGE);
        on_cast(&mut rig.game(), hero, "bristleback_quill_spray");
        rig.w.ticks += 16;
        on_cast(&mut rig.game(), hero, "bristleback_quill_spray");
        assert_eq!(stat(&rig.w, hero, S_DAMAGE) - base, 40);
        rig.w.ticks += WARPATH_STACK_TICKS as u32 - 16;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_DAMAGE) - base, 20, "only the older stack lapsed");
    }

    #[test]
    fn kraken_shell_dispels_once_the_damage_taken_passes_six_hundred() {
        let mut rig = Rig::new("tidehunter", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "tidehunter_kraken_shell", 1);
        rig.game().apply_slow(hero, 100, WHOLE / 2);
        let light = rig.hit(foe, hero, 600, true);
        on_hit(&mut rig.game(), &light);
        assert_eq!(status_left(&rig.w, hero, SLOW), 100, "six hundred is not past the threshold");
        let last = rig.hit(foe, hero, 1, true);
        on_hit(&mut rig.game(), &last);
        assert_eq!(status_left(&rig.w, hero, SLOW), 0, "the slow is dispelled");
    }

    #[test]
    fn reactive_armor_adds_one_armor_per_hit_up_to_five_at_rank_one() {
        let mut rig = Rig::new("shredder", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "shredder_reactive_armor", 1);
        let base = stat(&rig.w, hero, S_ARMOR);
        let hit = rig.hit(foe, hero, 1, true);
        for _ in 0..7 {
            on_hit(&mut rig.game(), &hit);
        }
        assert_eq!(stat(&rig.w, hero, S_ARMOR) - base, 5);
    }

    #[test]
    fn a_hero_kill_gives_twelve_souls_and_two_damage_for_each() {
        let mut rig = Rig::new("nevermore", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "nevermore_necromastery", 1);
        let base = stat(&rig.w, hero, S_DAMAGE);
        let death = rig.death(foe, hero);
        on_died(&mut rig.game(), &death);
        assert_eq!(stat(&rig.w, hero, S_DAMAGE) - base, 24);
        on_died(&mut rig.game(), &death);
        assert_eq!(rig.w.counter(hero, "souls"), 15, "rank one holds fifteen souls");
    }

    #[test]
    fn a_caustic_mark_bursts_for_half_after_six_seconds() {
        let mut rig = Rig::new("sand_king", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "sand_king_caustic_finale", 1);
        rig.toughen(foe);
        rig.w.magic_keep[foe] = 100;
        let hit = rig.hit(hero, foe, 10, true);
        on_hit(&mut rig.game(), &hit);
        rig.w.ticks += CAUSTIC_TICKS as u32;
        on_tick(&mut rig.game());
        assert_eq!(rig.w.hp[foe], (2000 - 45) * TILE);
        assert_eq!(status_left(&rig.w, foe, SLOW), CAUSTIC_SLOW_TICKS as i32);
    }

    #[test]
    fn a_nether_ward_survives_three_hits_and_dies_on_the_fourth() {
        let mut rig = Rig::new("pugna", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        let (x, y) = (rig.w.pos_x[hero], rig.w.pos_y[hero]);
        let ward = rig.spawn(rig.w.player[hero], "pugna_nether_ward_1", x, y);
        let hit = rig.hit(foe, ward, 1, true);
        for _ in 0..3 {
            on_hit(&mut rig.game(), &hit);
        }
        assert_ne!(rig.w.alive[ward], 0, "three hits leave the ward standing");
        on_hit(&mut rig.game(), &hit);
        assert_eq!(rig.w.alive[ward], 0, "the fourth hit kills it");
    }

    #[test]
    fn carapace_returns_the_first_hit_of_each_enemy_and_stuns_it() {
        let mut rig = Rig::new("nyx_assassin", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "nyx_assassin_spiked_carapace", 1);
        rig.toughen(foe);
        on_cast(&mut rig.game(), hero, "nyx_assassin_spiked_carapace");
        let before = rig.w.hp[foe];
        let hit = rig.hit(foe, hero, 50, true);
        on_hit(&mut rig.game(), &hit);
        let returned = rig.w.hp[foe];
        assert!(returned < before, "the hit comes back");
        assert_eq!(status_left(&rig.w, foe, STUN), 10);
        on_hit(&mut rig.game(), &hit);
        assert_eq!(rig.w.hp[foe], returned, "a second hit of the same enemy is not returned");
    }

    #[test]
    fn mana_shield_pays_sixty_percent_of_a_hit_from_mana() {
        let mut rig = Rig::new("medusa", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "medusa_mana_shield", 1);
        on_cast(&mut rig.game(), hero, "medusa_mana_shield");
        rig.w.attributed.mana_max[hero] = 50;
        rig.w.energy[hero] = 50;
        rig.w.hp[hero] = 100 * TILE;
        let hit = rig.hit(foe, hero, 10, true);
        on_hit(&mut rig.game(), &hit);
        assert_eq!(rig.w.energy[hero], 46, "six points cost four mana at 1.6 each");
        assert_eq!(rig.w.hp[hero], 106 * TILE);
    }

    #[test]
    fn a_static_link_moves_damage_and_gives_it_back_after_the_hold() {
        let mut rig = Rig::new("razor", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        let (own, theirs) = (stat(&rig.w, hero, S_DAMAGE), stat(&rig.w, foe, S_DAMAGE));
        rig.r.m.trigger_spells.links.push(Link { razor: hero, target: foe, rank: 1, elapsed: 0, bonus_given: 0, hold_until: None });
        for _ in 0..LINK_TICKS {
            on_tick(&mut rig.game());
        }
        assert_eq!(stat(&rig.w, hero, S_DAMAGE) - own, 56, "eight seconds of seven a second");
        assert_eq!(theirs - stat(&rig.w, foe, S_DAMAGE), 56);
        on_tick(&mut rig.game());
        rig.w.ticks += LINK_HOLD_TICKS as u32;
        on_tick(&mut rig.game());
        assert_eq!(stat(&rig.w, hero, S_DAMAGE), own);
        assert_eq!(stat(&rig.w, foe, S_DAMAGE), theirs);
    }

    #[test]
    fn a_ranked_meepo_keeps_one_clone_and_dies_with_it() {
        let mut rig = Rig::new("meepo", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        rig.learn(hero, "meepo_divided_we_stand", 1);
        rig.w.ticks = 16;
        on_tick(&mut rig.game());
        on_tick(&mut rig.game());
        let clones = rig.r.m.trigger_spells.clones_of[&hero].clone();
        assert_eq!(clones.len(), 1, "rank one keeps one clone");
        let death = rig.death(clones[0], foe);
        rig.w.alive[clones[0]] = 0;
        on_died(&mut rig.game(), &death);
        assert_eq!(rig.w.alive[hero], 0, "the hero falls with its clone");
    }

    #[test]
    fn units_without_these_spells_leave_the_world_untouched() {
        let mut rig = Rig::new("axe", "axe");
        let (hero, foe) = (rig.hero, rig.foe);
        let before = rig.w.state_hash();
        let hit = rig.hit(foe, hero, 5, true);
        on_hit(&mut rig.game(), &hit);
        on_tick(&mut rig.game());
        assert_eq!(rig.w.state_hash(), before);
    }
}
