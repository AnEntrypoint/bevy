use std::collections::{BTreeMap, BTreeSet};

use jayzee_engine::combat::strike::is_structure;
use jayzee_engine::replay_commands::Command;
use jayzee_engine::world::EngineWorld;

use super::bounty;
use super::game::{Death, Game, PLAYERS, TICKS, WHOLE};
use super::reduction::{self, Window, WindowSpec};

const SCAN_EVERY: i64 = 4;
const FOUNTAIN_PCT: i64 = 4;
const FOUNTAIN_GRACE: i64 = 40;
const FOUNTAIN_RECT: [[i64; 4]; 2] = [[43500, 260500, 65500, 283000], [254500, 49000, 283500, 77500]];
const GLYPH_ABILITY: &str = "glyph_of_fortification";
const STRUCTURE_BIT: i64 = 64;
const GLYPH: WindowSpec = WindowSpec { span: 5 * TICKS, cooldown: 300 * TICKS, need: STRUCTURE_BIT, skip: 0, pct: 100 };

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
    pub sent: Vec<Option<u8>>,
    pub ticks: i64,
    pub peak: Vec<i64>,
    pub last_in: Vec<Option<i64>>,
    pub healing: Vec<i32>,
    pub glyph: Window,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { built: _, gates, fountains, sent, ticks: _, peak, last_in, healing, glyph: _ } = self;
        gates.remove(&unit);
        fountains.remove(&unit);
        if let Some(held) = sent.get_mut(unit) {
            *held = None;
        }
        if let Some(held) = peak.get_mut(unit) {
            *held = 0;
        }
        if let Some(held) = last_in.get_mut(unit) {
            *held = None;
        }
        if let Some(held) = healing.get_mut(unit) {
            *held = 0;
        }
    }
}

fn kind_of(w: &EngineWorld, u: usize) -> &str {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map_or("", |d| w.cat.name(d.name))
}

fn build(state: &mut State, w: &EngineWorld) {
    let mut by: BTreeMap<u8, BTreeMap<String, Vec<usize>>> = BTreeMap::new();
    for u in (0..w.n).filter(|&u| w.alive[u] != 0) {
        let kind = kind_of(w, u);
        if kind == "fountain" {
            state.fountains.insert(u);
        }
        by.entry(w.player[u]).or_default().entry(kind.to_owned()).or_default().push(u);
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

fn chain_pct(gates: &BTreeMap<usize, Gate>, w: &EngineWorld, u: usize) -> i64 {
    let Some(gate) = gates.get(&u) else { return 0 };
    let alive = |id: &usize| w.alive[*id] != 0;
    let covered = if gate.all { gate.ids.iter().all(alive) } else { gate.ids.iter().any(alive) };
    if covered { 100 } else { 0 }
}

pub fn on_load(g: &mut Game) {
    if !g.r.m.protection.built {
        build(&mut g.r.m.protection, g.w);
    }
}

pub fn on_tick(g: &mut Game) {
    on_load(g);
    let mut state = std::mem::take(&mut g.r.m.protection);
    state.ticks += 1;
    let ticks = state.ticks;
    let State { gates, fountains, glyph, sent, .. } = &mut state;
    let glyph_open = glyph.open(ticks);
    reduction::apply(g, sent, |g, unit| {
        if fountains.contains(&unit) {
            return 100;
        }
        let chained = chain_pct(gates, g.w, unit);
        if glyph_open { chained.max(glyph.pct(g, &GLYPH, unit, ticks)) } else { chained }
    });
    if ticks % SCAN_EVERY == 0 {
        fountain_heal(g, &mut state);
    }
    g.r.m.protection = state;
}

fn inside(rect: [i64; 4], x: i32, y: i32) -> bool {
    let to_q16 = |v: i64| v * WHOLE / 1000;
    let (x, y) = (i64::from(x), i64::from(y));
    x >= to_q16(rect[0]) && y >= to_q16(rect[1]) && x <= to_q16(rect[2]) && y <= to_q16(rect[3])
}

fn fountain_heal(g: &mut Game, state: &mut State) {
    let ticks = state.ticks;
    let w = &*g.w;
    let (team0, team1) = (w.team[0], w.team[1]);
    if state.peak.len() < w.n {
        state.peak.resize(w.n, 0);
        state.last_in.resize(w.n, None);
        state.healing.resize(w.n, 0);
    }
    let mut changed: Vec<(u8, usize, i32)> = Vec::new();
    for u in 0..w.n {
        let player = w.player[u];
        if w.alive[u] == 0 || player >= PLAYERS || is_structure(w, u) {
            continue;
        }
        state.peak[u] = state.peak[u].max(i64::from(w.hp[u]));
        let team = w.team[usize::from(player)];
        let rect = if team == team0 {
            Some(FOUNTAIN_RECT[0])
        } else if team == team1 {
            Some(FOUNTAIN_RECT[1])
        } else {
            None
        };
        let mut want = 0;
        if let Some(rect) = rect {
            if inside(rect, w.pos_x[u], w.pos_y[u]) {
                state.last_in[u] = Some(ticks);
            }
            if state.last_in[u].is_some_and(|last| ticks - last <= FOUNTAIN_GRACE) {
                want = (state.peak[u] * FOUNTAIN_PCT / (WHOLE * 100)).max(1) as i32;
            }
        }
        if state.healing[u] != want {
            state.healing[u] = want;
            changed.push((player, u, want));
        }
    }
    changed.sort_unstable();
    for (_, unit, hp_per_s) in changed {
        g.r.queued.push(Command::Healing { unit: unit as u32, hp_per_s });
    }
}

pub fn in_fountain(g: &Game, unit: usize) -> bool {
    g.r.m.protection.healing.get(unit).is_some_and(|&hp| hp > 0)
}

pub fn on_cast(g: &mut Game, caster: usize, ability: &str) {
    if ability != GLYPH_ABILITY {
        return;
    }
    let player = g.owner(caster);
    if player >= PLAYERS {
        return;
    }
    let team = g.team(player);
    let state = &mut g.r.m.protection;
    state.glyph.cast(&GLYPH, team, state.ticks);
}

pub(super) fn barracks_gold(kind: &str) -> Option<&'static str> {
    match kind {
        "barracks_melee" | "barracks_melee_scourge" => Some("barracks_melee_team_gold"),
        "barracks_ranged" | "barracks_ranged_scourge" => Some("barracks_ranged_team_gold"),
        _ => None,
    }
}

fn tower_tier(kind: &str) -> Option<i64> {
    match kind {
        "tower" => Some(1),
        "tower_t2" => Some(2),
        "tower_t3" => Some(3),
        "tower_t4" => Some(4),
        _ => None,
    }
}

pub fn on_died(g: &mut Game, d: &Death) {
    let kind = g.unit_kind(d.victim);
    if let Some(key) = barracks_gold(&kind) {
        let gold = g.rule(key);
        bounty::credit_enemies(g, d.victim_player, gold);
    }
    let Some(tier) = tower_tier(&kind) else { return };
    if tier == 1 && d.victim_player < PLAYERS {
        let team = g.team(d.victim_player);
        g.r.m.protection.glyph.reset(team);
    }
    let Some(killer_player) = d.killer_player else { return };
    if d.killer.is_none_or(|killer| killer == d.victim) {
        return;
    }
    let mut gold = g.rule("tower_team_gold_base") + g.rule("tower_team_gold_per_tier") * tier;
    if !g.hostile(d.victim_player, killer_player) {
        gold = gold.div_euclid(2);
    }
    bounty::credit_enemies(g, d.victim_player, gold);
}

#[cfg(test)]
mod tests {
    use super::super::game::{Death, Game};
    use super::super::rules::MobaRules;
    use super::super::units::fixture;
    use super::super::{bounty, protection};
    use super::{in_fountain, on_cast, on_died, on_tick, GLYPH_ABILITY};

    fn covered(g: &Game, unit: usize) -> Option<u8> {
        g.r.m.protection.sent.get(unit).copied().flatten()
    }

    #[test]
    fn a_second_tower_is_untouchable_until_the_first_tower_of_its_lane_falls() {
        let mut w = fixture::loaded();
        let mut r = MobaRules::default();
        let (first, second) = (fixture::of_kind(&w, "tower", 0), fixture::of_kind(&w, "tower_t2", 0));
        let mut g = Game { w: &mut w, r: &mut r };
        on_tick(&mut g);
        assert_eq!(covered(&g, first[0]), Some(0));
        assert_eq!(covered(&g, second[0]), Some(100));
        g.w.alive[first[0]] = 0;
        on_tick(&mut g);
        assert_eq!(covered(&g, second[0]), Some(0));
        assert_eq!(covered(&g, second[1]), Some(100));
    }

    #[test]
    fn a_glyph_covers_the_casting_side_for_five_seconds_and_a_fallen_first_tower_restores_it() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        let (own, other) = (fixture::of_kind(&w, "tower", 0), fixture::of_kind(&w, "tower", 1));
        let mut g = Game { w: &mut w, r: &mut r };
        on_tick(&mut g);
        on_cast(&mut g, hero, GLYPH_ABILITY);
        on_tick(&mut g);
        assert_eq!(covered(&g, own[0]), Some(100));
        assert_eq!(covered(&g, other[0]), Some(0));
        for _ in 0..79 {
            on_tick(&mut g);
        }
        assert_eq!(covered(&g, own[0]), Some(0));
        on_cast(&mut g, hero, GLYPH_ABILITY);
        on_tick(&mut g);
        assert_eq!(covered(&g, own[0]), Some(0), "the glyph is on cooldown");
        let fallen = Death { victim: own[1], victim_player: 0, killer: None, killer_player: None, bounty: 0, killer_attributed: false };
        on_died(&mut g, &fallen);
        on_cast(&mut g, hero, GLYPH_ABILITY);
        on_tick(&mut g);
        assert_eq!(covered(&g, own[0]), Some(100));
    }

    #[test]
    fn a_fallen_tower_pays_every_enemy_hero_by_tier_and_half_when_denied() {
        let mut w = fixture::drafted(&[0, 1]);
        let mut r = MobaRules::default();
        let (ally, enemy) = (fixture::hero(&w, 0), fixture::hero(&w, 1));
        let (tower, barracks) = (fixture::of_kind(&w, "tower_t2", 0)[0], fixture::of_kind(&w, "barracks_melee", 0));
        let mut g = Game { w: &mut w, r: &mut r };
        let mut death = Death { victim: tower, victim_player: 0, killer: Some(enemy), killer_player: Some(1), bounty: 0, killer_attributed: true };
        on_died(&mut g, &death);
        assert_eq!(bounty::earned(&g, enemy), 200);
        death.killer = Some(ally);
        death.killer_player = Some(0);
        on_died(&mut g, &death);
        assert_eq!(bounty::earned(&g, enemy), 300);
        assert_eq!(bounty::earned(&g, ally), 0);
        if let Some(&victim) = barracks.first() {
            death.victim = victim;
            on_died(&mut g, &death);
            assert_eq!(bounty::earned(&g, enemy), 575);
        }
    }

    #[test]
    fn a_hero_in_its_own_fountain_heals_until_two_and_a_half_seconds_after_leaving() {
        let mut w = fixture::drafted(&[0]);
        let mut r = MobaRules::default();
        let hero = fixture::hero(&w, 0);
        w.pos_x[hero] = 50 * 65_536;
        w.pos_y[hero] = 270 * 65_536;
        let mut g = Game { w: &mut w, r: &mut r };
        for _ in 0..4 {
            on_tick(&mut g);
        }
        assert!(in_fountain(&g, hero));
        g.w.pos_x[hero] = 150 * 65_536;
        for _ in 0..40 {
            on_tick(&mut g);
        }
        assert!(protection::in_fountain(&g, hero));
        for _ in 0..4 {
            on_tick(&mut g);
        }
        assert!(!in_fountain(&g, hero));
    }
}
