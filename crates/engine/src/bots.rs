use std::collections::BTreeMap;

use super::api_items::claimable_pool;
use super::combat::strike::is_structure;
use super::inventory::{item_def, item_kind, INV_SLOTS, MAIN_SLOTS, STASH_SLOTS};
use super::native_hooks::visible_to;
use super::orders::dispatch::attack_is_legal;
use super::world::{EngineWorld, ABILITY_SLOTS};

pub const DECIDE_EVERY: u32 = 2;
const CAST_EVERY: i64 = 16;
const CAST_REACH: f64 = 7.0;
const LAST_HIT_HP: f64 = 60.0;
const HOME_REACH: f64 = 4.0;
const TILE: f64 = 65_536.0;
const NEUTRAL: u8 = 255;

fn cells(units: f64) -> f64 {
    units * 15.625 / 1000.0
}

const ENGAGE_HERO: f64 = 12.5;
const NEUTRAL_REACH: f64 = 5.0;
const DIVE_LEVEL: u32 = 6;
const TOWER_MARGIN: f64 = 1.5;
const TOWER_BAIT: usize = 2;
const BEHIND_TOWER: f64 = 7.0;
const BEHIND_WAVE: f64 = 3.0;
const HOLD_STEP: f64 = 4.0;
const PAST_THE_HOLD: f64 = 16.0;
const AT_THE_STAND: f64 = 2.0;
const TOWER_ASIDE: f64 = 14.0;
const WAVE_ASIDE: f64 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Top,
    Mid,
    Bot,
}

const LANE_OF_SEAT: [Lane; 5] = [Lane::Top, Lane::Mid, Lane::Bot, Lane::Mid, Lane::Top];

const HEAL_ITEM: &str = "flask";
const BLINK_ITEM: &str = "blink";
const OUTGROWN_ITEM: &str = "bracer";
pub const SHOPPING: [&str; 7] = ["boots", HEAL_ITEM, OUTGROWN_ITEM, "phase_boots", HEAL_ITEM, BLINK_ITEM, "black_king_bar"];
pub static LATE_SHOPPING: [[&str; 3]; 4] = [
    ["sange_and_yasha", "abyssal_blade", "satanic"],
    ["sange_and_yasha", "monkey_king_bar", "greater_crit"],
    ["ultimate_scepter", "bloodthorn", "octarine_core"],
    ["sange_and_yasha", "ultimate_scepter", "abyssal_blade"],
];
pub static LUXURY_SHOPPING: [[[&str; 2]; 2]; 4] = [
    [[BLINK_ITEM, "heart"], ["sange_and_yasha", "assault"]],
    [[BLINK_ITEM, "butterfly"], ["sange_and_yasha", "satanic"]],
    [[BLINK_ITEM, "sheepstick"], ["black_king_bar", "shivas_guard"]],
    [[BLINK_ITEM, "heart"], ["sange_and_yasha", "butterfly"]],
];
const ASKS_PER_ITEM: u32 = 8;
const PART_TRIP_GOLD: i32 = 2000;
const HOME_SHOP: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotCmd {
    Order { unit: usize, x: i32, y: i32 },
    Attack { unit: usize, target: usize },
    Cast { unit: usize, slot: u8, target: Option<usize> },
    UseItem { unit: usize, slot: u8, target: Option<usize>, x: i32, y: i32 },
    Buy { unit: usize, item: usize },
    Sell { unit: usize, slot: u8 },
    SkillUp { unit: usize, slot: u8 },
}

pub trait BotWorld {
    fn unit_count(&self) -> usize;
    fn alive(&self, u: usize) -> bool;
    fn owner(&self, u: usize) -> u8;
    fn is_hero(&self, u: usize) -> bool;
    fn route_len(&self, player: u8, id: u8) -> usize;
    fn base_of(&self, player: u8) -> Option<(i32, i32)>;
    fn home_of(&self, player: u8) -> Option<(i32, i32)>;
    fn priced_item(&self, name: &str) -> Option<(usize, i32)>;
    fn holds(&self, hero: usize, item: usize) -> bool;
    fn price_left(&self, hero: usize, item: usize) -> i32;
    fn part_for(&self, hero: usize, item: usize, gold: i32) -> Option<usize>;
    fn has_room(&self, hero: usize, item: usize) -> bool;
    fn stash_has_room(&self, hero: usize) -> bool;
    fn late_items(&self, hero: usize) -> &'static [&'static str];
    fn luxury_items(&self, hero: usize) -> &'static [[&'static str; 2]];
    fn may_attack(&self, hero: usize, target: usize) -> bool;
    fn route_point(&self, player: u8, id: u8, step: usize) -> (i32, i32);
    fn hp(&self, u: usize) -> i32;
    fn full_hp(&self, u: usize) -> i32;
    fn stands_still(&self, u: usize) -> bool;
    fn strike_reach(&self, u: usize) -> Option<f64>;
    fn position(&self, u: usize) -> (i32, i32);
    fn team(&self, player: u8) -> u8;
    fn xp(&self, u: usize) -> u32;
    fn xp_curve(&self) -> Vec<u32>;
    fn gold(&self, player: u8) -> i32;
    fn ready_item(&self, hero: usize, name: &str) -> Option<u8>;
    fn ready_abilities(&self, hero: usize) -> Vec<u8>;
    fn ability_slots(&self, hero: usize) -> Vec<u8>;
}

const FILTER_BUILDING: u32 = 2048;

fn base_unit(w: &EngineWorld, player: u8) -> Option<usize> {
    (0..w.n).find(|&u| w.alive[u] != 0 && w.player[u] == player && w.filter_bits(u) & FILTER_BUILDING != 0)
}

type Goods = Vec<(u32, u32)>;

fn claim(goods: &mut Goods, item: usize) -> bool {
    let held = goods.iter_mut().find(|(kind, count)| *kind == item_kind(item) && *count > 0);
    held.map(|held| held.1 -= 1).is_some()
}

fn parts_of(w: &EngineWorld, item: usize) -> impl Iterator<Item = usize> + use<> {
    let known = w.cat.items.len();
    w.cat.items[item].components.into_iter().map(usize::from).filter(move |&part| part < known)
}

fn value_held(w: &EngineWorld, goods: &mut Goods, item: usize) -> i32 {
    parts_of(w, item).map(|part| if claim(goods, part) { w.cat.items[part].cost } else { value_held(w, goods, part) }).sum()
}

fn missing_part(w: &EngineWorld, goods: &mut Goods, item: usize, gold: i32) -> Option<usize> {
    for part in parts_of(w, item) {
        if claim(goods, part) {
            continue;
        }
        let def = &w.cat.items[part];
        if def.tags & HOME_SHOP != 0 && def.cost - value_held(w, &mut goods.clone(), part) <= gold {
            return Some(part);
        }
        if let Some(found) = missing_part(w, goods, part, gold) {
            return Some(found);
        }
    }
    None
}

impl BotWorld for EngineWorld {
    fn unit_count(&self) -> usize {
        self.n
    }

    fn alive(&self, u: usize) -> bool {
        self.alive[u] != 0
    }

    fn owner(&self, u: usize) -> u8 {
        self.player[u]
    }

    fn is_hero(&self, u: usize) -> bool {
        self.is_attributed(u)
    }

    fn base_of(&self, player: u8) -> Option<(i32, i32)> {
        base_unit(self, player).map(|u| self.position(u))
    }

    fn home_of(&self, player: u8) -> Option<(i32, i32)> {
        self.cat.starts.iter().find(|start| start.player == player).map(|start| (start.x, start.y)).or_else(|| self.base_of(player))
    }

    fn priced_item(&self, name: &str) -> Option<(usize, i32)> {
        self.cat.item_index(name).map(|item| (item, self.cat.items[item].cost))
    }

    fn holds(&self, hero: usize, item: usize) -> bool {
        (hero * INV_SLOTS..(hero + 1) * INV_SLOTS).any(|at| self.inv_count[at] > 0 && self.inv_kind[at] == item_kind(item))
    }

    fn has_room(&self, hero: usize, item: usize) -> bool {
        let parts = &self.cat.items[item].components;
        (hero * INV_SLOTS..hero * INV_SLOTS + MAIN_SLOTS).any(|at| self.inv_count[at] == 0 || parts.iter().any(|&part| self.inv_kind[at] == item_kind(usize::from(part))))
    }

    fn price_left(&self, hero: usize, item: usize) -> i32 {
        self.cat.items[item].cost - value_held(self, &mut claimable_pool(self, hero), item)
    }

    fn part_for(&self, hero: usize, item: usize, gold: i32) -> Option<usize> {
        missing_part(self, &mut claimable_pool(self, hero), item, gold)
    }

    fn stash_has_room(&self, hero: usize) -> bool {
        (hero * INV_SLOTS..hero * INV_SLOTS + STASH_SLOTS).any(|at| self.stash_count[at] == 0)
    }

    fn late_items(&self, hero: usize) -> &'static [&'static str] {
        LATE_SHOPPING.get(primary_of(self, hero)).unwrap_or(&LATE_SHOPPING[LATE_SHOPPING.len() - 1])
    }

    fn luxury_items(&self, hero: usize) -> &'static [[&'static str; 2]] {
        LUXURY_SHOPPING.get(primary_of(self, hero)).unwrap_or(&LUXURY_SHOPPING[LUXURY_SHOPPING.len() - 1])
    }

    fn may_attack(&self, hero: usize, target: usize) -> bool {
        attack_is_legal(self, hero, target, |w| visible_to(w, w.player[hero], target))
    }

    fn route_len(&self, player: u8, id: u8) -> usize {
        crate::waypoints::route_len(&self.cat.routes, player, id)
    }

    fn route_point(&self, player: u8, id: u8, step: usize) -> (i32, i32) {
        crate::waypoints::route_point(&self.cat.routes, player, id, step)
    }

    fn hp(&self, u: usize) -> i32 {
        self.hp[u]
    }

    fn full_hp(&self, u: usize) -> i32 {
        self.hp_max[u]
    }

    fn stands_still(&self, u: usize) -> bool {
        is_structure(self, u)
    }

    fn strike_reach(&self, u: usize) -> Option<f64> {
        (self.damage[u] > 0).then(|| f64::from(self.range_q[u]) / TILE)
    }

    fn position(&self, u: usize) -> (i32, i32) {
        (self.pos_x[u], self.pos_y[u])
    }

    fn team(&self, player: u8) -> u8 {
        self.team.get(usize::from(player)).copied().unwrap_or(0)
    }

    fn xp(&self, u: usize) -> u32 {
        self.xp_total[u]
    }

    fn xp_curve(&self) -> Vec<u32> {
        self.xp_curve.clone()
    }

    fn gold(&self, player: u8) -> i32 {
        EngineWorld::gold(self, player)
    }

    fn ready_item(&self, hero: usize, name: &str) -> Option<u8> {
        (0..INV_SLOTS).find_map(|slot| {
            let at = hero * INV_SLOTS + slot;
            let item = item_def(self, self.inv_kind[at])?;
            (self.inv_count[at] > 0 && self.item_cd[at] == 0 && self.cat.name(item.name) == name).then_some(slot as u8)
        })
    }

    fn ability_slots(&self, hero: usize) -> Vec<u8> {
        (0..ABILITY_SLOTS)
            .filter(|&slot| self.abil_idx[hero * ABILITY_SLOTS + slot] >= 0)
            .map(|slot| slot as u8)
            .collect()
    }

    fn ready_abilities(&self, hero: usize) -> Vec<u8> {
        (0..ABILITY_SLOTS)
            .filter(|&slot| self.abil_idx[hero * ABILITY_SLOTS + slot] >= 0 && self.abil_cd[hero * ABILITY_SLOTS + slot] == 0)
            .map(|slot| slot as u8)
            .collect()
    }
}

fn primary_of(w: &EngineWorld, hero: usize) -> usize {
    w.attributed.kind_def(w.type_of[hero]).map_or(usize::MAX, |def| usize::from(def.primary))
}

struct Road {
    points: Vec<(f64, f64)>,
    starts: Vec<f64>,
}

impl Road {
    fn through(stops: impl Iterator<Item = (i32, i32)>) -> Option<Road> {
        let points: Vec<(f64, f64)> = stops.map(whole_cells).collect();
        if points.len() < 2 {
            return None;
        }
        let mut starts = vec![0.0];
        for pair in points.windows(2) {
            starts.push(starts[starts.len() - 1] + (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1));
        }
        Some(Road { points, starts })
    }

    fn length(&self) -> f64 {
        self.starts[self.starts.len() - 1]
    }

    fn place(&self, at: (i32, i32)) -> (f64, f64) {
        let (x, y) = whole_cells(at);
        let (mut along, mut aside) = (0.0, f64::MAX);
        for (leg, pair) in self.points.windows(2).enumerate() {
            let (dx, dy) = (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1);
            let len2 = dx * dx + dy * dy;
            let part = if len2 > 0.0 { (((x - pair[0].0) * dx + (y - pair[0].1) * dy) / len2).clamp(0.0, 1.0) } else { 0.0 };
            let off = (x - pair[0].0 - dx * part).hypot(y - pair[0].1 - dy * part);
            if off < aside {
                along = self.starts[leg] + len2.sqrt() * part;
                aside = off;
            }
        }
        (along, aside)
    }

    fn point(&self, along: f64) -> (i32, i32) {
        let last = self.points.len() - 2;
        let leg = (0..last).find(|&leg| along < self.starts[leg + 1]).unwrap_or(last);
        let (from, to) = (self.points[leg], self.points[leg + 1]);
        let len = self.starts[leg + 1] - self.starts[leg];
        let part = if len > 0.0 { ((along - self.starts[leg]) / len).clamp(0.0, 1.0) } else { 0.0 };
        (((from.0 + (to.0 - from.0) * part) * TILE) as i32, ((from.1 + (to.1 - from.1) * part) * TILE) as i32)
    }
}

struct Stand {
    road: Road,
    hold: f64,
}

struct Tower {
    at: (i32, i32),
    reach: f64,
}

fn covered(towers: &[Tower], at: (i32, i32)) -> bool {
    towers.iter().any(|tower| tile_distance(tower.at, at) <= tower.reach)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Dead,
    GoingHomeToHeal,
    Healing,
    GoingToShop,
    Buying,
    Fighting,
    WalkingLane,
    WaitingInLane,
}

#[derive(Clone, Debug)]
pub struct BotSeat {
    pub seat: u8,
    pub lane: Lane,
    pub leg: Option<usize>,
    pub shopped: usize,
    pub asks: u32,
    pub part_asked: Option<(usize, u32)>,
    pub last_cast: i64,
    pub hero: Option<usize>,
    pub target: Option<usize>,
    pub retreating: bool,
    pub decision: Decision,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BotStats {
    pub walks: u32,
    pub retreats: u32,
    pub attacks: u32,
    pub blinks: u32,
    pub helps: u32,
    pub heals: u32,
}

#[derive(Default, bevy::prelude::Resource)]
pub struct Bots {
    pub seats: Vec<BotSeat>,
    pub max_hp_seen: BTreeMap<usize, i32>,
    pub stats: BotStats,
}

impl Bots {
    pub fn is_bot(&self, player: u8) -> bool {
        self.seats.iter().any(|b| b.seat == player)
    }

    pub fn seat(&mut self, player: u8) -> bool {
        if self.is_bot(player) {
            return false;
        }
        self.seats.push(BotSeat {
            seat: player,
            lane: LANE_OF_SEAT[usize::from(player) % LANE_OF_SEAT.len()],
            leg: None,
            shopped: 0,
            asks: 0,
            part_asked: None,
            last_cast: -CAST_EVERY,
            hero: None,
            target: None,
            retreating: false,
            decision: Decision::Dead,
        });
        true
    }

    pub fn remove(&mut self, player: u8) -> bool {
        let before = self.seats.len();
        self.seats.retain(|b| b.seat != player);
        self.seats.len() != before
    }

    pub fn sync(&mut self, bot_seats: &[u8]) {
        let stale: Vec<u8> = self.seats.iter().map(|b| b.seat).filter(|s| !bot_seats.contains(s)).collect();
        for s in stale {
            self.remove(s);
        }
        for &s in bot_seats {
            self.seat(s);
        }
    }

    pub fn tick(&mut self, w: &dyn BotWorld, ticks: u32) -> Vec<BotCmd> {
        let mut out = Vec::new();
        let mut units: Option<Vec<usize>> = None;
        for index in 0..self.seats.len() {
            if (u64::from(ticks) + index as u64 + 1) % u64::from(DECIDE_EVERY) == 0 {
                let all = units.get_or_insert_with(|| (0..w.unit_count()).filter(|&u| w.alive(u)).collect());
                let all = all.clone();
                self.think(w, index, &all, ticks, &mut out);
            }
        }
        out
    }

    fn hp_pct(&mut self, w: &dyn BotWorld, u: usize) -> f64 {
        let hp = w.hp(u);
        let seen = self.max_hp_seen.entry(u).or_insert(0);
        if *seen < hp {
            *seen = hp;
        }
        let full = w.full_hp(u);
        f64::from(hp) * 100.0 / f64::from(if full > 0 { full } else { *seen })
    }

    fn whole_hp(w: &dyn BotWorld, u: usize) -> f64 {
        f64::from(w.hp(u)) / TILE
    }

    fn level(w: &dyn BotWorld, u: usize) -> u32 {
        let have = w.xp(u);
        w.xp_curve().iter().filter(|&&t| t <= have).count() as u32
    }

    fn distance(a: (i32, i32), b: (i32, i32)) -> f64 {
        tile_distance(a, b)
    }

    fn dist_from(w: &dyn BotWorld, hero: usize, u: usize) -> f64 {
        Self::distance(w.position(hero), w.position(u))
    }

    fn hostile(w: &dyn BotWorld, team: u8, u: usize) -> bool {
        let player = w.owner(u);
        if player == NEUTRAL {
            return true;
        }
        w.team(player) != team
    }

    fn hostile_list(w: &dyn BotWorld, team: u8, units: &[usize], hero: usize) -> Vec<usize> {
        units.iter().copied().filter(|&u| u != hero && w.alive(u) && Self::hostile(w, team, u) && w.may_attack(hero, u)).collect()
    }

    fn ready_item(w: &dyn BotWorld, hero: usize, name: &str) -> Option<u8> {
        w.ready_item(hero, name)
    }

    fn may_engage(&mut self, w: &dyn BotWorld, hero: usize, enemies: &[usize]) -> bool {
        if Self::level(w, hero) <= 3 {
            return false;
        }
        if self.hp_pct(w, hero) <= 70.0 {
            return false;
        }
        let near = enemies.iter().filter(|&&u| Self::dist_from(w, hero, u) <= cells(750.0)).count();
        near <= 2
    }

    fn own_wave(w: &dyn BotWorld, team: u8, units: &[usize]) -> Vec<(i32, i32)> {
        units.iter().copied().filter(|&u| !w.is_hero(u) && !w.stands_still(u) && w.strike_reach(u).is_some() && !Self::hostile(w, team, u)).map(|u| w.position(u)).collect()
    }

    fn unbaited_towers(w: &dyn BotWorld, team: u8, units: &[usize], wave: &[(i32, i32)]) -> Vec<Tower> {
        units
            .iter()
            .copied()
            .filter(|&u| w.stands_still(u) && Self::hostile(w, team, u))
            .filter_map(|u| w.strike_reach(u).map(|reach| (w.position(u), reach)))
            .filter(|&(at, reach)| wave.iter().filter(|&&creep| tile_distance(creep, at) <= reach).count() < TOWER_BAIT)
            .map(|(at, reach)| Tower { at, reach: reach + TOWER_MARGIN })
            .collect()
    }

    fn stand(&self, w: &dyn BotWorld, index: usize, team: u8, units: &[usize], wave: &[(i32, i32)], towers: &[Tower]) -> Option<Stand> {
        let seat = &self.seats[index];
        let id = route_of(seat.lane);
        let road = Road::through(w.home_of(seat.seat).into_iter().chain((0..w.route_len(team, id)).map(|step| w.route_point(team, id, step))))?;
        let within = |at: (i32, i32), aside: f64| Some(road.place(at)).filter(|&(_, off)| off <= aside).map(|(along, _)| along);
        let post = units
            .iter()
            .copied()
            .filter(|&u| w.stands_still(u) && w.strike_reach(u).is_some() && !Self::hostile(w, team, u))
            .filter_map(|u| within(w.position(u), TOWER_ASIDE))
            .fold(0.0, f64::max);
        let front = wave.iter().filter_map(|&creep| within(creep, WAVE_ASIDE)).fold(0.0, f64::max);
        let behind_wave = ((front - BEHIND_WAVE) / HOLD_STEP).floor() * HOLD_STEP;
        let wanted = (post - BEHIND_TOWER).max(behind_wave).clamp(0.0, road.length());
        let under_fire = (0..=wanted.floor() as u32).map(f64::from).find(|&along| covered(towers, road.point(along)));
        let hold = under_fire.map_or(wanted, |along| (along - 1.0).max(0.0));
        Some(Stand { road, hold })
    }

    fn worth_fighting(&mut self, w: &dyn BotWorld, hero: usize, u: usize, stand: Option<&Stand>, towers: &[Tower]) -> bool {
        if w.is_hero(u) {
            return !self.disengage(w, hero, u) && (Self::level(w, hero) >= DIVE_LEVEL || !covered(towers, w.position(u)));
        }
        if covered(towers, w.position(u)) {
            return false;
        }
        if w.owner(u) == NEUTRAL {
            return Self::dist_from(w, hero, u) <= NEUTRAL_REACH;
        }
        stand.is_none_or(|stand| stand.road.place(w.position(u)).0 <= stand.hold + PAST_THE_HOLD)
    }

    fn search_target(w: &dyn BotWorld, hero: usize, enemies: &[usize], hero_ok: bool) -> Option<usize> {
        let (mut hero_pick, mut hero_d) = (None, ENGAGE_HERO);
        let (mut weak_pick, mut weak_d) = (None, cells(1100.0));
        let (mut creep_pick, mut creep_d) = (None, cells(1100.0));
        let (mut wall_pick, mut wall_d) = (None, cells(1100.0));
        for &u in enemies {
            let d = Self::dist_from(w, hero, u);
            if w.is_hero(u) {
                if hero_ok && d < hero_d {
                    hero_pick = Some(u);
                    hero_d = d;
                }
            } else if w.stands_still(u) {
                if d < wall_d {
                    wall_pick = Some(u);
                    wall_d = d;
                }
            } else if d < cells(1100.0) {
                let hp = Self::whole_hp(w, u);
                if hp > 0.0 && hp <= LAST_HIT_HP && d < weak_d {
                    weak_pick = Some(u);
                    weak_d = d;
                }
                if d < creep_d {
                    creep_pick = Some(u);
                    creep_d = d;
                }
            }
        }
        hero_pick.or(weak_pick).or(creep_pick).or(wall_pick)
    }

    fn retarget(&mut self, w: &dyn BotWorld, hero: usize, target: usize, enemies: &[usize]) -> usize {
        let tpct = self.hp_pct(w, target);
        let search = w.is_hero(target) && tpct > 50.0;
        let range = if search { cells(700.0) } else { cells(600.0) };
        let target_hp = Self::whole_hp(w, target);
        let (mut best, mut best_hp) = (target, target_hp);
        for &u in enemies {
            if u != target && Self::dist_from(w, hero, u) < range {
                let hp = Self::whole_hp(w, u);
                let wins = if tpct > 50.0 {
                    hp + 20.0 * f64::from(Self::level(w, u)) < target_hp
                } else {
                    hp < target_hp
                };
                if wins && hp < best_hp {
                    best = u;
                    best_hp = hp;
                }
            }
        }
        best
    }

    fn disengage(&mut self, w: &dyn BotWorld, hero: usize, target: usize) -> bool {
        if !w.is_hero(target) {
            return false;
        }
        let (far, gap) = if Self::level(w, hero) >= 6 { (cells(1500.0), 20.0) } else { (cells(750.0), -20.0) };
        Self::dist_from(w, hero, target) > far || self.hp_pct(w, hero) + gap < self.hp_pct(w, target)
    }

    fn alert(&mut self, w: &dyn BotWorld, bot_index: usize, team: u8, target: usize) {
        for other in 0..self.seats.len() {
            if other == bot_index {
                continue;
            }
            let Some(hero) = self.seats[other].hero else { continue };
            if w.alive(hero) && w.team(self.seats[other].seat) == team && Self::dist_from(w, hero, target) <= cells(1200.0) {
                self.seats[other].target = Some(target);
            }
        }
    }

    fn help_target(w: &dyn BotWorld, hero: usize, units: &[usize], team: u8, enemies: &[usize]) -> Option<usize> {
        let mut ally: Option<(usize, f64)> = None;
        for &u in units {
            if u != hero && w.is_hero(u) && w.alive(u) && !Self::hostile(w, team, u) && Self::dist_from(w, hero, u) <= cells(1100.0) {
                let hp = Self::whole_hp(w, u);
                if ally.is_none_or(|(_, best)| hp < best) {
                    ally = Some((u, hp));
                }
            }
        }
        let (ally, _) = ally?;
        let (mut pick, mut pick_d) = (None, ENGAGE_HERO);
        for &u in enemies {
            let d = Self::dist_from(w, ally, u);
            if d < pick_d {
                pick = Some(u);
                pick_d = d;
            }
        }
        pick
    }

    fn blink_to(&mut self, w: &dyn BotWorld, hero: usize, target: usize, out: &mut Vec<BotCmd>) -> bool {
        let Some(slot) = Self::ready_item(w, hero, BLINK_ITEM) else { return false };
        let (hx, hy) = w.position(hero);
        let (tx, ty) = w.position(target);
        let (dx, dy) = (f64::from(tx) - f64::from(hx), f64::from(ty) - f64::from(hy));
        let len = (dx * dx + dy * dy).sqrt();
        if len == 0.0 {
            return false;
        }
        let px = f64::from(tx) - dx / len * cells(500.0) * TILE;
        let py = f64::from(ty) - dy / len * cells(500.0) * TILE;
        out.push(BotCmd::UseItem { unit: hero, slot, target: None, x: px.floor() as i32, y: py.floor() as i32 });
        self.stats.blinks += 1;
        true
    }

    fn heal(&mut self, w: &dyn BotWorld, hero: usize, out: &mut Vec<BotCmd>) -> bool {
        if self.hp_pct(w, hero) >= 50.0 {
            return false;
        }
        let Some(slot) = Self::ready_item(w, hero, HEAL_ITEM) else { return false };
        out.push(BotCmd::UseItem { unit: hero, slot, target: Some(hero), x: 0, y: 0 });
        self.stats.heals += 1;
        true
    }

    fn learn_skills(w: &dyn BotWorld, hero: usize, out: &mut Vec<BotCmd>) {
        for slot in w.ability_slots(hero) {
            out.push(BotCmd::SkillUp { unit: hero, slot });
        }
    }

    fn cast_ready(&mut self, w: &dyn BotWorld, index: usize, hero: usize, target: usize, ticks: u32, out: &mut Vec<BotCmd>) {
        let ticks = i64::from(ticks);
        if ticks - self.seats[index].last_cast < CAST_EVERY {
            return;
        }
        self.seats[index].last_cast = ticks;
        if let Some(&slot) = w.ready_abilities(hero).first() {
            out.push(BotCmd::Cast { unit: hero, slot, target: Some(target) });
        }
    }

    pub fn wanted(w: &dyn BotWorld, hero: usize, at: usize) -> Option<&'static str> {
        let luxuries = w.luxury_items(hero).iter().map(|[_, bought]| bought);
        SHOPPING.iter().chain(w.late_items(hero)).chain(luxuries).nth(at).copied()
    }

    fn replaced_by(w: &dyn BotWorld, hero: usize, at: usize) -> Option<&'static str> {
        let luxury = at.checked_sub(SHOPPING.len() + w.late_items(hero).len())?;
        w.luxury_items(hero).get(luxury).map(|&[given_up, _]| given_up)
    }

    fn trip_price(w: &dyn BotWorld, hero: usize, shopped: usize) -> Option<i32> {
        let mut price = 0;
        for name in (shopped..).map_while(|at| Self::wanted(w, hero, at)) {
            let Some((item, _)) = w.priced_item(name).filter(|&(item, _)| !w.holds(hero, item)) else { continue };
            price += w.price_left(hero, item);
            if name != HEAL_ITEM {
                return Some(price);
            }
        }
        None
    }

    fn shop(&mut self, w: &dyn BotWorld, index: usize, hero: usize, player: u8, out: &mut Vec<BotCmd>) -> bool {
        let seat = &mut self.seats[index];
        let Some(name) = Self::wanted(w, hero, seat.shopped) else { return false };
        let replaced = Self::replaced_by(w, hero, seat.shopped);
        let given_up = replaced.and_then(|old| w.priced_item(old)).filter(|&(old, _)| w.holds(hero, old));
        let Some((item, _)) = w.priced_item(name).filter(|&(item, _)| {
            seat.asks < ASKS_PER_ITEM && !w.holds(hero, item) && (replaced.is_none() || given_up.is_some() || w.has_room(hero, item))
        }) else {
            seat.shopped += 1;
            seat.asks = 0;
            seat.part_asked = None;
            return false;
        };
        let resale = given_up.filter(|_| !w.has_room(hero, item)).map_or(0, |(_, cost)| cost / 2);
        let gold = w.gold(player) + resale;
        let whole = gold >= w.price_left(hero, item);
        if replaced.is_some() && !whole {
            return false;
        }
        let refused = seat.part_asked.filter(|&(_, asks)| asks >= ASKS_PER_ITEM).map(|(part, _)| part);
        let goods = if whole { Some(item) } else { w.part_for(hero, item, gold).filter(|&part| Some(part) != refused) };
        let Some(goods) = goods else { return false };
        let roomy = w.has_room(hero, goods) || (!whole && w.stash_has_room(hero));
        let outgrown = if roomy { None } else { Self::ready_item(w, hero, replaced.unwrap_or(OUTGROWN_ITEM)) };
        if outgrown.is_none() && !roomy {
            return false;
        }
        if let Some((x, y)) = w.home_of(player) {
            if !within_shop_reach(w, hero, player) {
                let enough = if whole { Self::trip_price(w, hero, seat.shopped) } else { Some(PART_TRIP_GOLD) };
                if enough.is_none_or(|price| gold < price) {
                    return false;
                }
                out.push(BotCmd::Order { unit: hero, x, y });
                return true;
            }
        }
        if whole {
            seat.asks += 1;
        } else if outgrown.is_none() {
            let before = seat.part_asked.filter(|&(part, _)| part == goods).map_or(0, |(_, asks)| asks);
            seat.part_asked = Some((goods, before + 1));
        }
        out.push(outgrown.map_or(BotCmd::Buy { unit: hero, item: goods }, |slot| BotCmd::Sell { unit: hero, slot }));
        true
    }

    fn retreat(&mut self, w: &dyn BotWorld, hero: usize, player: u8, out: &mut Vec<BotCmd>) {
        let Some((fx, fy)) = w.home_of(player) else { return };
        self.stats.retreats += 1;
        out.push(BotCmd::Order { unit: hero, x: fx, y: fy });
    }

    fn walk_lane(&mut self, w: &dyn BotWorld, index: usize, hero: usize, team: u8, out: &mut Vec<BotCmd>) {
        self.seats[index].decision = Decision::WalkingLane;
        let id = route_of(self.seats[index].lane);
        let n = w.route_len(team, id);
        if n == 0 {
            return;
        }
        let here = w.position(hero);
        let units: Vec<usize> = (0..w.unit_count()).filter(|&u| w.alive(u)).collect();
        let wave = Self::own_wave(w, team, &units);
        let towers = Self::unbaited_towers(w, team, &units, &wave);
        if let Some(stand) = self.stand(w, index, team, &units, &wave, &towers) {
            if stand.road.place(here).0 + HOLD_STEP >= stand.hold {
                let (x, y) = stand.road.point(stand.hold);
                self.seats[index].leg = None;
                if Self::distance(here, (x, y)) <= AT_THE_STAND {
                    self.seats[index].decision = Decision::WaitingInLane;
                }
                self.stats.walks += 1;
                out.push(BotCmd::Order { unit: hero, x, y });
                return;
            }
        }
        let (mut near, mut near_d) = (0usize, f64::MAX);
        for step in 0..n {
            let d = Self::distance(here, w.route_point(team, id, step));
            if d < near_d {
                near = step;
                near_d = d;
            }
        }
        let next = self.seats[index].leg.filter(|&leg| leg == near + 2).unwrap_or(near + 1);
        self.seats[index].leg = Some(next);
        if next < n {
            let (x, y) = w.route_point(team, id, next);
            self.stats.walks += 1;
            out.push(BotCmd::Order { unit: hero, x, y });
            return;
        }
        let player = self.seats[index].seat;
        if let Some((x, y)) = (0..16u8).filter(|&q| q != player && w.team(q) != w.team(player)).find_map(|q| w.base_of(q)) {
            self.stats.walks += 1;
            out.push(BotCmd::Order { unit: hero, x, y });
        }
    }

    fn think(&mut self, w: &dyn BotWorld, index: usize, units: &[usize], ticks: u32, out: &mut Vec<BotCmd>) {
        let player = self.seats[index].seat;
        let hero = units.iter().copied().find(|&u| w.is_hero(u) && w.owner(u) == player);
        let last_hero = std::mem::replace(&mut self.seats[index].hero, hero);
        let Some(hero) = hero else {
            if let Some(dead) = last_hero {
                self.max_hp_seen.remove(&dead);
            }
            self.seats[index].retreating = false;
            self.seats[index].target = None;
            self.seats[index].leg = None;
            self.seats[index].decision = Decision::Dead;
            return;
        };
        let team = w.team(player);
        Self::learn_skills(w, hero, out);
        self.heal(w, hero, out);

        let pct = self.hp_pct(w, hero);
        let hp = Self::whole_hp(w, hero);
        if self.seats[index].retreating && pct >= 0.8 * 100.0 {
            self.seats[index].retreating = false;
        }
        if !self.seats[index].retreating && pct < 40.0 && hp < 300.0 + 30.0 * f64::from(Self::level(w, hero)) {
            self.seats[index].retreating = true;
        }
        if self.seats[index].retreating {
            self.seats[index].target = None;
            self.seats[index].decision = if within_shop_reach(w, hero, player) { Decision::Healing } else { Decision::GoingHomeToHeal };
            self.retreat(w, hero, player, out);
            return;
        }
        if self.shop(w, index, hero, player, out) {
            self.seats[index].decision = if out.iter().any(|cmd| matches!(cmd, BotCmd::Buy { unit, .. } | BotCmd::Sell { unit, .. } if *unit == hero)) { Decision::Buying } else { Decision::GoingToShop };
            return;
        }

        let wave = Self::own_wave(w, team, units);
        let towers = Self::unbaited_towers(w, team, units, &wave);
        let stand = self.stand(w, index, team, units, &wave, &towers);
        let near = Self::hostile_list(w, team, units, hero);
        let mut enemies = near.clone();
        enemies.retain(|&u| self.worth_fighting(w, hero, u, stand.as_ref(), &towers));
        if Self::level(w, hero) < DIVE_LEVEL && covered(&towers, w.position(hero)) {
            enemies.clear();
        }
        let mut target = self.seats[index].target.filter(|t| enemies.contains(t));
        if let Some(t) = target {
            target = Some(self.retarget(w, hero, t, &enemies));
        }
        if target.is_none() {
            let hero_ok = self.may_engage(w, hero, &near);
            target = Self::search_target(w, hero, &enemies, hero_ok);
            if target.is_none() && hero_ok {
                target = Self::help_target(w, hero, units, team, &enemies);
                if target.is_some() {
                    self.stats.helps += 1;
                }
            }
        }
        let Some(target) = target else {
            self.seats[index].target = None;
            self.walk_lane(w, index, hero, team, out);
            return;
        };

        if Some(target) != self.seats[index].target {
            self.alert(w, index, team, target);
        }
        self.seats[index].target = Some(target);
        self.seats[index].decision = Decision::Fighting;
        let d = Self::dist_from(w, hero, target);
        if d >= cells(2000.0) && self.blink_to(w, hero, target, out) {
            return;
        }
        if d < CAST_REACH {
            self.cast_ready(w, index, hero, target, ticks, out);
        }
        self.stats.attacks += 1;
        out.push(BotCmd::Attack { unit: hero, target });
    }
}

fn route_of(lane: Lane) -> u8 {
    match lane {
        Lane::Top => 1,
        Lane::Mid => 2,
        Lane::Bot => 3,
    }
}

fn whole_cells(at: (i32, i32)) -> (f64, f64) {
    (f64::from(at.0) / TILE, f64::from(at.1) / TILE)
}

pub fn within_shop_reach(w: &dyn BotWorld, hero: usize, player: u8) -> bool {
    w.home_of(player).is_some_and(|home| tile_distance(w.position(hero), home) <= HOME_REACH)
}

fn tile_distance(a: (i32, i32), b: (i32, i32)) -> f64 {
    let (dx, dy) = ((f64::from(a.0) - f64::from(b.0)) / TILE, (f64::from(a.1) - f64::from(b.1)) / TILE);
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::load_native;
    use crate::seam::{Engine, ACT_BUY};

    #[test]
    fn the_lobby_seats_become_bot_seats_and_removal_drops_them() {
        let mut bots = Bots::default();
        bots.sync(&[0, 3]);
        assert!(bots.is_bot(0) && bots.is_bot(3));
        bots.sync(&[3]);
        assert!(!bots.is_bot(0) && bots.is_bot(3));
    }

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const SETTLE_TICKS: usize = 8;
    const WALK_HOME_TICKS: u32 = 960;

    fn seated() -> (EngineWorld, usize, Bots) {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        assert!(Engine::seat_hero(&mut w, 0, "antimage"));
        for _ in 0..SETTLE_TICKS {
            Engine::tick(&mut w, &[]).expect("tick");
        }
        let hero = (0..w.n).find(|&u| w.alive[u] != 0 && w.is_attributed(u) && w.player[u] == 0).expect("the seated hero");
        let mut bots = Bots::default();
        bots.sync(&[0]);
        (w, hero, bots)
    }

    #[test]
    fn a_held_flask_is_found_by_its_name() {
        let (mut w, hero, _) = seated();
        let flask = (0..w.cat.items.len()).find(|&item| w.cat.name(w.cat.items[item].name) == HEAL_ITEM).expect("the catalogue has a flask");
        assert_eq!(BotWorld::ready_item(&w, hero, HEAL_ITEM), None);
        assert!(w.grant_item(hero, flask, 1));
        let slot = BotWorld::ready_item(&w, hero, HEAL_ITEM).expect("the flask is ready");
        assert_eq!(w.inv_kind[hero * INV_SLOTS + usize::from(slot)], item_kind(flask));
    }

    #[test]
    fn every_item_a_bot_shops_for_is_in_the_catalogue_at_a_price() {
        let w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        let luxuries = LUXURY_SHOPPING.into_iter().flatten().flatten();
        for name in SHOPPING.into_iter().chain(LATE_SHOPPING.into_iter().flatten()).chain(luxuries) {
            let (item, cost) = w.priced_item(name).unwrap_or_else(|| panic!("{name} is not in the catalogue"));
            assert_eq!(w.cat.name(w.cat.items[item].name), name);
            assert!(cost > 0, "{name} costs nothing");
        }
    }

    #[test]
    fn every_seat_has_a_home_beside_the_shops() {
        let w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        for seat in 0..10 {
            assert!(w.home_of(seat).is_some(), "seat {seat} has nowhere to shop or to heal");
        }
    }

    #[test]
    fn a_bot_with_gold_walks_home_and_asks_for_an_item_until_it_holds_it() {
        let (mut w, hero, mut bots) = seated();
        let (item, cost) = w.priced_item(SHOPPING[0]).expect("the first item");
        let gold = w.gold(0);
        w.add_resources(0, cost - gold, 0);
        let home = w.home_of(0).expect("a home");
        let cell = |(x, y): (i32, i32)| (x / TILE as i32, y / TILE as i32);
        let (hx, hy) = cell(home);
        let clear = |&(dx, dy): &(i32, i32)| (0..=8).all(|step| (-1..=1).all(|a| (-1..=1).all(|b| w.grid.walkable(hx + dx * step + a, hy + dy * step + b))));
        let (dx, dy) = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)].into_iter().find(clear).expect("open ground beside the start");
        assert!(w.set_position(hero, home.0 + dx * 8 * TILE as i32, home.1 + dy * 8 * TILE as i32));
        assert!(!within_shop_reach(&w, hero, 0));
        let asked = (0..WALK_HOME_TICKS).any(|tick| {
            let orders = Engine::bot_orders(&mut w, &mut bots, tick);
            Engine::tick(&mut w, &orders).expect("tick");
            orders.iter().any(|order| order.kind == ACT_BUY && order.aux == item as i32)
        });
        assert!(asked && within_shop_reach(&w, hero, 0), "the hero stands at {:?}, its home at {home:?}", w.position(hero));
        assert_eq!(bots.seats[0].shopped, 0, "asking is not buying");
        assert!(w.grant_item(hero, item, 1));
        for tick in 0..2 * DECIDE_EVERY {
            bots.tick(&w, tick);
        }
        assert!(bots.seats[0].shopped >= 1, "a held item is crossed off");
    }

    #[test]
    fn a_bot_gives_up_an_item_that_nobody_sells_it() {
        let (mut w, _, mut bots) = seated();
        w.add_resources(0, 100_000, 0);
        let asks = (0..ASKS_PER_ITEM * DECIDE_EVERY).flat_map(|tick| bots.tick(&w, tick)).filter(|cmd| matches!(cmd, BotCmd::Buy { .. })).count();
        assert_eq!(asks as u32, ASKS_PER_ITEM);
        for tick in 0..DECIDE_EVERY {
            bots.tick(&w, tick);
        }
        assert_eq!(bots.seats[0].shopped, 1);
    }

    #[test]
    fn a_rich_bot_buys_on_and_trades_its_weakest_items_for_dearer_ones() {
        let (mut w, hero, mut bots) = seated();
        w.add_resources(0, 100_000, 0);
        let (mut bought, mut sold) = (Vec::new(), Vec::new());
        for tick in 0..200 * DECIDE_EVERY {
            for cmd in bots.tick(&w, tick) {
                match cmd {
                    BotCmd::Buy { item, .. } => {
                        for part in w.cat.items[item].components {
                            let held = (0..MAIN_SLOTS).find(|&slot| w.inv_kind[hero * INV_SLOTS + slot] == item_kind(usize::from(part)));
                            if let Some(slot) = held {
                                w.set_item_charges(hero, slot, 0).expect("a part is used up");
                            }
                        }
                        assert!(w.grant_item(hero, item, 1));
                        bought.push(w.cat.name(w.cat.items[item].name).to_owned());
                    }
                    BotCmd::Sell { slot, .. } => {
                        let at = hero * INV_SLOTS + usize::from(slot);
                        sold.push(w.cat.name(w.cat.items[w.inv_kind[at] as usize - 1].name).to_owned());
                        w.set_item_charges(hero, usize::from(slot), 0).expect("a sold item is gone");
                    }
                    _ => {}
                }
            }
            if bots.seats[0].shopped == SHOPPING.len() {
                if let Some(slot) = BotWorld::ready_item(&w, hero, HEAL_ITEM) {
                    w.set_item_charges(hero, usize::from(slot), 0).expect("a flask is drunk");
                }
            }
        }
        let late = w.late_items(hero);
        assert_eq!(late, LATE_SHOPPING[1], "antimage lives by agility");
        assert_eq!(sold, [OUTGROWN_ITEM, BLINK_ITEM, "sange_and_yasha"]);
        let dearest: Vec<&str> = w.luxury_items(hero).iter().map(|&[_, bought]| bought).collect();
        assert_eq!(bought[bought.len() - late.len() - dearest.len()..], *[late, dearest.as_slice()].concat());
        for name in ["phase_boots", "black_king_bar", late[1], late[2]].iter().chain(&dearest) {
            assert!(BotWorld::ready_item(&w, hero, name).is_some_and(|slot| usize::from(slot) < MAIN_SLOTS), "{name} is worn");
        }
    }

    const BLACK_KING_BAR_AT: usize = 6;

    fn purse(w: &mut EngineWorld, gold: i32) {
        let held = w.gold(0);
        w.add_resources(0, gold - held, 0);
    }

    fn asked_for(w: &EngineWorld, cmds: &[BotCmd]) -> Option<String> {
        cmds.iter().find_map(|cmd| if let BotCmd::Buy { item, .. } = *cmd { Some(w.cat.name(w.cat.items[item].name).to_owned()) } else { None })
    }

    #[test]
    fn a_bot_at_home_buys_an_expensive_item_part_by_part() {
        let (mut w, hero, mut bots) = seated();
        bots.seats[0].shopped = BLACK_KING_BAR_AT;
        let (bar, cost) = w.priced_item(SHOPPING[BLACK_KING_BAR_AT]).expect("the item");
        purse(&mut w, 900);
        assert_eq!(asked_for(&w, &bots.tick(&w, 1)), None, "no part is that cheap");
        let mut paid = 0;
        for (tick, (gold, part)) in [(1700, "mithril_hammer"), (1100, "ogre_axe")].into_iter().enumerate() {
            purse(&mut w, gold);
            assert_eq!(asked_for(&w, &bots.tick(&w, 3 + tick as u32 * DECIDE_EVERY)).as_deref(), Some(part));
            let (item, price) = w.priced_item(part).expect("the part");
            assert!(w.grant_item(hero, item, 1));
            paid += price;
            assert_eq!(w.price_left(hero, bar), cost - paid);
        }
        purse(&mut w, cost - paid - 1);
        assert_eq!(asked_for(&w, &bots.tick(&w, 7)), None);
        purse(&mut w, cost - paid);
        assert_eq!(asked_for(&w, &bots.tick(&w, 9)).as_deref(), Some(SHOPPING[BLACK_KING_BAR_AT]));
    }

    #[test]
    fn a_part_that_nobody_sells_is_given_up_and_the_bot_goes_on() {
        let (mut w, _, mut bots) = seated();
        bots.seats[0].shopped = BLACK_KING_BAR_AT;
        purse(&mut w, 1700);
        let asks = (0..4 * ASKS_PER_ITEM * DECIDE_EVERY).filter(|&tick| asked_for(&w, &bots.tick(&w, tick)).is_some()).count();
        assert_eq!(asks as u32, ASKS_PER_ITEM);
        assert_eq!(bots.seats[0].shopped, BLACK_KING_BAR_AT, "the whole item is still wanted");
        assert_ne!(bots.seats[0].decision, Decision::Buying);
    }

    #[test]
    fn two_thousand_gold_are_worth_a_walk_home_for_a_part() {
        let (mut w, _, mut bots) = left_alone_at(STUCK_AT);
        bots.seats[0].shopped = BLACK_KING_BAR_AT;
        purse(&mut w, PART_TRIP_GOLD - 1);
        assert_ne!(walk_of(&bots.tick(&w, 1)), w.home_of(0));
        purse(&mut w, PART_TRIP_GOLD);
        assert_eq!(walk_of(&bots.tick(&w, 3)), w.home_of(0));
    }

    #[test]
    fn no_late_item_asks_a_bot_to_save_more_than_its_last_step() {
        const MOST_SAVED: i32 = 3600;
        let (w, hero, _) = seated();
        for name in LATE_SHOPPING.into_iter().flatten() {
            let (item, cost) = w.priced_item(name).expect("the item");
            let mut goods = claimable_pool(&w, hero);
            let mut left = cost;
            while let Some(part) = missing_part(&w, &mut goods.clone(), item, MOST_SAVED) {
                goods.push((item_kind(part), 1));
                left = cost - value_held(&w, &mut goods.clone(), item);
            }
            assert!(left <= MOST_SAVED, "{name} still costs {left} when every part of the home shops is held");
        }
    }

    #[test]
    fn a_bot_attacks_only_what_its_side_sees_and_drops_a_target_it_loses() {
        let (mut w, hero, mut bots) = seated();
        let gold = w.gold(0);
        w.add_resources(0, -gold, 0);
        let creep = (0..w.n).find(|&u| w.alive[u] != 0 && w.player[u] == NEUTRAL && !visible_to(&w, 0, u)).expect("a neutral in the fog");
        let (x, y) = w.position(creep);
        assert!(w.set_position(hero, x + 3 * TILE as i32, y));
        let attacks = |cmds: &[BotCmd]| cmds.iter().any(|cmd| matches!(cmd, BotCmd::Attack { .. }));
        let walks = |cmds: &[BotCmd]| cmds.iter().any(|cmd| matches!(cmd, BotCmd::Order { .. }));
        w.set_fog(false);
        assert!(attacks(&bots.tick(&w, 1)), "a neutral in sight is attacked");
        assert!(bots.seats[0].target.is_some());
        w.set_fog(true);
        let blind = bots.tick(&w, 3);
        assert!(!attacks(&blind) && walks(&blind), "{blind:?}");
        assert_eq!(bots.seats[0].target, None);
    }

    #[test]
    fn a_bot_between_two_lane_points_keeps_the_leg_it_began() {
        const SEAT: u8 = 7;
        let (mut w, hero, mut bots) = seated();
        bots.sync(&[SEAT]);
        let team = BotWorld::team(&w, SEAT);
        let (before, after, goal) = (w.route_point(team, 3, 0), w.route_point(team, 3, 1), w.route_point(team, 3, 2));
        let middle = (before.1 + after.1) / 2;
        let mut walked = |y: i32| {
            assert!(w.set_position(hero, before.0, y));
            let mut out = Vec::new();
            bots.walk_lane(&w, 0, hero, team, &mut out);
            out
        };
        let onward = vec![BotCmd::Order { unit: hero, x: goal.0, y: goal.1 }];
        assert_eq!(walked(before.1), vec![BotCmd::Order { unit: hero, x: after.0, y: after.1 }]);
        assert_eq!(walked(middle + 2 * TILE as i32), onward);
        assert_eq!(walked(middle - 2 * TILE as i32), onward, "a step back past the middle does not turn the bot round");
    }

    #[test]
    fn a_hero_that_returns_with_less_health_than_before_its_death_does_not_retreat_for_ever() {
        let (mut w, hero, mut bots) = seated();
        let gold = w.gold(0);
        w.add_resources(0, -gold, 0);
        let full = w.hp[hero];
        w.hp[hero] = full * 4;
        bots.tick(&w, 1);
        assert_eq!(bots.max_hp_seen[&hero], full * 4);
        w.alive[hero] = 0;
        bots.tick(&w, 3);
        w.alive[hero] = 1;
        w.hp[hero] = full;
        bots.tick(&w, 5);
        assert!(!bots.seats[0].retreating, "full health reads as {} of {}", w.hp[hero], bots.max_hp_seen[&hero]);
    }

    const STUCK_AT: (i32, i32) = (82, 94);

    fn cell_point((x, y): (i32, i32)) -> (i32, i32) {
        (x * TILE as i32 + TILE as i32 / 2, y * TILE as i32 + TILE as i32 / 2)
    }

    fn left_alone_at(cell: (i32, i32)) -> (EngineWorld, usize, Bots) {
        let (mut w, hero, bots) = seated();
        let gold = w.gold(0);
        w.add_resources(0, -gold, 0);
        w.set_fog(false);
        let (x, y) = cell_point(cell);
        assert!(w.set_position(hero, x, y));
        (w, hero, bots)
    }

    fn first_tower(w: &EngineWorld, team: u8, x: f64) -> usize {
        (0..w.n).find(|&u| w.alive[u] != 0 && w.stands_still(u) && BotWorld::team(w, w.player[u]) == team && (f64::from(w.pos_x[u]) / TILE - x).abs() < 1.0).expect("a tower of the top lane")
    }

    fn own_creep_at(w: &mut EngineWorld, cell: (i32, i32)) {
        let creep = (0..w.n).find(|&u| w.alive[u] != 0 && w.player[u] == NEUTRAL && !w.stands_still(u) && w.damage[u] > 0).expect("a creep to enlist");
        w.set_owner(creep, 0).expect("the creep changes sides");
        let (x, y) = cell_point(cell);
        assert!(w.set_position(creep, x, y));
    }

    fn walk_of(cmds: &[BotCmd]) -> Option<(i32, i32)> {
        cmds.iter().find_map(|cmd| if let BotCmd::Order { x, y, .. } = *cmd { Some((x, y)) } else { None })
    }

    #[test]
    fn a_half_healthy_bot_without_its_wave_goes_to_its_own_tower_and_waits_there() {
        let (mut w, hero, mut bots) = left_alone_at(STUCK_AT);
        w.hp[hero] = w.hp_max[hero] / 100 * 53;
        let own = first_tower(&w, 0, 67.5);
        let enemy = first_tower(&w, 1, 89.5);
        let tower = (0..w.n).filter(|&u| w.alive[u] != 0 && w.stands_still(u) && w.player[u] == w.player[own] && (w.pos_x[u] - w.pos_x[own]).abs() < TILE as i32).min_by_key(|&u| w.pos_y[u]).expect("the foremost tower");
        let goal = walk_of(&bots.tick(&w, 1)).expect("the bot walks");
        assert!(tile_distance(goal, w.position(tower)) <= BEHIND_TOWER + 1.0, "{goal:?} is not beside its tower");
        assert!(tile_distance(goal, w.position(enemy)) > w.strike_reach(enemy).expect("a tower shoots"));
        assert!(w.set_position(hero, goal.0, goal.1));
        assert_eq!(bots.seats[0].decision, Decision::WalkingLane);
        for tick in [3, 5, 7] {
            assert_eq!(walk_of(&bots.tick(&w, tick)), Some(goal), "the bot waits where it was sent");
            assert_eq!(bots.seats[0].decision, Decision::WaitingInLane);
        }
    }

    #[test]
    fn a_bot_follows_its_wave_and_stays_behind_it() {
        let (mut w, hero, mut bots) = left_alone_at((67, 146));
        let waiting = walk_of(&bots.tick(&w, 1)).expect("the bot waits at its tower");
        own_creep_at(&mut w, (69, 106));
        let (x, y) = cell_point((69, 112));
        assert!(w.set_position(hero, x, y));
        let following = walk_of(&bots.tick(&w, 3)).expect("the bot follows");
        assert!(following.1 < waiting.1 && following.1 > 106 * TILE as i32, "{following:?} after {waiting:?}");
    }

    #[test]
    fn a_bot_strikes_an_enemy_tower_only_while_its_wave_draws_the_fire() {
        let (mut w, _, mut bots) = left_alone_at((76, 80));
        let tower = first_tower(&w, 1, 89.5);
        let strikes = |cmds: &[BotCmd]| cmds.iter().any(|cmd| matches!(cmd, BotCmd::Attack { target, .. } if *target == tower));
        assert!(!strikes(&bots.tick(&w, 1)), "a lone hero leaves the tower alone");
        own_creep_at(&mut w, (86, 77));
        own_creep_at(&mut w, (87, 77));
        assert!(strikes(&bots.tick(&w, 3)));
    }

    #[test]
    fn a_flask_alone_is_not_worth_a_walk_home() {
        let (mut w, _, mut bots) = left_alone_at(STUCK_AT);
        bots.seats[0].shopped = 1;
        let (_, flask) = w.priced_item(HEAL_ITEM).expect("a flask");
        let (_, bracer) = w.priced_item(SHOPPING[2]).expect("a bracer");
        w.add_resources(0, flask, 0);
        assert_ne!(walk_of(&bots.tick(&w, 1)), w.home_of(0));
        w.add_resources(0, bracer, 0);
        assert_eq!(walk_of(&bots.tick(&w, 3)), w.home_of(0));
    }

    #[test]
    fn a_hero_healed_to_its_present_full_health_stops_retreating_whatever_it_had_before() {
        let (mut w, hero, mut bots) = left_alone_at(STUCK_AT);
        let full = w.hp_max[hero];
        w.hp[hero] = full * 4;
        bots.tick(&w, 1);
        w.hp[hero] = full / 4;
        bots.tick(&w, 3);
        assert!(bots.seats[0].retreating);
        w.hp[hero] = full;
        bots.tick(&w, 5);
        assert!(!bots.seats[0].retreating);
    }

    #[test]
    fn seats_take_the_lane_of_their_seat_index() {
        let mut bots = Bots::default();
        bots.seat(2);
        assert_eq!(bots.seats[0].lane, Lane::Bot);
        bots.seat(5);
        assert_eq!(bots.seats[1].lane, Lane::Top);
    }
}
