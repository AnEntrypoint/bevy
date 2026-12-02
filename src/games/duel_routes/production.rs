use std::collections::{BTreeMap, BTreeSet};

use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::info;
use super::rules::{alive, map_size, position, units_of, Action, Rules};

#[derive(Clone, Default)]
pub struct Snap {
    tick: i64,
    kinds: BTreeSet<String>,
    used: i64,
    provided: i64,
}

#[derive(Clone)]
struct Job {
    kind: usize,
    left: i64,
}

#[derive(Clone)]
struct RJob {
    name: String,
    left: i64,
}

#[derive(Default)]
pub struct State {
    watch: Vec<usize>,
    watching: BTreeSet<usize>,
    product_of: BTreeMap<usize, usize>,
    trains: BTreeMap<usize, Job>,
    held: BTreeSet<usize>,
    research_at: BTreeMap<usize, RJob>,
    done_order: BTreeMap<u8, Vec<String>>,
    snapshots: BTreeMap<u8, Snap>,
    econ: Option<(i64, i64)>,
    seeded: bool,
}

fn research_index(w: &EngineWorld, name: &str) -> Option<usize> {
    w.research_index(name)
}

fn research_done(w: &EngineWorld, p: u8, name: &str) -> bool {
    research_index(w, name).is_some_and(|r| w.research_bit(p, r))
}

fn research_row(w: &EngineWorld, name: &str) -> Option<crate::engine::data::types::Research> {
    research_index(w, name).and_then(|r| w.cat.research.get(r).copied())
}

fn prereqs(w: &EngineWorld, target_kind: u8, name: &str) -> Vec<(bool, String)> {
    let target = if target_kind == 0 {
        w.cat.unit_index(name)
    } else {
        w.cat.research.iter().position(|r| w.cat.name(r.name) == name)
    };
    let Some(target) = target else { return Vec::new() };
    w.cat
        .prereqs
        .iter()
        .filter(|q| q.target_kind == target_kind && q.target as usize == target)
        .filter_map(|q| {
            if q.requirement_kind == 0 {
                w.cat.units.get(q.requirement as usize).map(|u| (true, w.cat.name(u.name).to_owned()))
            } else {
                w.cat.research.get(q.requirement as usize).map(|r| (false, w.cat.name(r.name).to_owned()))
            }
        })
        .collect()
}

fn ensure_econ(state: &mut State, w: &EngineWorld) -> (i64, i64) {
    *state.econ.get_or_insert_with(|| (i64::from(w.cat.econ.capacity_base), i64::from(w.cat.econ.capacity_max)))
}

fn snapshot(state: &mut State, w: &EngineWorld, p: u8, now: i64) -> Snap {
    if let Some(snap) = state.snapshots.get(&p) {
        if snap.tick == now {
            return snap.clone();
        }
    }
    let mut snap = Snap { tick: now, ..Snap::default() };
    for u in units_of(w, Some(p)) {
        if let Some(row) = info::of_unit(w, u) {
            snap.kinds.insert(row.name);
            snap.used += row.capacity;
            snap.provided += row.capacity_provided;
        }
    }
    for &b in &state.watch {
        if let Some(job) = state.trains.get(&b) {
            if alive(w, b as i64) && w.player[b] == p {
                if let Some(row) = info::of_kind(w, job.kind) {
                    snap.used += row.capacity;
                }
            }
        }
    }
    state.snapshots.insert(p, snap.clone());
    snap
}

fn capacity_cap(state: &mut State, w: &EngineWorld, snap: &Snap) -> i64 {
    let (base, max) = ensure_econ(state, w);
    (base + snap.provided).min(max)
}

fn train_block(state: &mut State, w: &EngineWorld, p: u8, kind: usize, now: i64) -> Option<&'static str> {
    let Some(row) = info::of_kind(w, kind) else { return Some("NoTrain") };
    if w.gold(p) < row.cost || w.gas(p) < row.gas {
        return Some("CannotAfford");
    }
    let snap = snapshot(state, w, p, now);
    for (is_unit, name) in prereqs(w, 0, &row.name) {
        if is_unit {
            if !snap.kinds.contains(&name) {
                return Some("Prerequisite");
            }
        } else if !research_done(w, p, &name) {
            return Some("Prerequisite");
        }
    }
    if snap.used + row.capacity > capacity_cap(state, w, &snap) {
        return Some("CapacityBlocked");
    }
    None
}

fn watch_add(state: &mut State, b: usize) {
    if state.watching.insert(b) {
        state.watch.push(b);
    }
}

fn register(state: &mut State, w: &EngineWorld, u: usize) {
    state.trains.remove(&u);
    state.held.remove(&u);
    state.research_at.remove(&u);
    state.product_of.remove(&u);
    if let Some(product) = info::of_unit(w, u).and_then(|row| row.product) {
        state.product_of.insert(u, product);
        watch_add(state, u);
    }
}

fn complete_research(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, p: u8, name: &str) {
    state.done_order.entry(p).or_default();
    rules.emit(w, Command::SetResearchBit { player: p, name: name.to_owned(), on: true });
    state.done_order.entry(p).or_default().push(name.to_owned());
    for u in units_of(w, Some(p)) {
        rules.emit(w, Command::ApplyResearch { name: name.to_owned(), unit: u });
    }
}

fn step_research(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, b: usize, p: u8) {
    let Some(job) = state.research_at.get_mut(&b) else { return };
    job.left -= 1;
    if job.left > 0 {
        return;
    }
    let name = job.name.clone();
    state.research_at.remove(&b);
    complete_research(rules, w, state, p, &name);
}

fn finish_train(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, b: usize, p: u8, job: Job) {
    state.trains.remove(&b);
    let Some(ti) = info::of_kind(w, job.kind) else { return };
    let (bx, by) = position(w, b);
    let Some(bi) = info::of_unit(w, b) else { return };
    let mut x = bx + ti.radius_q16 + bi.radius_q16;
    let (map_w, _) = map_size(w);
    if x > map_w - 65_536 {
        x = map_w - 65_536;
    }
    let unit = rules.spawn(w, p, job.kind as u32, x as i32, by as i32);
    if let Some(unit) = unit {
        if bi.rally_x_q16 != 0 || bi.rally_y_q16 != 0 {
            rules.queue(Command::Order {
                unit,
                x: (bx + bi.rally_x_q16) as i32,
                y: (by + bi.rally_y_q16) as i32,
            });
        }
    }
}

fn step_train(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, b: usize, p: u8, now: i64) {
    if state.held.contains(&b) {
        return;
    }
    if let Some(job) = state.trains.get_mut(&b) {
        job.left -= 1;
        if job.left <= 0 {
            let job = job.clone();
            finish_train(rules, w, state, b, p, job);
        }
        return;
    }
    let Some(&kind) = state.product_of.get(&b) else { return };
    if train_block(state, w, p, kind, now).is_none() {
        let Some(row) = info::of_kind(w, kind) else { return };
        rules.emit(w, Command::AddResources { player: p, gold: -row.cost, gas: -row.gas });
        let left = i64::from(row.build_ticks).max(1);
        state.trains.insert(b, Job { kind, left });
        let mut snap = snapshot(state, w, p, now);
        snap.used += row.capacity;
        state.snapshots.insert(p, snap);
    }
}

fn start_research(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, b: usize, name: &str, now: i64) -> Option<&'static str> {
    if !alive(w, b as i64) {
        return Some("NoTarget");
    }
    let Some(row) = research_row(w, name) else { return Some("InvalidOrderTarget") };
    let p = w.player[b];
    if w.type_of[b] != row.building as i32 || research_done(w, p, name) {
        return Some("InvalidOrderTarget");
    }
    if state.research_at.contains_key(&b) {
        return Some("ResearchBusy");
    }
    let snap = snapshot(state, w, p, now);
    for (is_unit, req) in prereqs(w, 1, name) {
        if is_unit {
            if !snap.kinds.contains(&req) {
                return Some("Prerequisite");
            }
        } else if !research_done(w, p, &req) {
            return Some("Prerequisite");
        }
    }
    if w.gold(p) < row.resource_a || w.gas(p) < row.gas {
        return Some("CannotAfford");
    }
    rules.emit(w, Command::AddResources { player: p, gold: -row.resource_a, gas: -row.gas });
    let left = i64::from(row.time).max(1);
    state.research_at.insert(b, RJob { name: name.to_owned(), left });
    watch_add(state, b);
    None
}

fn cancel_train(rules: &mut Rules, w: &mut EngineWorld, state: &mut State, b: usize) -> Option<&'static str> {
    if !alive(w, b as i64) {
        return Some("NoTarget");
    }
    let Some(job) = state.trains.get(&b).cloned() else { return Some("NoTrain") };
    let Some(row) = info::of_kind(w, job.kind) else { return Some("NoTrain") };
    rules.emit(w, Command::AddResources { player: w.player[b], gold: row.cost, gas: row.gas });
    state.trains.remove(&b);
    state.held.insert(b);
    None
}

pub fn on_spawned(rules: &mut Rules, w: &mut EngineWorld, u: usize) {
    if !alive(w, u as i64) {
        return;
    }
    let mut state = std::mem::take(&mut rules.production);
    register(&mut state, w, u);
    let p = w.player[u];
    let names = state.done_order.get(&p).cloned().unwrap_or_default();
    rules.production = state;
    for name in names {
        if research_row(w, &name).is_some_and(|row| row.to_new) {
            rules.emit(w, Command::ApplyResearch { name, unit: u });
        }
    }
}

pub fn on_tick(rules: &mut Rules, w: &mut EngineWorld) {
    let mut state = std::mem::take(&mut rules.production);
    if !state.seeded {
        state.seeded = true;
        for u in units_of(w, None) {
            register(&mut state, w, u);
        }
    }
    let now = i64::from(w.ticks);
    for b in state.watch.clone() {
        if alive(w, b as i64) {
            let p = w.player[b];
            step_research(rules, w, &mut state, b, p);
            if state.product_of.contains_key(&b) {
                step_train(rules, w, &mut state, b, p, now);
            }
            if !state.product_of.contains_key(&b) && !state.research_at.contains_key(&b) {
                state.watching.remove(&b);
            }
        } else {
            state.trains.remove(&b);
            state.held.remove(&b);
            state.research_at.remove(&b);
            state.product_of.remove(&b);
            state.watching.remove(&b);
        }
    }
    let watching = state.watching.clone();
    state.watch.retain(|b| watching.contains(b));
    rules.production = state;
}

pub fn on_action(rules: &mut Rules, w: &mut EngineWorld, action: &Action) {
    let mut state = std::mem::take(&mut rules.production);
    let now = i64::from(w.ticks);
    match action {
        Action::CancelTrain { unit } => {
            cancel_train(rules, w, &mut state, *unit);
        }
        Action::ResumeTrain { unit } => {
            state.held.remove(unit);
        }
        Action::Research { unit, name } => {
            start_research(rules, w, &mut state, *unit, name, now);
        }
        _ => {}
    }
    rules.production = state;
}

