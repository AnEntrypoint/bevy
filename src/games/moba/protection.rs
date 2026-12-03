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
    pub peak: BTreeMap<usize, i64>,
    pub last_in: BTreeMap<usize, i64>,
    pub healing: BTreeMap<usize, i32>,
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
        if rules.protection.sent.get(&u) != Some(&pct) {
            changes.push((u, pct));
        }
    }
    for (u, pct) in changes {
        rules.protection.sent.insert(u, pct);
        rules.queued.push(Command::Reduction { unit: u as u32, pct: pct as u8 });
    }
    if rules.protection.ticks % FOUNTAIN_EVERY == 0 {
        fountain_heal(rules, w);
    }
}

const FOUNTAIN_EVERY: i64 = 4;
const FOUNTAIN_PCT: i64 = 4;
const FOUNTAIN_GRACE: i64 = 40;
const FIX: i64 = 65536;
const PLAYERS: u8 = 16;
const FOUNTAIN_RECT: [[i64; 4]; 2] = [[43500, 260500, 65500, 283000], [254500, 49000, 283500, 77500]];

fn in_fountain(rect: [i64; 4], x: i32, y: i32) -> bool {
    let to_q16 = |v: i64| v * FIX / 1000;
    let (x, y) = (i64::from(x), i64::from(y));
    x >= to_q16(rect[0]) && y >= to_q16(rect[1]) && x <= to_q16(rect[2]) && y <= to_q16(rect[3])
}

fn fountain_heal(rules: &mut MobaRules, w: &EngineWorld) {
    let ticks = rules.protection.ticks;
    let (team0, team1) = (w.team[0], w.team[1]);
    let mut out: Vec<(usize, i32)> = Vec::new();
    for p in 0..PLAYERS {
        let team = w.team[usize::from(p)];
        let rect = if team == team0 {
            Some(FOUNTAIN_RECT[0])
        } else if team == team1 {
            Some(FOUNTAIN_RECT[1])
        } else {
            None
        };
        for u in 0..w.n {
            if w.alive[u] == 0 || w.player[u] != p || crate::engine::combat::strike::is_structure(w, u) {
                continue;
            }
            let hp = i64::from(w.hp[u]);
            let peak = rules.protection.peak.entry(u).or_insert(0);
            if hp > *peak {
                *peak = hp;
            }
            let peak = *peak;
            let mut want = 0;
            if let Some(rect) = rect {
                if in_fountain(rect, w.pos_x[u], w.pos_y[u]) {
                    rules.protection.last_in.insert(u, ticks);
                }
                if let Some(&last) = rules.protection.last_in.get(&u) {
                    if ticks - last <= FOUNTAIN_GRACE {
                        want = (peak * FOUNTAIN_PCT / (FIX * 100)).max(1) as i32;
                    }
                }
            }
            let prev = rules.protection.healing.get(&u).copied().unwrap_or(0);
            if prev != want {
                rules.protection.healing.insert(u, want);
                out.push((u, want));
            }
        }
    }
    for (u, hp_per_s) in out {
        rules.queued.push(Command::Healing { unit: u as u32, hp_per_s });
    }
}
