use std::collections::BTreeMap;

use jayzee_engine::hits::HitRecord;

use super::game::{Game, NEUTRAL, PLAYERS, TICKS, WHOLE};
use super::hero_acronyms;

pub const FIGHT_SECONDS: i64 = 15;
const FIGHT_TICKS: i64 = FIGHT_SECONDS * TICKS;
const SHOW_TICKS: i64 = 8 * TICKS;
const MIN_DEATHS: usize = 2;
const HITS_KEPT: usize = 64;
const SOURCES_SHOWN: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    Unknown,
    Hero(String),
    Roshan,
    Structure,
    Summon,
    Neutral,
    Creep,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub who: Who,
    pub amount: i64,
}

#[derive(Clone, Debug)]
pub struct Fall {
    pub unit: usize,
    pub tick: i64,
    pub side: i64,
    pub victim: Who,
    pub killer: Who,
    pub hitters: Vec<Who>,
    pub sources: Vec<Source>,
    pub lost: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    pub gained: i64,
    pub lost: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SideFlow {
    pub side: i64,
    pub gained: i64,
    pub lost: i64,
    pub net: i64,
}

#[derive(Clone, Debug)]
pub struct Fight {
    pub id: u32,
    pub first: i64,
    pub deaths: Vec<Fall>,
    pub sides: BTreeMap<i64, Flow>,
    pub shown_until: i64,
}

#[derive(Clone, Copy)]
struct Hit {
    attacker: i32,
    dealt: i64,
    tick: i64,
}

#[derive(Default)]
struct Ring {
    next: usize,
    items: Vec<Hit>,
}

#[derive(Default)]
pub struct State {
    falls: BTreeMap<usize, Fall>,
    fight: Option<Fight>,
    visible: Option<u32>,
    visible_past: Option<Fight>,
    fights: u32,
    closed: Option<u32>,
    rings: BTreeMap<usize, Ring>,
}

impl State {
    pub fn forget_unit(&mut self, unit: usize) {
        let State { falls, fight: _, visible: _, visible_past: _, fights: _, closed: _, rings } = self;
        falls.remove(&unit);
        rings.remove(&unit);
        for hit in rings.values_mut().flat_map(|ring| &mut ring.items).filter(|hit| hit.attacker == unit as i32) {
            hit.attacker = -1;
        }
    }
}

impl State {
    pub fn teamfight(&self, now: i64) -> Option<&Fight> {
        let id = self.visible?;
        let fight = self.fight.iter().chain(&self.visible_past).find(|f| f.id == id)?;
        (now <= fight.shown_until && self.closed != Some(id)).then_some(fight)
    }

    pub fn close(&mut self, id: u32) {
        self.closed = Some(id);
    }

    pub fn last_death(&self, unit: usize) -> Option<&Fall> {
        self.falls.get(&unit)
    }
}

fn describe(g: &Game, unit: usize) -> Who {
    let kind = g.unit_kind(unit);
    if g.is_hero(unit) {
        return Who::Hero(hero_acronyms::shown(g.r.pack, &kind));
    }
    if kind == "roshan" {
        return Who::Roshan;
    }
    if g.is_structure(unit) {
        return Who::Structure;
    }
    if g.is_summoned(unit) {
        return Who::Summon;
    }
    if g.owner(unit) == NEUTRAL {
        return Who::Neutral;
    }
    Who::Creep
}

pub fn on_hit(g: &mut Game, hit: &HitRecord) {
    let tick = g.ticks();
    let ring = g.r.m.recap.rings.entry(hit.victim as usize).or_default();
    let item = Hit { attacker: hit.attacker, dealt: i64::from(hit.dealt), tick };
    if ring.items.len() < HITS_KEPT {
        ring.items.push(item);
    } else {
        ring.items[ring.next] = item;
    }
    ring.next = (ring.next + 1) % HITS_KEPT;
}

fn damage_sources(g: &Game, victim: usize, window: i64) -> Vec<Source> {
    let Some(ring) = g.r.m.recap.rings.get(&victim) else { return Vec::new() };
    let now = g.ticks();
    let mut raw: Vec<(i32, i64)> = Vec::new();
    for hit in ring.items.iter().filter(|h| now - h.tick <= window) {
        let key = hit.attacker.max(-1);
        match raw.iter_mut().find(|r| r.0 == key) {
            Some(row) => row.1 += hit.dealt,
            None => raw.push((key, hit.dealt)),
        }
    }
    raw.sort_by_key(|r| std::cmp::Reverse(r.1));
    raw.truncate(SOURCES_SHOWN);
    raw.into_iter()
        .map(|(key, dealt)| Source { who: usize::try_from(key).map_or(Who::Unknown, |u| describe(g, u)), amount: dealt.div_euclid(WHOLE) })
        .collect()
}

pub fn hero_died(g: &mut Game, victim: usize, killer: Option<usize>, _killer_player: Option<u8>, victim_player: u8, flow: &BTreeMap<u8, (i64, i64)>) {
    let now = g.ticks();
    let window = g.rule("kill_window_s") * TICKS;
    let fall = Fall {
        unit: victim,
        tick: now,
        side: g.team(victim_player),
        victim: describe(g, victim),
        killer: killer.filter(|&k| k != victim).map_or(Who::Unknown, |k| describe(g, k)),
        hitters: g.recent_hitters(victim, window).into_iter().map(|u| describe(g, u)).collect(),
        sources: damage_sources(g, victim, window),
        lost: flow.get(&victim_player).map_or(0, |f| f.1),
    };
    let sides: Vec<(i64, (i64, i64))> = (0..PLAYERS).filter_map(|p| flow.get(&p).map(|&row| (g.team(p), row))).collect();
    let state = &mut g.r.m.recap;
    state.falls.insert(victim, fall.clone());
    if state.fight.as_ref().is_none_or(|f| now - f.first > FIGHT_TICKS) {
        state.fights += 1;
        let next = Fight { id: state.fights, first: now, deaths: Vec::new(), sides: BTreeMap::new(), shown_until: now };
        let past = state.fight.replace(next);
        if past.as_ref().is_some_and(|f| state.visible == Some(f.id)) {
            state.visible_past = past;
        }
    }
    let Some(fight) = state.fight.as_mut() else { return };
    fight.deaths.push(fall);
    fight.shown_until = now + SHOW_TICKS;
    if fight.deaths.len() >= MIN_DEATHS {
        state.visible = Some(fight.id);
    }
    for (side, (gained, lost)) in sides {
        let total = fight.sides.entry(side).or_default();
        total.gained += gained;
        total.lost += lost;
    }
}

pub fn sides(fight: &Fight) -> Vec<SideFlow> {
    fight.sides.iter().map(|(&side, f)| SideFlow { side, gained: f.gained, lost: f.lost, net: f.gained - f.lost }).collect()
}

pub fn swing(fight: &Fight) -> Option<(i64, i64)> {
    let net = |side: i64| fight.sides.get(&side).map_or(0, |f| f.gained - f.lost);
    match net(0) - net(1) {
        0 => None,
        diff if diff > 0 => Some((0, diff)),
        diff => Some((1, -diff)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::moba::stats::fixture;

    fn hit(attacker: usize, victim: usize, whole: i32) -> HitRecord {
        HitRecord { attacker: attacker as i32, victim: victim as u32, dealt: whole * 65_536, attack: true }
    }

    #[test]
    fn a_death_names_its_three_largest_damage_sources_largest_first() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (killer, victim) = (fixture::hero(g, 0), fixture::hero(g, 1));
        let (x, y) = g.position(killer);
        let creep = g.spawn(0, "creep", x, y).expect("a creep");
        on_hit(g, &hit(creep, victim, 30));
        on_hit(g, &hit(killer, victim, 50));
        on_hit(g, &hit(creep, victim, 10));
        on_hit(g, &HitRecord { attacker: -1, ..hit(0, victim, 5) });
        hero_died(g, victim, Some(killer), Some(0), 1, &BTreeMap::new());
        let fall = g.r.m.recap.last_death(victim).expect("a recap");
        assert_eq!(fall.sources.iter().map(|s| s.amount).collect::<Vec<_>>(), [50, 40, 5]);
        assert!(matches!(fall.sources[0].who, Who::Hero(_)));
        assert_eq!((&fall.sources[1].who, &fall.sources[2].who), (&Who::Creep, &Who::Unknown));
    }

    #[test]
    fn the_second_death_within_the_window_opens_a_team_fight_with_its_gold_swing() {
        let (mut w, mut r) = fixture::world(&[0, 1]);
        let g = &mut Game { w: &mut w, r: &mut r };
        let (a, b) = (fixture::hero(g, 0), fixture::hero(g, 1));
        let now = g.ticks();
        hero_died(g, b, Some(a), Some(0), 1, &BTreeMap::from([(0, (300, 0)), (1, (0, 100))]));
        assert!(g.r.m.recap.teamfight(now).is_none());
        hero_died(g, a, Some(b), Some(1), 0, &BTreeMap::from([(1, (50, 0))]));
        let fight = g.r.m.recap.teamfight(now).expect("a fight");
        assert_eq!((fight.deaths.len(), sides(fight).len(), swing(fight)), (2, 2, Some((g.team(0), 350))));
        assert!(g.r.m.recap.teamfight(now + SHOW_TICKS + 1).is_none());
        g.r.m.recap.close(1);
        assert!(g.r.m.recap.teamfight(now).is_none());
    }
}
