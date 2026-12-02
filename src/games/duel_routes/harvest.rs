use std::collections::BTreeMap;

use crate::engine::data::types::Unit;
use crate::engine::economy::{KIND_GEYSER, KIND_MINERAL};
use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::info;
use super::rules::{alive, dist2, map_size, position, units_of, Rules, PLAYERS};

const GATHER_TICKS: i64 = 32;
const DEPOSIT_TICKS: i64 = 8;
const ARRIVE_SLACK: i64 = 32_768;
const SCAN_BUDGET: u32 = 64;

const SEEK: u8 = 0;
const GATHER: u8 = 1;
const RETURN: u8 = 2;
const DEPOSIT: u8 = 3;

#[derive(Clone, Copy)]
pub struct Trip {
    state: u8,
    target: i64,
    timer: i64,
    carry: i64,
    gas: bool,
    last: Option<(i64, i64)>,
}

impl Trip {
    fn fresh() -> Trip {
        Trip { state: SEEK, target: -1, timer: 0, carry: 0, gas: false, last: None }
    }
}

#[derive(Default)]
pub struct State {
    trips: BTreeMap<usize, Trip>,
    scan_left: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Actor,
    Worker,
    Base,
    Producer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Actor,
    Mineral,
    Geyser,
    Worker,
    Base,
    Producer,
}

struct Res {
    id: usize,
    gas: bool,
    x: i64,
    y: i64,
    r: i64,
    gone: bool,
}

struct Reach {
    x: i64,
    y: i64,
    r: i64,
}

struct Base {
    id: usize,
    x: i64,
    y: i64,
}

#[derive(Default)]
struct Ctx {
    workers: Vec<usize>,
    res: Vec<Res>,
    by_id: BTreeMap<usize, usize>,
    bases: BTreeMap<u8, Vec<Base>>,
    structs: BTreeMap<u8, Vec<Reach>>,
}

fn role_of(w: &EngineWorld, u: usize) -> Role {
    let Some(row) = info::of_unit(w, u) else { return Role::Actor };
    if row.worker {
        return Role::Worker;
    }
    match row.product.and_then(|p| info::of_kind(w, p)) {
        Some(product) if row.structure && product.worker => Role::Base,
        Some(_) => Role::Producer,
        None => Role::Actor,
    }
}

fn class_of(w: &EngineWorld, u: usize) -> Class {
    match role_of(w, u) {
        Role::Worker => Class::Worker,
        Role::Base => Class::Base,
        Role::Producer => Class::Producer,
        Role::Actor => match w.kind[u] {
            KIND_MINERAL => Class::Mineral,
            KIND_GEYSER => Class::Geyser,
            _ => Class::Actor,
        },
    }
}

fn survey(w: &EngineWorld) -> Ctx {
    let mut ctx = Ctx::default();
    for u in units_of(w, None) {
        let class = class_of(w, u);
        let p = w.player[u];
        match class {
            Class::Worker => ctx.workers.push(u),
            Class::Mineral | Class::Geyser if w.amount[u] > 0 => {
                let (x, y) = position(w, u);
                ctx.by_id.insert(u, ctx.res.len());
                ctx.res.push(Res { id: u, gas: class == Class::Geyser, x, y, r: i64::from(w.radius[u]), gone: false });
            }
            Class::Base => {
                let (x, y) = position(w, u);
                ctx.bases.entry(p).or_default().push(Base { id: u, x, y });
            }
            _ => {}
        }
        if info::of_unit(w, u).is_some_and(|row| row.structure) {
            let (x, y) = position(w, u);
            ctx.structs.entry(p).or_default().push(Reach { x, y, r: i64::from(w.radius[u]) });
        }
    }
    ctx
}

fn live_resource(w: &EngineWorld, ctx: &Ctx, e: &Res) -> bool {
    !e.gone && alive(w, e.id as i64) && ctx.res.len() > 0
}

fn has_extractor(ctx: &Ctx, p: u8, e: &Res) -> bool {
    ctx.structs.get(&p).is_some_and(|list| {
        list.iter().any(|s| {
            let reach = s.r + e.r;
            dist2((s.x, s.y), (e.x, e.y)) <= reach * reach
        })
    })
}

fn usable(w: &EngineWorld, ctx: &Ctx, p: u8, e: &Res) -> bool {
    live_resource(w, ctx, e) && (!e.gas || has_extractor(ctx, p, e))
}

fn nearest_resource(w: &EngineWorld, ctx: &Ctx, u: usize, p: u8) -> Option<usize> {
    let here = position(w, u);
    let mut best: Option<(usize, i64)> = None;
    for (index, e) in ctx.res.iter().enumerate() {
        if usable(w, ctx, p, e) {
            let d2 = dist2(here, (e.x, e.y));
            if best.is_none_or(|(_, b)| d2 < b) {
                best = Some((index, d2));
            }
        }
    }
    best.map(|(index, _)| index)
}

fn nearest_base(w: &EngineWorld, ctx: &Ctx, u: usize, p: u8) -> Option<usize> {
    let here = position(w, u);
    let mut best: Option<(usize, i64)> = None;
    for b in ctx.bases.get(&p).into_iter().flatten() {
        if alive(w, b.id as i64) {
            let d2 = dist2(here, (b.x, b.y));
            if best.is_none_or(|(_, bd)| d2 < bd) {
                best = Some((b.id, d2));
            }
        }
    }
    best.map(|(id, _)| id)
}

fn radius(w: &EngineWorld, u: usize) -> i64 {
    i64::from(w.radius[u])
}

fn arrived(w: &EngineWorld, i: usize, j: usize) -> bool {
    let reach = radius(w, i) + radius(w, j) + ARRIVE_SLACK;
    dist2(position(w, i), position(w, j)) <= reach * reach
}

fn gather_ticks(w: &EngineWorld, e: &Res, ctx: &Ctx, trips: &BTreeMap<usize, Trip>, self_u: usize) -> i64 {
    let econ = &w.cat.econ;
    let sat = i64::from(if e.gas { econ.workers_per_extractor } else { econ.workers_per_mineral }).max(1);
    let mut crowd = 1;
    for &o in &ctx.workers {
        if let Some(t) = trips.get(&o) {
            if o != self_u && t.state == GATHER && t.target == e.id as i64 {
                crowd += 1;
            }
        }
    }
    GATHER_TICKS * crowd.max(sat) / sat
}

fn harvest_per_trip(w: &EngineWorld, u: usize) -> i64 {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map_or(0, |def: &Unit| i64::from(def.harvest_amount))
}

fn head(rules: &mut Rules, w: &mut EngineWorld, u: usize, t: &mut Trip, x: i64, y: i64) {
    if t.last != Some((x, y)) {
        rules.emit(w, Command::Order { unit: u, x: x as i32, y: y as i32 });
        t.last = Some((x, y));
    }
}

fn stop(rules: &mut Rules, w: &mut EngineWorld, u: usize, t: &mut Trip) {
    let (x, y) = position(w, u);
    head(rules, w, u, t, x, y);
}

fn search_allowed(state: &mut State) -> bool {
    if state.scan_left == 0 {
        return false;
    }
    state.scan_left -= 1;
    true
}

fn step(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, ctx: &mut Ctx, u: usize, t: &mut Trip) {
    let p = w.player[u];
    match t.state {
        SEEK => {
            let mut target = if t.target >= 0 { ctx.by_id.get(&(t.target as usize)).copied() } else { None };
            if target.is_none_or(|index| !usable(w, ctx, p, &ctx.res[index])) {
                if !search_allowed(state) {
                    return;
                }
                match nearest_resource(w, ctx, u, p) {
                    Some(index) => {
                        t.target = ctx.res[index].id as i64;
                        target = Some(index);
                    }
                    None => return,
                }
            }
            let index = target.unwrap_or(0);
            let (ex, ey, eid) = (ctx.res[index].x, ctx.res[index].y, ctx.res[index].id);
            head(rules, w, u, t, ex, ey);
            if arrived(w, u, eid) {
                t.timer = gather_ticks(w, &ctx.res[index], ctx, &state.trips, u);
                t.state = GATHER;
                stop(rules, w, u, t);
            }
        }
        GATHER => {
            t.timer -= 1;
            if t.timer > 0 {
                return;
            }
            let live = if t.target >= 0 { ctx.by_id.get(&(t.target as usize)).copied() } else { None };
            match live.filter(|&index| live_resource(w, ctx, &ctx.res[index])) {
                Some(index) => {
                    let id = ctx.res[index].id;
                    let gas = ctx.res[index].gas;
                    let want = if gas { i64::from(w.cat.econ.gas_per_trip) } else { harvest_per_trip(w, id) };
                    let taken = i64::from(w.take_resource(id, want as i32));
                    rules.record(&Command::TakeResource { unit: id, want: want as i32 });
                    t.carry = taken;
                    t.gas = gas;
                    if w.amount[id] <= 0 {
                        ctx.res[index].gone = true;
                        rules.queue(Command::Remove { unit: id });
                    }
                }
                None => t.carry = 0,
            }
            t.state = RETURN;
            t.target = -1;
        }
        RETURN => {
            let mut b = t.target;
            if b < 0 || !alive(w, b) {
                if !search_allowed(state) {
                    return;
                }
                match nearest_base(w, ctx, u, p) {
                    Some(found) => {
                        b = found as i64;
                        t.target = b;
                    }
                    None => return,
                }
            }
            let bu = b as usize;
            let (bx, by) = position(w, bu);
            head(rules, w, u, t, bx, by);
            if arrived(w, u, bu) {
                t.timer = DEPOSIT_TICKS;
                t.state = DEPOSIT;
                stop(rules, w, u, t);
            }
        }
        DEPOSIT => {
            t.timer -= 1;
            if t.timer > 0 {
                return;
            }
            if p < PLAYERS && t.carry > 0 {
                if t.gas {
                    rules.queue(Command::AddResources { player: p, gold: 0, gas: t.carry as i32 });
                } else {
                    rules.queue(Command::AddGold { player: p, amount: t.carry as i32 });
                }
            }
            t.carry = 0;
            t.state = SEEK;
            t.target = -1;
        }
        _ => {}
    }
}

pub fn on_tick(rules: &mut Rules, w: &mut EngineWorld) {
    let mut state = std::mem::take(&mut rules.harvest);
    state.scan_left = SCAN_BUDGET;
    let mut ctx = survey(w);
    let mut kept = BTreeMap::new();
    for &u in &ctx.workers {
        kept.insert(u, state.trips.get(&u).copied().unwrap_or_else(Trip::fresh));
    }
    state.trips = kept;
    let workers = ctx.workers.clone();
    for u in workers {
        let mut t = state.trips[&u];
        step(rules, w, &mut state, &mut ctx, u, &mut t);
        state.trips.insert(u, t);
    }
    rules.harvest = state;
}

pub fn describe(w: &EngineWorld) -> String {
    let mut out = String::new();
    let ctx = survey(w);
    for u in units_of(w, None) {
        let class = class_of(w, u);
        let kind_name = usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default();
        out.push_str(&format!(
            "unit {u} {kind_name} player {} class {:?} kind {} pos ({:.2},{:.2}) amount {} radius {}\n",
            w.player[u],
            class,
            w.kind[u],
            f64::from(w.pos_x[u]) / 65536.0,
            f64::from(w.pos_y[u]) / 65536.0,
            w.amount[u],
            w.radius[u],
        ));
    }
    for &u in &ctx.workers {
        let here = position(w, u);
        let mut seen: Vec<(i64, usize)> = ctx.res.iter().enumerate().map(|(i, e)| (dist2(here, (e.x, e.y)), i)).collect();
        seen.sort();
        for (d2, i) in seen.iter().take(4) {
            let e = &ctx.res[*i];
            out.push_str(&format!("worker {u} -> resource {} at ({:.2},{:.2}) gas {} dist {:.3} usable {}\n", e.id, e.x as f64 / 65536.0, e.y as f64 / 65536.0, e.gas, (*d2 as f64).sqrt() / 65536.0, usable(w, &ctx, w.player[u], e)));
        }
    }
    out
}
