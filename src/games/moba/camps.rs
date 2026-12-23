use std::collections::BTreeMap;

use super::bounty::{self, Credit};
use super::camp_data::CAMPS;
use super::courier::next_ground_id;
use super::game::{milli, Death, Game, GroundRow, PLAYERS, TICKS, WHOLE};
use super::{announce, bottle, heroes, item_forms, modes, runes};

const WAR3_UNIT: i64 = WHOLE / 64;
const OFFSET_MIN: i64 = 25;
const OFFSET_MAX: i64 = 60;
const OFFSET_SPAN: i64 = 2 * OFFSET_MAX + 1;
const POINT_TRIES: usize = 16;
const STACK_EXEMPT: [&str; 2] = ["observer_ward", "sentry_ward"];
const ORDER_MOVE: u8 = 0;
const FIRST_SEED: i64 = 2654435761;
const SEED_FACTOR: i64 = 6364136223846793005;
const SEED_STEP: i64 = 1442695040888963407;
const S_HEALTH: usize = 2;
const S_ARMOR_X100: usize = 26;
const NEUTRAL_SLOT: usize = 9;
const GREED: &str = "alchemist_goblin_s_greed";
const GREED_FACTOR: [i64; 4] = [1, 2, 2, 3];
const ROSHAN: &str = "roshan";
const BOUNTY_RUNE: &str = "bounty_rune";
const AEGIS: &str = "aegis";
const CHEESE: &str = "cheese";
const ROSHAN_KILLS: &str = "roshan_kills";

#[derive(Clone, Copy)]
struct Config {
    respawn_s: i64,
    rune_period_s: i64,
    rune_first_gold: i64,
    rune_gold_base: i64,
    rune_gold_per_min: i64,
    rune_xp_base: i64,
    rune_xp_per_min: i64,
    roshan_min_s: i64,
    roshan_spread_s: i64,
    roshan_growth_s: i64,
    roshan_hp_per_growth: i64,
    roshan_armour_x100_per_growth: i64,
    roshan_armour_growth_cap: i64,
    roshan_team_gold: i64,
    roshan_cheese_from_kill: i64,
    roshan_leash_check_s: i64,
    aegis_warn_s: i64,
    aegis_expire_s: i64,
    box_cx: i64,
    box_cy: i64,
    box_hx: i64,
    box_hy: i64,
    leash: i64,
    pickup: i64,
}

struct Camp {
    def: usize,
    cx: i64,
    cy: i64,
    x1: i64,
    y1: i64,
    x2: i64,
    y2: i64,
    reach: i64,
    stagger: i64,
    next_pass: i64,
    last: i64,
    slots: Vec<usize>,
    members: Option<usize>,
    dead: Vec<usize>,
    next_member: usize,
}

#[derive(Clone, Copy)]
struct Boss {
    due: Option<i64>,
    leash_outside: bool,
    next_leash_check: i64,
}

#[derive(Clone, Copy)]
struct Reg {
    hx: i64,
    hy: i64,
    boss: Option<Boss>,
}

#[derive(Clone, Copy)]
struct Spot {
    x: i64,
    y: i64,
    first: bool,
    power: Option<i64>,
    ground: Option<u32>,
    taken: bool,
}

struct AegisLife {
    warn: Option<i64>,
    expire: i64,
    holder: Option<usize>,
}

#[derive(Default)]
pub struct State {
    cfg: Option<Config>,
    camps: Vec<Camp>,
    reg: BTreeMap<usize, Reg>,
    spots: Vec<Spot>,
    rune_at: BTreeMap<u32, usize>,
    last_round: i64,
    power_kind: Option<i64>,
    aegis_life: Option<AegisLife>,
    seed: Option<i64>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { cfg: _, camps, reg, spots: _, rune_at: _, last_round: _, power_kind: _, aegis_life: _, seed: _ } = self;
        reg.remove(&unit);
        for camp in camps {
            camp.slots.retain(|&slot| slot != unit);
            camp.dead.retain(|&dead| dead != unit);
        }
    }
}

fn read_config(g: &Game) -> Config {
    Config {
        respawn_s: g.rule("camp_respawn_s"),
        rune_period_s: g.rule("rune_period_s"),
        rune_first_gold: g.rule("rune_first_gold"),
        rune_gold_base: g.rule("rune_gold_base"),
        rune_gold_per_min: g.rule("rune_gold_per_min"),
        rune_xp_base: g.rule("rune_xp_base"),
        rune_xp_per_min: g.rule("rune_xp_per_min"),
        roshan_min_s: g.rule("roshan_respawn_min_s"),
        roshan_spread_s: g.rule("roshan_respawn_spread_s"),
        roshan_growth_s: g.rule("roshan_growth_s"),
        roshan_hp_per_growth: g.rule("roshan_hp_per_growth"),
        roshan_armour_x100_per_growth: g.rule("roshan_armour_x100_per_growth"),
        roshan_armour_growth_cap: g.rule("roshan_armour_growth_cap"),
        roshan_team_gold: g.rule("roshan_team_gold"),
        roshan_cheese_from_kill: g.rule("roshan_cheese_from_kill"),
        roshan_leash_check_s: g.rule("roshan_leash_check_s"),
        aegis_warn_s: g.rule("aegis_warn_s"),
        aegis_expire_s: g.rule("aegis_expire_s"),
        box_cx: milli(g.rule("roshan_leash_cx_milli")),
        box_cy: milli(g.rule("roshan_leash_cy_milli")),
        box_hx: milli(g.rule("roshan_leash_hx_milli")),
        box_hy: milli(g.rule("roshan_leash_hy_milli")),
        leash: milli(g.rule("camp_leash_milli")),
        pickup: milli(g.rule("rune_pickup_milli")),
    }
}

fn next_mark(now: i64, interval_s: i64) -> i64 {
    let interval = (interval_s * TICKS).max(1);
    (now / interval + 1) * interval
}

fn roll(seed: &mut i64, span: i64) -> i64 {
    *seed = seed.wrapping_mul(SEED_FACTOR).wrapping_add(SEED_STEP);
    ((*seed as u64) >> 33) as i64 % (span + 1)
}

fn roll_kept(g: &mut Game, span: i64) -> i64 {
    roll(g.r.m.camps.seed.get_or_insert(FIRST_SEED), span)
}

fn load_camps(g: &mut Game, now: i64) {
    let first_spawn = g.rule("camp_first_spawn_s") * TICKS;
    for (index, def) in CAMPS.iter().enumerate() {
        let (width, height) = (def.check[2] - def.check[0], def.check[3] - def.check[1]);
        g.r.m.camps.camps.push(Camp {
            def: index,
            x1: milli(def.check[0]),
            y1: milli(def.check[1]),
            x2: milli(def.check[2]),
            y2: milli(def.check[3]),
            cx: milli(def.centre[0]),
            cy: milli(def.centre[1]),
            reach: milli((width + height) / 2 + 1),
            stagger: index as i64,
            next_pass: now + first_spawn + index as i64,
            last: 0,
            slots: Vec::new(),
            members: None,
            dead: Vec::new(),
            next_member: 0,
        });
    }
}

fn camp_of(g: &Game, x: i64, y: i64) -> Option<usize> {
    g.r.m
        .camps
        .camps
        .iter()
        .enumerate()
        .min_by_key(|(_, camp)| {
            let (dx, dy) = (x - camp.cx, y - camp.cy);
            dx * dx + dy * dy
        })
        .map(|(at, _)| at)
}

fn place_rune(g: &mut Game, at: usize) {
    let spot = g.r.m.camps.spots[at];
    let ground = next_ground_id(g);
    g.cmd_drop_ground(bottle::rune_kind(spot.power), 1, spot.x, spot.y);
    let held = &mut g.r.m.camps.spots[at];
    held.ground = Some(ground);
    held.taken = false;
    g.r.m.camps.rune_at.insert(ground, at);
}

fn withdraw_rune(g: &mut Game, at: usize) {
    if let Some(ground) = g.r.m.camps.spots[at].ground.take() {
        g.cmd_remove_ground(ground);
    }
}

fn claim_rune(g: &mut Game, at: usize) {
    withdraw_rune(g, at);
    g.r.m.camps.spots[at].taken = true;
}

fn retire(g: &mut Game, unit: usize) {
    g.cmd_remove(unit);
    g.cmd_set_respawn(unit, None);
}

fn setup(g: &mut Game, now: i64) -> Config {
    let cfg = read_config(g);
    g.r.m.camps.cfg = Some(cfg);
    load_camps(g, now);
    g.r.m.camps.last_round = now / (cfg.rune_period_s * TICKS).max(1);
    for unit in 0..g.unit_count() {
        if !g.alive(unit) || !g.is_spawn_group_unit(unit) {
            continue;
        }
        let (x, y) = g.position(unit);
        let kind = g.unit_kind(unit);
        if kind == BOUNTY_RUNE {
            g.r.m.camps.spots.push(Spot { x, y, first: true, power: None, ground: None, taken: false });
            retire(g, unit);
        } else if kind == ROSHAN {
            let boss = Boss { due: None, leash_outside: true, next_leash_check: now + cfg.roshan_leash_check_s * TICKS };
            g.r.m.camps.reg.insert(unit, Reg { hx: x, hy: y, boss: Some(boss) });
        } else {
            if let Some(camp) = camp_of(g, x, y) {
                g.r.m.camps.camps[camp].slots.push(unit);
            }
            retire(g, unit);
            g.r.m.camps.reg.insert(unit, Reg { hx: x, hy: y, boss: None });
        }
    }
    for at in 0..g.r.m.camps.spots.len() {
        place_rune(g, at);
    }
    cfg
}

fn camp_blocked(g: &Game, at: usize) -> bool {
    let camp = &g.r.m.camps.camps[at];
    g.units_near(camp.cx, camp.cy, camp.reach).into_iter().any(|unit| {
        let blocks = g.r.m.camps.reg.get(&unit).map_or(true, |reg| reg.boss.is_none());
        let (x, y) = g.position(unit);
        blocks
            && g.alive(unit)
            && x >= camp.x1
            && x <= camp.x2
            && y >= camp.y1
            && y <= camp.y2
            && !STACK_EXEMPT.contains(&g.unit_kind(unit).as_str())
    })
}

fn roll_option(g: &mut Game, at: usize) -> usize {
    let (def, last) = (g.r.m.camps.camps[at].def, g.r.m.camps.camps[at].last);
    let choices = CAMPS[def].options.len() as i64;
    let mut chosen = g.random(choices) + 1;
    while chosen == last {
        chosen = g.random(choices) + 1;
    }
    g.r.m.camps.camps[at].last = chosen;
    (chosen - 1) as usize
}

fn member_point(g: &mut Game, at: usize) -> (i64, i64) {
    let (cx, cy) = (g.r.m.camps.camps[at].cx, g.r.m.camps.camps[at].cy);
    for _ in 0..POINT_TRIES {
        let dx = g.random(OFFSET_SPAN) - OFFSET_MAX;
        let dy = g.random(OFFSET_SPAN) - OFFSET_MAX;
        let squared = dx * dx + dy * dy;
        if (OFFSET_MIN * OFFSET_MIN..=OFFSET_MAX * OFFSET_MAX).contains(&squared) {
            let (x, y) = (cx + dx * WAR3_UNIT, cy + dy * WAR3_UNIT);
            if g.walkable(x, y) {
                return (x, y);
            }
        }
    }
    (cx, cy)
}

fn camp_fill(g: &mut Game, at: usize) {
    let def = &CAMPS[g.r.m.camps.camps[at].def];
    let Some(kinds) = g.r.m.camps.camps[at].members.and_then(|group| def.options.get(group)) else { return };
    while g.r.m.camps.camps[at].next_member < kinds.len() {
        let next = g.r.m.camps.camps[at].next_member;
        let kind = kinds[next];
        let dead = g.r.m.camps.camps[at].dead.get(next).copied();
        let (x, y) = member_point(g, at);
        let unit = match dead {
            Some(unit) => {
                g.cmd_set_home(unit, x, y);
                g.cmd_respawn_as(unit, kind, Some(def.facing));
                g.cmd_set_respawn(unit, Some(0));
                unit
            }
            None => {
                let Some(unit) = g.spawn_neutral(kind, x, y, Some(def.facing)) else { return };
                let _ = g.join_spawn_group(unit);
                if !g.is_spawn_group_unit(unit) {
                    return;
                }
                g.r.m.camps.camps[at].slots.push(unit);
                unit
            }
        };
        g.r.m.camps.reg.insert(unit, Reg { hx: x, hy: y, boss: None });
        g.r.m.camps.camps[at].next_member = next + 1;
    }
    for unit in std::mem::take(&mut g.r.m.camps.camps[at].dead).into_iter().skip(kinds.len()) {
        g.cmd_set_respawn(unit, None);
    }
    let camp = &mut g.r.m.camps.camps[at];
    camp.members = None;
    camp.next_member = 0;
}

fn camp_pass(g: &mut Game, at: usize, now: i64, respawn_s: i64) {
    g.r.m.camps.camps[at].next_pass = next_mark(now, respawn_s) + g.r.m.camps.camps[at].stagger;
    if camp_blocked(g, at) {
        return;
    }
    let dead: Vec<usize> = g.r.m.camps.camps[at].slots.iter().copied().filter(|&unit| !g.alive(unit)).collect();
    let group = roll_option(g, at);
    let camp = &mut g.r.m.camps.camps[at];
    camp.members = Some(group);
    camp.dead = dead;
    camp.next_member = 0;
    camp_fill(g, at);
}

fn leash_home(g: &mut Game, unit: usize, reg: &Reg, leash: i64) {
    let (x, y) = g.position(unit);
    let (dx, dy) = (x - reg.hx, y - reg.hy);
    if dx * dx + dy * dy > leash * leash {
        g.issue_order(unit, ORDER_MOVE, reg.hx, reg.hy);
    }
}

fn rune_reward(cfg: &Config, first: bool, minute: i64) -> (i64, i64) {
    if first {
        return (cfg.rune_first_gold, 0);
    }
    (cfg.rune_gold_base + cfg.rune_gold_per_min * minute, cfg.rune_xp_base + cfg.rune_xp_per_min * minute)
}

fn greed_factor(g: &Game, hero: usize) -> i64 {
    let Some(row) = g.unit_abilities(hero).into_iter().find(|row| row.name == GREED) else { return 1 };
    let rank = g.skill_rank(hero, row.slot).clamp(1, GREED_FACTOR.len() as i64);
    GREED_FACTOR[rank as usize - 1]
}

pub fn use_rune(g: &mut Game, taker: usize, power: Option<i64>, first: bool, now: i64) {
    if let Some(kind) = power {
        runes::apply(g, taker, kind, now);
        return;
    }
    let cfg = g.r.m.camps.cfg.unwrap_or_else(|| read_config(g));
    let (gold, xp) = rune_reward(&cfg, first, now / (60 * TICKS));
    let credit = Credit { player: g.owner(taker), gold: gold * greed_factor(g, taker), reliable: 0, at: Some(taker), text: true };
    bounty::credit(g, &credit);
    if xp > 0 {
        g.cmd_add_xp(taker, xp);
    }
}

fn take_rune(g: &mut Game, drop: &GroundRow, at: usize, now: i64, pickup: i64) {
    let taker = g.units_near(drop.x, drop.y, pickup).into_iter().filter(|&unit| g.is_hero(unit) && g.alive(unit)).min();
    let Some(taker) = taker else { return };
    let spot = g.r.m.camps.spots[at];
    if !bottle::store(g, taker, spot.power, spot.first, now, false) {
        use_rune(g, taker, spot.power, spot.first, now);
    }
    claim_rune(g, at);
}

pub fn capture_rune(g: &mut Game, taker: usize, now: i64) {
    let reach = milli(g.rule("bottle_capture_reach_milli"));
    let (x, y) = g.position(taker);
    for at in 0..g.r.m.camps.spots.len() {
        let spot = g.r.m.camps.spots[at];
        let (dx, dy) = (x - spot.x, y - spot.y);
        if spot.ground.is_some()
            && !spot.taken
            && dx * dx + dy * dy <= reach * reach
            && bottle::store(g, taker, spot.power, spot.first, now, true)
        {
            claim_rune(g, at);
            return;
        }
    }
}

fn rune_round(g: &mut Game, now: i64, period_s: i64) {
    let round = now / (period_s * TICKS).max(1);
    let spots = g.r.m.camps.spots.len();
    if round <= g.r.m.camps.last_round || spots == 0 {
        return;
    }
    g.r.m.camps.last_round = round;
    if modes::has(g, "np") {
        return;
    }
    let bounty_spot = roll_kept(g, spots as i64 - 1) as usize;
    let previous = g.r.m.camps.power_kind.unwrap_or(-1);
    let kind = runes::next_kind(previous, &mut |span| roll_kept(g, span));
    g.r.m.camps.power_kind = Some(kind);
    g.r.m.camps.rune_at.clear();
    for at in 0..spots {
        withdraw_rune(g, at);
        let spot = &mut g.r.m.camps.spots[at];
        spot.first = false;
        spot.power = (at != bounty_spot).then_some(kind);
        place_rune(g, at);
    }
}

fn grow_roshan(g: &mut Game, unit: usize, now: i64, cfg: &Config) {
    let step = now / (cfg.roshan_growth_s * TICKS).max(1);
    let wanted = [
        (S_HEALTH, cfg.roshan_hp_per_growth * step),
        (S_ARMOR_X100, cfg.roshan_armour_x100_per_growth * step.min(cfg.roshan_armour_growth_cap)),
    ];
    let held = wanted.map(|(code, _)| g.stat_value(unit, code));
    for ((code, want), have) in wanted.into_iter().zip(held) {
        if want != have {
            g.cmd_add_stat(unit, code, want - have);
        }
    }
}

fn leash_roshan(g: &mut Game, unit: usize, reg: &Reg, boss: &mut Boss, now: i64, cfg: &Config) {
    if now < boss.next_leash_check {
        return;
    }
    boss.next_leash_check = now + cfg.roshan_leash_check_s * TICKS;
    let (x, y) = g.position(unit);
    if (x - cfg.box_cx).abs() <= cfg.box_hx && (y - cfg.box_cy).abs() <= cfg.box_hy {
        return;
    }
    if boss.leash_outside {
        boss.leash_outside = false;
    } else {
        g.teleport(unit, reg.hx, reg.hy);
        boss.leash_outside = true;
    }
}

fn reclaim_aegis(g: &mut Game) {
    for hero in heroes::list(g) {
        for row in g.unit_items(hero) {
            if row.name == AEGIS && row.count > 0 {
                g.consume_item_charge(hero, row.slot);
            }
        }
    }
}

fn aegis_tick(g: &mut Game, now: i64) {
    let Some(life) = g.r.m.camps.aegis_life.as_mut() else { return };
    let (holder, expired) = (life.holder, now >= life.expire);
    let warned = life.warn.is_some_and(|warn| now >= warn);
    if warned {
        life.warn = None;
        announce::aegis_reminder(g, holder);
    }
    if expired {
        g.r.m.camps.aegis_life = None;
        reclaim_aegis(g);
    }
}

fn has_room(g: &Game, hero: usize, taken: &BTreeMap<usize, usize>) -> bool {
    let held = g.unit_items(hero).iter().filter(|row| row.slot != NEUTRAL_SLOT).count();
    held + taken.get(&hero).copied().unwrap_or(0) < NEUTRAL_SLOT
}

fn ground_tick(g: &mut Game, now: i64, pickup: i64) {
    if g.w.ground.items.is_empty() {
        return;
    }
    let mut taken: BTreeMap<usize, usize> = BTreeMap::new();
    for drop in g.ground_items() {
        if let Some(&at) = g.r.m.camps.rune_at.get(&drop.id) {
            if !g.r.m.camps.spots[at].taken {
                take_rune(g, &drop, at, now, pickup);
            }
            continue;
        }
        let taker = g
            .units_near(drop.x, drop.y, pickup)
            .into_iter()
            .filter(|&unit| g.is_hero(unit) && g.alive(unit) && has_room(g, unit, &taken))
            .min();
        let Some(taker) = taker else { continue };
        g.cmd_pickup_item(taker, drop.id);
        *taken.entry(taker).or_insert(0) += 1;
        if drop.name == AEGIS {
            if let Some(life) = g.r.m.camps.aegis_life.as_mut() {
                life.holder = Some(taker);
            }
            announce::aegis_acquired(g, taker);
        }
    }
}

fn reward_roshan(g: &mut Game, unit: usize, killer_player: u8, now: i64, cfg: &Config) {
    let kills = g.counter(unit, ROSHAN_KILLS) + 1;
    g.set_counter(unit, ROSHAN_KILLS, kills);
    g.r.m.camps.aegis_life = Some(AegisLife { warn: Some(now + cfg.aegis_warn_s * TICKS), expire: now + cfg.aegis_expire_s * TICKS, holder: None });
    let side = g.team(killer_player);
    for hero in bounty::heroes(g) {
        let player = g.owner(hero);
        if g.team(player) == side && g.alive(hero) {
            bounty::credit(g, &Credit { player, gold: cfg.roshan_team_gold, reliable: 0, at: None, text: false });
        }
    }
    let (x, y) = g.position(unit);
    g.cmd_drop_ground(AEGIS, 1, x, y);
    if kills >= cfg.roshan_cheese_from_kill {
        g.cmd_drop_ground(CHEESE, 1, x, y);
    }
}

fn tend_boss(g: &mut Game, unit: usize, reg: &Reg, mut boss: Boss, now: i64, cfg: &Config) {
    if g.alive(unit) {
        grow_roshan(g, unit, now, cfg);
        leash_roshan(g, unit, reg, &mut boss, now, cfg);
    } else if boss.due.is_some_and(|due| now >= due) {
        boss.due = None;
        reclaim_aegis(g);
        g.cmd_set_respawn(unit, Some(0));
    }
    g.r.m.camps.reg.insert(unit, Reg { boss: Some(boss), ..*reg });
}

pub fn on_tick(g: &mut Game) {
    let now = g.ticks();
    let cfg = match g.r.m.camps.cfg {
        Some(cfg) => cfg,
        None => setup(g, now),
    };
    rune_round(g, now, cfg.rune_period_s);
    runes::tick(g, now);
    aegis_tick(g, now);
    ground_tick(g, now, cfg.pickup);
    for at in 0..g.r.m.camps.camps.len() {
        if g.r.m.camps.camps[at].members.is_some() {
            camp_fill(g, at);
        }
        if now >= g.r.m.camps.camps[at].next_pass {
            camp_pass(g, at, now, cfg.respawn_s);
        }
    }
    let kept: Vec<(usize, Reg)> = g.r.m.camps.reg.iter().map(|(&unit, &reg)| (unit, reg)).collect();
    for (unit, reg) in kept {
        match reg.boss {
            Some(boss) => tend_boss(g, unit, &reg, boss, now, &cfg),
            None if g.alive(unit) => leash_home(g, unit, &reg, cfg.leash),
            None => {}
        }
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    if g.is_hero(d.victim) {
        item_forms::drop_death_items(g.w, d.victim);
    }
    let Some(cfg) = g.r.m.camps.cfg else { return };
    let Some(reg) = g.r.m.camps.reg.get(&d.victim).copied() else { return };
    let Some(boss) = reg.boss else { return };
    let now = g.ticks();
    let due = now + cfg.roshan_min_s * TICKS + roll_kept(g, cfg.roshan_spread_s * TICKS);
    g.r.m.camps.reg.insert(d.victim, Reg { boss: Some(Boss { due: Some(due), ..boss }), ..reg });
    if let Some(player) = d.killer_player.filter(|&player| player < PLAYERS) {
        reward_roshan(g, d.victim, player, now, &cfg);
    }
}

#[cfg(test)]
mod tests {
    use super::super::stats::fixture;
    use super::*;

    #[test]
    fn the_first_bounty_rune_pays_no_experience_and_later_ones_grow_by_the_minute() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let cfg = read_config(g);
        assert_eq!(rune_reward(&cfg, true, 7), (cfg.rune_first_gold, 0));
        let (gold, xp) = rune_reward(&cfg, false, 4);
        assert_eq!(gold, cfg.rune_gold_base + 4 * cfg.rune_gold_per_min);
        assert_eq!(xp, cfg.rune_xp_base + 4 * cfg.rune_xp_per_min);
    }

    #[test]
    fn a_rune_round_leaves_one_bounty_rune_and_the_same_power_rune_elsewhere() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let now = g.ticks();
        let cfg = setup(g, now);
        assert!(g.r.m.camps.spots.len() >= 2, "the map has its rune spots");
        assert!(g.r.m.camps.spots.iter().all(|spot| spot.first && spot.power.is_none()));
        let next = cfg.rune_period_s * TICKS * (g.r.m.camps.last_round + 1);
        rune_round(g, next, cfg.rune_period_s);
        let powers: Vec<i64> = g.r.m.camps.spots.iter().filter_map(|spot| spot.power).collect();
        assert_eq!(powers.len() + 1, g.r.m.camps.spots.len());
        assert!(powers.iter().all(|&kind| kind == powers[0] && (1..=5).contains(&kind)));
        assert!(g.r.m.camps.spots.iter().all(|spot| !spot.first));
    }

    #[test]
    fn a_slain_roshan_leaves_the_aegis_and_returns_inside_its_window() {
        let (mut w, mut r) = fixture::world(&[0]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let now = g.ticks();
        let cfg = setup(g, now);
        let boss = *g.r.m.camps.reg.iter().find(|(_, reg)| reg.boss.is_some()).expect("roshan stands").0;
        let hero = fixture::hero(g, 0);
        let d = fixture::death(g, boss, Some(hero));
        on_died(g, &d);
        assert_eq!(g.counter(boss, ROSHAN_KILLS), 1);
        assert!(g.r.m.camps.aegis_life.is_some());
        let due = g.r.m.camps.reg[&boss].boss.and_then(|boss| boss.due).expect("a respawn is due");
        let first = now + cfg.roshan_min_s * TICKS;
        assert!((first..=first + cfg.roshan_spread_s * TICKS).contains(&due));
    }
}
