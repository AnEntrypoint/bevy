use std::collections::BTreeMap;

use super::inventory::INV_SLOTS;
use super::world::{EngineWorld, ABILITY_SLOTS};

pub const DECIDE_EVERY: u32 = 2;
const CAST_EVERY: i64 = 16;
const CAST_REACH: f64 = 7.0;
const LAST_HIT_HP: f64 = 60.0;
const SHOP_REACH: f64 = 1.5;
const TILE: f64 = 65_536.0;
const NEUTRAL: u8 = 255;

fn cells(units: f64) -> f64 {
    units * 15.625 / 1000.0
}

const ENGAGE_HERO: f64 = 12.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Top,
    Mid,
    Bot,
}

const LANE_OF_SEAT: [Lane; 5] = [Lane::Top, Lane::Mid, Lane::Bot, Lane::Mid, Lane::Top];


const SHOPPING: [(usize, i32); 6] = [(2, 200), (6, 350), (0, 150), (1, 150), (7, 300), (10, 600)];
const HEAL_ITEM: &str = "flask";
const BLINK_ITEM: &str = "blink";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotCmd {
    Order { unit: usize, x: i32, y: i32 },
    Attack { unit: usize, target: usize },
    Cast { unit: usize, slot: u8, target: Option<usize> },
    UseItem { unit: usize, slot: u8, target: Option<usize>, x: i32, y: i32 },
    Buy { unit: usize, item: usize },
    SkillUp { unit: usize, slot: u8 },
}

pub trait BotWorld {
    fn unit_count(&self) -> usize;
    fn alive(&self, u: usize) -> bool;
    fn owner(&self, u: usize) -> u8;
    fn is_hero(&self, u: usize) -> bool;
    fn route_len(&self, player: u8, id: u8) -> usize;
    fn base_of(&self, player: u8) -> Option<(i32, i32)>;
    fn route_point(&self, player: u8, id: u8, step: usize) -> (i32, i32);
    fn hp(&self, u: usize) -> i32;
    fn position(&self, u: usize) -> (i32, i32);
    fn team(&self, player: u8) -> u8;
    fn xp(&self, u: usize) -> u32;
    fn xp_curve(&self) -> Vec<u32>;
    fn gold(&self, player: u8) -> i32;
    fn ready_item(&self, hero: usize, name: &str) -> Option<u8>;
    fn ready_abilities(&self, hero: usize) -> Vec<u8>;
    fn ability_slots(&self, hero: usize) -> Vec<u8>;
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
        (0..self.unit_count()).find(|&u| self.alive(u) && self.owner(u) == player && self.filter_bits(u) & 2048 != 0).map(|u| self.position(u))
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
            let kind = usize::try_from(self.inv_kind[at]).ok()?;
            let item = self.cat.items.get(kind)?;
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

#[derive(Clone, Debug)]
pub struct BotSeat {
    pub seat: u8,
    pub lane: Lane,
    pub shopped: usize,
    pub last_cast: i64,
    pub hero: Option<usize>,
    pub target: Option<usize>,
    pub retreating: bool,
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
            shopped: 0,
            last_cast: -CAST_EVERY,
            hero: None,
            target: None,
            retreating: false,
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
        f64::from(hp) * 100.0 / f64::from(*seen)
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
        units.iter().copied().filter(|&u| u != hero && w.alive(u) && Self::hostile(w, team, u)).collect()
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

    fn search_target(w: &dyn BotWorld, hero: usize, enemies: &[usize], hero_ok: bool) -> Option<usize> {
        let (mut hero_pick, mut hero_d) = (None, ENGAGE_HERO);
        let (mut weak_pick, mut weak_d) = (None, cells(1100.0));
        let (mut creep_pick, mut creep_d) = (None, cells(1100.0));
        for &u in enemies {
            let d = Self::dist_from(w, hero, u);
            if w.is_hero(u) {
                if hero_ok && d < hero_d {
                    hero_pick = Some(u);
                    hero_d = d;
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
        hero_pick.or(weak_pick).or(creep_pick)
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

    fn shop(&mut self, w: &dyn BotWorld, index: usize, hero: usize, player: u8, out: &mut Vec<BotCmd>) -> bool {
        let shopped = self.seats[index].shopped;
        let Some(&(item, cost)) = SHOPPING.get(shopped) else { return false };
        if w.gold(player) < cost {
            return false;
        }
        if let Some((sx, sy)) = w.base_of(player) {
            if Self::distance(w.position(hero), (sx, sy)) > SHOP_REACH {
                out.push(BotCmd::Order { unit: hero, x: sx, y: sy });
                return true;
            }
        }
        out.push(BotCmd::Buy { unit: hero, item });
        self.seats[index].shopped += 1;
        true
    }

    fn retreat(&mut self, w: &dyn BotWorld, hero: usize, player: u8, out: &mut Vec<BotCmd>) {
        let Some((fx, fy)) = w.base_of(player) else { return };
        self.stats.retreats += 1;
        out.push(BotCmd::Order { unit: hero, x: fx, y: fy });
    }

    fn walk_lane(&mut self, w: &dyn BotWorld, index: usize, hero: usize, team: u8, out: &mut Vec<BotCmd>) {
        let id: u8 = match self.seats[index].lane {
            Lane::Top => 1,
            Lane::Mid => 2,
            Lane::Bot => 3,
        };
        let n = w.route_len(team, id);
        if n == 0 {
            return;
        }
        let here = w.position(hero);
        let (mut near, mut near_d) = (0usize, f64::MAX);
        for step in 0..n {
            let d = Self::distance(here, w.route_point(team, id, step));
            if d < near_d {
                near = step;
                near_d = d;
            }
        }
        if near + 1 < n {
            let (x, y) = w.route_point(team, id, near + 1);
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
        self.seats[index].hero = hero;
        let Some(hero) = hero else {
            self.seats[index].retreating = false;
            self.seats[index].target = None;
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
            self.retreat(w, hero, player, out);
            return;
        }
        if self.shop(w, index, hero, player, out) {
            return;
        }

        let enemies = Self::hostile_list(w, team, units, hero);
        let mut target = self.seats[index].target;
        if let Some(t) = target {
            if !(w.alive(t) && Self::hostile(w, team, t)) {
                target = None;
            }
        }
        if let Some(t) = target {
            if self.disengage(w, hero, t) {
                self.seats[index].target = None;
                self.retreat(w, hero, player, out);
                return;
            }
            target = Some(self.retarget(w, hero, t, &enemies));
        }
        if target.is_none() {
            let hero_ok = self.may_engage(w, hero, &enemies);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lobby_seats_become_bot_seats_and_removal_drops_them() {
        let mut bots = Bots::default();
        bots.sync(&[0, 3]);
        assert!(bots.is_bot(0) && bots.is_bot(3));
        bots.sync(&[3]);
        assert!(!bots.is_bot(0) && bots.is_bot(3));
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

pub fn within_shop_reach(w: &dyn BotWorld, hero: usize, player: u8) -> bool {
    w.base_of(player).is_some_and(|base| tile_distance(w.position(hero), base) <= SHOP_REACH)
}

fn tile_distance(a: (i32, i32), b: (i32, i32)) -> f64 {
    let (dx, dy) = ((f64::from(a.0) - f64::from(b.0)) / TILE, (f64::from(a.1) - f64::from(b.1)) / TILE);
    (dx * dx + dy * dy).sqrt()
}
