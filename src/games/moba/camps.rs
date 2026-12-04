use std::collections::BTreeMap;

use crate::engine::combat::strike::dist2;
use crate::engine::fixed::from_milli;
use crate::engine::replay_commands::Command;
use crate::engine::spawn_groups::is_spawn_group_unit;
use crate::engine::world::EngineWorld;

use super::camp_data::{CampDef, CAMPS};
use super::rules::{rule, MobaRules, TICKS_PER_SECOND};

const NEUTRAL_OWNER: u8 = 255;
const WAR3_UNIT: i64 = 65536 / 64;
const OFFSET_MIN: i64 = 25;
const OFFSET_MAX: i64 = 60;
const OFFSET_SPAN: i64 = 2 * OFFSET_MAX + 1;
const FULL_TURN: i64 = 65536;
const STACK_EXEMPT: [&str; 2] = ["observer_ward", "sentry_ward"];
const ORDER_MOVE: u8 = 0;

#[derive(Default)]
pub struct State {
    camps: Vec<Camp>,
    reg: BTreeMap<usize, Reg>,
    respawn_s: i64,
    first_spawn_s: i64,
    leash: i64,
}

struct Reg {
    camp: Option<usize>,
    hx: i32,
    hy: i32,
}

struct Camp {
    def: usize,
    cx: i32,
    cy: i32,
    x1: i32,
    y1: i32,
    x2: i32,
    y2: i32,
    reach: i32,
    stagger: i64,
    next_pass: i64,
    last: usize,
    slots: Vec<usize>,
    members: Option<usize>,
    dead: Vec<usize>,
    next_member: usize,
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let now = i64::from(w.ticks);
    if !rules.camps_ready {
        rules.camps_ready = true;
        setup(rules, w, now);
    }
    for ci in 0..rules.neutral.camps.len() {
        if rules.neutral.camps[ci].members.is_some() {
            camp_fill(rules, w, ci);
        }
        if now >= rules.neutral.camps[ci].next_pass {
            camp_pass(rules, w, ci, now);
        }
    }
    leash_all(rules, w);
}

fn setup(rules: &mut MobaRules, w: &mut EngineWorld, now: i64) {
    let respawn_s = rule(w, "camp_respawn_s");
    let first_spawn_s = rule(w, "camp_first_spawn_s");
    rules.neutral.respawn_s = respawn_s;
    rules.neutral.first_spawn_s = first_spawn_s;
    rules.neutral.leash = from_milli(rule(w, "camp_leash_milli") as i32) as i64;
    for (index, def) in CAMPS.iter().enumerate() {
        let (w0, h0) = (def.check[2] - def.check[0], def.check[3] - def.check[1]);
        rules.neutral.camps.push(Camp {
            def: index,
            x1: from_milli(def.check[0] as i32),
            y1: from_milli(def.check[1] as i32),
            x2: from_milli(def.check[2] as i32),
            y2: from_milli(def.check[3] as i32),
            cx: from_milli(def.centre[0] as i32),
            cy: from_milli(def.centre[1] as i32),
            reach: from_milli(((w0 + h0) / 2 + 1) as i32),
            stagger: index as i64,
            next_pass: now + first_spawn_s * TICKS_PER_SECOND + index as i64,
            last: 0,
            slots: Vec::new(),
            members: None,
            dead: Vec::new(),
            next_member: 0,
        });
    }
    let bounty = w.cat.items.iter().position(|it| w.cat.name(it.name) == "bottle_bounty");
    let spots: Vec<usize> = (0..w.n).filter(|&k| w.alive[k] != 0 && is_spawn_group_unit(w, k) && kind_name(w, k) == "bounty_rune").collect();
    for k in 0..w.n {
        if w.alive[k] == 0 || !is_spawn_group_unit(w, k) {
            continue;
        }
        let kind = kind_name(w, k);
        if kind == "roshan" || kind == "bounty_rune" {
            continue;
        }
        let (x, y) = (w.pos_x[k], w.pos_y[k]);
        let ci = camp_of(rules, x, y);
        rules.neutral.camps[ci].slots.push(k);
        rules.queued.push(Command::Remove { unit: k });
        rules.queued.push(Command::SetRespawnDelay { unit: k, delay_s: None });
        rules.neutral.reg.insert(k, Reg { camp: Some(ci), hx: x, hy: y });
    }
    for k in 0..w.n {
        if w.alive[k] == 0 || !is_spawn_group_unit(w, k) || kind_name(w, k) != "bounty_rune" {
            continue;
        }
        rules.queued.push(Command::Remove { unit: k });
        rules.queued.push(Command::SetRespawnDelay { unit: k, delay_s: None });
    }
    if let Some(item) = bounty {
        for k in spots {
            rules.queued.push(Command::DropGround { item, count: 1, x: w.pos_x[k], y: w.pos_y[k] });
        }
    }
}

fn camp_of(rules: &MobaRules, x: i32, y: i32) -> usize {
    let mut best: Option<(usize, i64)> = None;
    for (ci, c) in rules.neutral.camps.iter().enumerate() {
        let d = dist2(x, y, c.cx, c.cy);
        if best.map_or(true, |(_, bd)| d < bd) {
            best = Some((ci, d));
        }
    }
    best.map_or(0, |(ci, _)| ci)
}

fn next_mark(now: i64, interval_s: i64) -> i64 {
    let iv = interval_s * TICKS_PER_SECOND;
    (now / iv + 1) * iv
}

fn heading(facing: i64) -> i32 {
    (facing.rem_euclid(360) * FULL_TURN / 360) as i32
}

fn unit_idx(w: &EngineWorld, name: &str) -> u32 {
    w.cat.unit_index(name).unwrap_or_else(|| panic!("unknown_unit: {name}")) as u32
}

fn rnd(rules: &mut MobaRules, w: &mut EngineWorld, n: i64) -> i64 {
    let bits = w.random_bits();
    rules.issued.push(Command::RandomBits {}.encode());
    ((u128::from(bits) * n as u128) >> 53) as i64
}

fn roll_option(rules: &mut MobaRules, w: &mut EngineWorld, ci: usize) -> usize {
    let n = CAMPS[rules.neutral.camps[ci].def].options.len() as i64;
    let mut i = rnd(rules, w, n) + 1;
    while i as usize == rules.neutral.camps[ci].last {
        i = rnd(rules, w, n) + 1;
    }
    rules.neutral.camps[ci].last = i as usize;
    (i - 1) as usize
}

fn member_point(rules: &mut MobaRules, w: &mut EngineWorld, ci: usize) -> (i32, i32) {
    let (cx, cy) = (rules.neutral.camps[ci].cx, rules.neutral.camps[ci].cy);
    for _ in 0..16 {
        let dx = rnd(rules, w, OFFSET_SPAN) - OFFSET_MAX;
        let dy = rnd(rules, w, OFFSET_SPAN) - OFFSET_MAX;
        let d2 = dx * dx + dy * dy;
        if d2 >= OFFSET_MIN * OFFSET_MIN && d2 <= OFFSET_MAX * OFFSET_MAX {
            let x = cx + (dx * WAR3_UNIT) as i32;
            let y = cy + (dy * WAR3_UNIT) as i32;
            if w.grid.walkable(x >> 16, y >> 16) {
                return (x, y);
            }
        }
    }
    (cx, cy)
}

fn camp_blocked(rules: &MobaRules, w: &EngineWorld, ci: usize) -> bool {
    let c = &rules.neutral.camps[ci];
    for u in units_near(w, c.cx, c.cy, c.reach) {
        let is_camp = rules.neutral.reg.get(&u).map_or(true, |r| r.camp.is_some());
        if is_camp && !STACK_EXEMPT.contains(&kind_name(w, u).as_str()) {
            let (x, y) = (w.pos_x[u], w.pos_y[u]);
            if x >= c.x1 && x <= c.x2 && y >= c.y1 && y <= c.y2 {
                return true;
            }
        }
    }
    false
}

fn camp_pass(rules: &mut MobaRules, w: &mut EngineWorld, ci: usize, now: i64) {
    let respawn_s = rules.neutral.respawn_s;
    rules.neutral.camps[ci].next_pass = next_mark(now, respawn_s) + rules.neutral.camps[ci].stagger;
    if camp_blocked(rules, w, ci) {
        return;
    }
    let dead: Vec<usize> = rules.neutral.camps[ci].slots.iter().copied().filter(|&k| w.alive[k] == 0).collect();
    let group = roll_option(rules, w, ci);
    let c = &mut rules.neutral.camps[ci];
    c.members = Some(group);
    c.dead = dead;
    c.next_member = 1;
    camp_fill(rules, w, ci);
}

fn camp_fill(rules: &mut MobaRules, w: &mut EngineWorld, ci: usize) {
    let def_index = rules.neutral.camps[ci].def;
    let def: &CampDef = &CAMPS[def_index];
    let Some(group) = rules.neutral.camps[ci].members else { return };
    let kinds = def.options[group];
    while rules.neutral.camps[ci].next_member <= kinds.len() {
        let next = rules.neutral.camps[ci].next_member;
        let kind = kinds[next - 1];
        let k = rules.neutral.camps[ci].dead.get(next - 1).copied();
        let (x, y) = member_point(rules, w, ci);
        match k {
            Some(k) => {
                rules.queued.push(Command::SetHome { unit: k, x, y });
                rules.queued.push(Command::RespawnAs { unit: k, kind: unit_idx(w, kind), heading: Some(heading(def.facing)) });
                rules.queued.push(Command::SetRespawnDelay { unit: k, delay_s: Some(0) });
                rules.neutral.reg.insert(k, Reg { camp: Some(ci), hx: x, hy: y });
            }
            None => {
                let kind_index = unit_idx(w, kind);
                let placed = w.spawn_for(NEUTRAL_OWNER, kind_index, x, y);
                rules.issued.push(Command::SpawnFor { player: NEUTRAL_OWNER, kind: kind_index, x, y }.encode());
                let Some(u) = placed else { return };
                let h = heading(def.facing);
                let _ = w.set_heading(u, h);
                rules.issued.push(Command::SetHeading { unit: u, heading: h }.encode());
                let joined = w.join_spawn_group(u).is_ok();
                rules.issued.push(Command::JoinSpawnGroup { unit: u }.encode());
                if !joined {
                    return;
                }
                rules.neutral.camps[ci].slots.push(u);
                rules.neutral.reg.insert(u, Reg { camp: Some(ci), hx: x, hy: y });
            }
        }
        rules.neutral.camps[ci].next_member += 1;
    }
    let members_len = kinds.len();
    let dead = std::mem::take(&mut rules.neutral.camps[ci].dead);
    for &k in dead.iter().skip(members_len) {
        rules.queued.push(Command::SetRespawnDelay { unit: k, delay_s: None });
    }
    let c = &mut rules.neutral.camps[ci];
    c.members = None;
    c.next_member = 0;
}

fn leash_all(rules: &mut MobaRules, w: &mut EngineWorld) {
    let leash = rules.neutral.leash;
    let homes: Vec<(usize, i32, i32)> = rules.neutral.reg.iter().filter(|(_, r)| r.camp.is_some()).map(|(&k, r)| (k, r.hx, r.hy)).collect();
    for (k, hx, hy) in homes {
        if w.alive[k] == 0 {
            continue;
        }
        let (dx, dy) = (i64::from(w.pos_x[k]) - i64::from(hx), i64::from(w.pos_y[k]) - i64::from(hy));
        if dx * dx + dy * dy > leash * leash {
            rules.emit(w, Command::Kind { unit: k, kind: ORDER_MOVE, x: hx, y: hy });
        }
    }
}

fn units_near(w: &EngineWorld, x: i32, y: i32, radius: i32) -> Vec<usize> {
    let r = i64::from(radius.max(0));
    (0..w.n).filter(|&k| w.alive[k] != 0 && dist2(w.pos_x[k], w.pos_y[k], x, y) <= r * r).collect()
}

fn kind_name(w: &EngineWorld, k: usize) -> String {
    usize::try_from(w.type_of[k]).ok().and_then(|t| w.cat.units.get(t)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default()
}
