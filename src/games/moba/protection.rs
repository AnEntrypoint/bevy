use std::collections::{BTreeMap, BTreeSet};

use crate::engine::replay_commands::Command;
use crate::engine::world::EngineWorld;

use super::rules::MobaRules;

#[derive(Clone)]
pub struct Gate {
    pub all: bool,
    pub ids: Vec<usize>,
}

#[derive(Default)]
pub struct State {
    pub built: bool,
    pub gates: BTreeMap<usize, Gate>,
    pub fountains: BTreeSet<usize>,
    pub sent: BTreeMap<usize, i64>,
    pub ticks: i64,
}

fn kind_of(w: &EngineWorld, u: usize) -> String {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map(|d| w.cat.name(d.name).to_owned()).unwrap_or_default()
}

fn build(state: &mut State, w: &EngineWorld) {
    let mut by: BTreeMap<u8, BTreeMap<String, Vec<usize>>> = BTreeMap::new();
    for u in (0..w.n).filter(|&u| w.alive[u] != 0) {
        let kind = kind_of(w, u);
        if kind == "fountain" {
            state.fountains.insert(u);
        }
        by.entry(w.player[u]).or_default().entry(kind).or_default().push(u);
    }
    let list = |kinds: &BTreeMap<String, Vec<usize>>, name: &str| -> Vec<usize> { kinds.get(name).cloned().unwrap_or_default() };
    for kinds in by.values() {
        let t1 = list(kinds, "tower");
        let t2 = list(kinds, "tower_t2");
        let t3 = list(kinds, "tower_t3");
        let t4 = list(kinds, "tower_t4");
        let mut melee = list(kinds, "barracks_melee");
        melee.extend(list(kinds, "barracks_melee_scourge"));
        let mut ranged = list(kinds, "barracks_ranged");
        ranged.extend(list(kinds, "barracks_ranged_scourge"));
        let mut put = |id: usize, all: bool, ids: Vec<usize>| {
            if !ids.is_empty() {
                state.gates.insert(id, Gate { all, ids });
            }
        };
        for lane in 0..3 {
            if let (Some(&a), Some(&b)) = (t1.get(lane), t2.get(lane)) {
                put(b, false, vec![a]);
            }
            if let (Some(&a), Some(&b)) = (t2.get(lane), t3.get(lane)) {
                put(b, false, vec![a]);
            }
            if let (Some(&a), Some(&b)) = (t3.get(lane), melee.get(lane)) {
                put(b, false, vec![a]);
            }
            if let (Some(&a), Some(&b)) = (t3.get(lane), ranged.get(lane)) {
                put(b, false, vec![a]);
            }
        }
        for &id in &t4 {
            put(id, true, t3.clone());
        }
        for name in ["base_outbuilding", "base_outbuilding_large", "base_outbuilding_moon_well", "base_outbuilding_ziggurat"] {
            for id in list(kinds, name) {
                put(id, true, t3.clone());
            }
        }
        for name in ["base", "base_sentinel_tree", "base_scourge_throne"] {
            for id in list(kinds, name) {
                put(id, false, t4.clone());
            }
        }
    }
    state.built = true;
}

fn chain_pct(state: &State, w: &EngineWorld, u: usize) -> i64 {
    let Some(gate) = state.gates.get(&u) else { return 0 };
    let alive = |id: &usize| w.alive[*id] != 0;
    if gate.all {
        if gate.ids.iter().all(alive) { 100 } else { 0 }
    } else if gate.ids.iter().any(alive) {
        100
    } else {
        0
    }
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    rules.protection.ticks += 1;
    if !rules.protection.built {
        build(&mut rules.protection, w);
    }
    let mut changes: Vec<(usize, i64)> = Vec::new();
    for u in (0..w.n).filter(|&u| w.alive[u] != 0) {
        let fountain = if rules.protection.fountains.contains(&u) { 100 } else { 0 };
        let pct = chain_pct(&rules.protection, w, u).max(fountain);
        let prev = rules.protection.sent.get(&u).copied().unwrap_or(0);
        if prev != pct {
            changes.push((u, pct));
        }
    }
    for (u, pct) in changes {
        rules.protection.sent.insert(u, pct);
        rules.queued.push(Command::Reduction { unit: u as u32, pct: pct as u8 });
    }
}
