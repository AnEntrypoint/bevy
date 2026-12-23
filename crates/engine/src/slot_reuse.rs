use std::collections::VecDeque;

use super::aggro::TICKS_PER_SECOND;
use super::combat::credit::HITTER_SLOTS;
use super::combat::swing::ORDERED;
use super::spell::{CHAIN_SLOTS, DOT_SLOTS, TMOD_SLOTS, ZONE_SLOTS};
use super::world::{EngineWorld, StrikeStamp, BUFF_SLOTS, HEALER_SLOTS, INV_SLOTS, MAX_PLAYERS, TALLY_NAMES};

pub const FREE_SLOTS_KEPT: usize = 128;
pub const REST_TICKS: u32 = 60 * TICKS_PER_SECOND;
const NOBODY: i32 = -1;
const ZONE_PINNED: i32 = 2;

#[derive(Clone, Debug)]
pub struct SlotReuse {
    pub dead_since: Vec<u32>,
    pub vacant: Vec<u8>,
    pub free: VecDeque<u32>,
    pub taken_over: Vec<u32>,
    pub reused: u32,
}

impl SlotReuse {
    pub fn new(cap: usize) -> SlotReuse {
        SlotReuse { dead_since: vec![0; cap], vacant: vec![0; cap], free: VecDeque::new(), taken_over: Vec::new(), reused: 0 }
    }

    fn take_oldest(&mut self) -> Option<usize> {
        let slot = self.free.pop_front()?;
        let i = slot as usize;
        self.vacant[i] = 0;
        self.dead_since[i] = 0;
        self.taken_over.push(slot);
        self.reused += 1;
        Some(i)
    }
}

fn forget_in(table: &mut [i32], unit: i32) {
    for held in table.iter_mut().filter(|held| **held == unit) {
        *held = NOBODY;
    }
}

impl EngineWorld {
    pub fn free_slots(&self) -> usize {
        self.cap - self.head + self.slots.free.len()
    }

    pub fn has_free_slot(&self) -> bool {
        self.free_slots() > 0
    }

    pub fn is_vacant(&self, i: usize) -> bool {
        self.slots.vacant.get(i).is_some_and(|&vacant| vacant != 0)
    }

    pub fn units_made(&self) -> usize {
        self.n + self.slots.reused as usize
    }

    pub fn take_slot(&mut self) -> Option<usize> {
        if self.head >= self.cap {
            return self.slots.take_oldest();
        }
        let i = self.head;
        self.head += 1;
        self.n = self.head;
        Some(i)
    }

    pub fn take_reused_slots(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.slots.taken_over).into_iter().map(|slot| slot as usize).collect()
    }

    pub fn note_dead_units(&mut self) {
        let now = self.ticks.max(1);
        for i in 0..self.n {
            let since = &mut self.slots.dead_since[i];
            if self.alive[i] != 0 {
                *since = 0;
            } else if *since == 0 {
                *since = now;
            }
        }
    }

    fn returns_in_place(&self, i: usize) -> bool {
        i < self.cat.placements.len() || self.is_attributed(i) || self.groups.member[i] != 0
    }

    fn is_long_dead(&self, i: usize) -> bool {
        let since = self.slots.dead_since[i];
        self.alive[i] == 0 && since != 0 && self.ticks.saturating_sub(since) >= REST_TICKS
    }

    pub fn slots_to_vacate(&self) -> Vec<usize> {
        let wanted = FREE_SLOTS_KEPT.saturating_sub(self.free_slots());
        if wanted == 0 {
            return Vec::new();
        }
        let mut rested: Vec<(u32, usize)> =
            (0..self.n).filter(|&i| !self.is_vacant(i) && self.is_long_dead(i) && !self.returns_in_place(i)).map(|i| (self.slots.dead_since[i], i)).collect();
        rested.sort_unstable();
        rested.truncate(wanted);
        rested.into_iter().map(|(_, i)| i).collect()
    }

    pub fn vacate(&mut self, i: usize) {
        if i >= self.n || self.alive[i] != 0 || self.is_vacant(i) {
            return;
        }
        self.forget_unit_in_others(i);
        self.clear_rows_a_spawn_keeps(i);
        self.slots.vacant[i] = 1;
        self.slots.free.push_back(i as u32);
    }

    fn forget_unit_in_others(&mut self, i: usize) {
        let unit = i as i32;
        for table in [
            &mut self.killer,
            &mut self.hitters.id,
            &mut self.aggro.target,
            &mut self.follow_target,
            &mut self.chase.target,
            &mut self.strike_target,
            &mut self.attack_order,
            &mut self.channel_target,
            &mut self.spell.taunter,
            &mut self.spell.dot_src,
            &mut self.aura_caster,
        ] {
            forget_in(table, unit);
        }
        for u in 0..self.n {
            let swung_at = self.swing_target[u];
            if swung_at >= 0 && swung_at & !ORDERED == unit {
                self.swing_target[u] = NOBODY;
                self.swing_left[u] = 0;
                self.swing.point[u] = 0;
            }
            if self.strike_stamp[u].target == unit {
                self.strike_stamp[u] = StrikeStamp::NONE;
            }
            if self.last_cast[u].0 == unit {
                self.last_cast[u].0 = NOBODY;
            }
            self.order_queue.forget_target(u, unit);
        }
        self.end_effects_of(unit);
        self.kill_queue.events.retain(|event| event.killer as usize != i && event.victim as usize != i);
        self.dest_requests.retain(|&(asking, _)| asking as usize != i);
        self.aggro.fired.retain(|fired| fired.unit as usize != i);
        self.spell.proc_log.retain(|&(caster, _)| caster as usize != i);
    }

    fn end_effects_of(&mut self, unit: i32) {
        for k in 0..HEALER_SLOTS {
            if self.aura_target[k] == unit {
                self.aura_target[k] = NOBODY;
                self.aura_left[k] = 0;
            }
        }
        for k in 0..ZONE_SLOTS {
            if self.spell.zone_caster[k] == unit || self.spell.zone_follow[k] == unit + ZONE_PINNED {
                self.spell.zone_left[k] = 0;
                self.spell.zone_caster[k] = NOBODY;
                self.spell.zone_follow[k] = 0;
            }
        }
        for k in 0..CHAIN_SLOTS {
            if [self.spell.chain_caster[k], self.spell.chain_cur[k], self.spell.chain_prev[k]].contains(&unit) {
                self.spell.chain_left[k] = 0;
                self.spell.chain_caster[k] = NOBODY;
                self.spell.chain_cur[k] = NOBODY;
                self.spell.chain_prev[k] = NOBODY;
            }
        }
        for k in 0..self.missiles.alive.len() {
            if self.missiles.caster[k] == unit || self.missiles.target[k] == unit {
                self.missiles.alive[k] = 0;
                self.missiles.caster[k] = NOBODY;
                self.missiles.target[k] = NOBODY;
            }
        }
    }

    fn clear_rows_a_spawn_keeps(&mut self, i: usize) {
        for p in 0..MAX_PLAYERS {
            let k = p * self.cap + i;
            self.seen[k] = 0;
            self.seen_x[k] = 0;
            self.seen_y[k] = 0;
        }
        let items = i * INV_SLOTS..(i + 1) * INV_SLOTS;
        self.item_lock_until[items.clone()].fill(0);
        self.item_lock_kind[items.clone()].fill(0);
        self.inv_owner[items].fill(0);
        self.buff_left[i * BUFF_SLOTS..(i + 1) * BUFF_SLOTS].fill(0);
        self.class_override[i] = -1;
        self.hold_override[i] = -1;
        self.channel_left[i] = 0;
        self.channel_ai[i] = -1;
        self.channel_x[i] = 0;
        self.channel_y[i] = 0;
        self.channel_target[i] = NOBODY;
        self.trig_death[i] = 0;
        self.clear_spell_rows_a_spawn_keeps(i);
        self.order_memory.x[i] = 0;
        self.order_memory.y[i] = 0;
        self.chase.ret_kind[i] = 0;
        self.chase.ret_x[i] = 0;
        self.chase.ret_y[i] = 0;
        self.swing.windup[i] = 0;
        self.swing.backswing[i] = 0;
        self.swing.mx[i] = 0;
        self.swing.my[i] = 0;
        self.swing.tx[i] = 0;
        self.swing.ty[i] = 0;
        self.groups.anchor_x[i] = 0;
        self.groups.anchor_y[i] = 0;
        self.groups.revive_at[i] = 0;
        self.attributed.home_x[i] = 0;
        self.attributed.home_y[i] = 0;
        self.attributed.waiting[i] = 0;
        self.attributed.respawn_at[i] = 0;
        self.attributed.gold[i] = 0;
        self.attributed.mana_max[i] = 0;
        self.hitters.tick[i * HITTER_SLOTS..(i + 1) * HITTER_SLOTS].fill(0);
        self.tallies[i] = [0; TALLY_NAMES.len()];
        self.last_cast[i] = (NOBODY, 0, 0);
        let counted: Vec<(usize, String)> = self.counters.range((i, String::new())..(i + 1, String::new())).map(|(key, _)| key.clone()).collect();
        for key in counted {
            self.counters.remove(&key);
        }
    }

    fn clear_spell_rows_a_spawn_keeps(&mut self, i: usize) {
        self.spell.tmod_key[i * TMOD_SLOTS..(i + 1) * TMOD_SLOTS].fill(0);
        let dots = i * DOT_SLOTS..(i + 1) * DOT_SLOTS;
        self.spell.dot_key[dots.clone()].fill(0);
        self.spell.dot_amt[dots.clone()].fill(0);
        self.spell.dot_next[dots.clone()].fill(0);
        self.spell.dot_type[dots.clone()].fill(0);
        self.spell.dot_period[dots].fill(1);
        self.spell.disp_vx[i] = 0;
        self.spell.disp_vy[i] = 0;
        self.spell.blind_pct[i] = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::load_native;
    use crate::fixed::{from_int, to_int};
    use crate::hash::{live_hash, state_hash};
    use crate::orders::queue::{queue_order, QUEUE_ATTACK};
    use crate::seam::Engine;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const CAP: usize = 1024;

    struct Nursery {
        w: EngineWorld,
        creep: u32,
        at: (i32, i32),
    }

    impl Nursery {
        fn new() -> Nursery {
            let mut w = load_native(IMAGE, RULES, CAP).expect("moba loads");
            w.cat.limit = 0;
            let creep = w.cat.unit_index("creep").expect("a creep") as u32;
            let start = w.cat.starts.first().expect("a start");
            let (x, y) = (to_int(start.x), to_int(start.y));
            let (x, y) = (0..64).flat_map(|dy| (0..64).map(move |dx| (x + dx, y + dy))).find(|&(x, y)| w.grid.walkable(x, y)).expect("open ground");
            let at = (from_int(x), from_int(y));
            Nursery { w, creep, at }
        }

        fn birth(&mut self) -> Option<usize> {
            self.w.spawn_for(0, self.creep, self.at.0, self.at.1)
        }

        fn fill_and_bury(&mut self) -> Vec<usize> {
            let mut buried = Vec::new();
            while self.w.head < CAP {
                let unit = self.birth().expect("a slot is left");
                assert!(self.w.remove_unit(unit));
                self.w.note_dead_units();
                self.w.ticks += 1;
                buried.push(unit);
            }
            buried
        }

        fn rest(&mut self) {
            self.w.note_dead_units();
            self.w.ticks += REST_TICKS;
        }

        fn vacate_all(&mut self) -> Vec<usize> {
            let due = self.w.slots_to_vacate();
            for &unit in &due {
                self.w.vacate(unit);
            }
            due
        }
    }

    #[test]
    fn a_full_world_refuses_a_spawn_until_a_slot_was_vacated_and_then_takes_the_oldest_dead_one() {
        let mut n = Nursery::new();
        let buried = n.fill_and_bury();
        assert!(buried.len() > 2 * FREE_SLOTS_KEPT);
        assert_eq!((n.birth(), n.w.free_slots()), (None, 0), "nothing is reused by itself");
        n.rest();
        assert_eq!(n.vacate_all(), buried[..FREE_SLOTS_KEPT], "the longest dead are vacated first");
        let made = n.w.units_made();
        for &old in &buried[..FREE_SLOTS_KEPT] {
            assert_eq!(n.birth(), Some(old));
        }
        assert_eq!((n.birth(), n.w.n), (None, CAP));
        assert_eq!(n.w.units_made(), made + FREE_SLOTS_KEPT);
        assert_eq!(n.w.take_reused_slots(), buried[..FREE_SLOTS_KEPT]);
        assert!(n.w.take_reused_slots().is_empty());
    }

    #[test]
    fn the_newly_dead_and_whoever_returns_in_place_keep_their_slots() {
        let mut n = Nursery::new();
        let hero = n.birth().expect("a hero to be");
        n.w.enroll_attributed(hero, n.at.0, n.at.1);
        let camper = n.birth().expect("a camp unit");
        n.w.join_spawn_group(camper).expect("it joins");
        let placed = n.w.cat.placements.len() - 1;
        for unit in [hero, camper, placed] {
            n.w.alive[unit] = 0;
        }
        n.fill_and_bury();
        n.rest();
        let fresh = n.w.slots_to_vacate().into_iter().next_back().expect("a rested slot");
        n.w.slots.dead_since[fresh] = n.w.ticks - REST_TICKS + 1;
        let mut vacated = Vec::new();
        while let Some(&unit) = n.w.slots_to_vacate().first() {
            n.w.vacate(unit);
            assert_eq!(n.w.slots.free.pop_back(), Some(unit as u32));
            vacated.push(unit);
        }
        for kept in [hero, camper, placed, fresh] {
            assert!(!vacated.contains(&kept), "slot {kept} is kept");
        }
        assert!(vacated.len() > FREE_SLOTS_KEPT);
    }

    #[test]
    fn nothing_of_the_former_unit_is_left_on_the_new_one_or_in_any_other() {
        let mut n = Nursery::new();
        let watcher = n.birth().expect("a watcher");
        let clean = n.birth().expect("a unit that nothing happened to");
        let old = n.birth().expect("the former unit");
        let unit = old as i32;
        let cap = n.w.cap;
        n.w.counters.insert((old, "souls".to_owned()), 9);
        n.w.counters.insert((clean, "souls".to_owned()), 4);
        n.w.tallies[old] = [7; TALLY_NAMES.len()];
        n.w.seen[cap + old] = 1;
        n.w.item_lock_until[old * INV_SLOTS] = 900;
        n.w.inv_owner[old * INV_SLOTS] = 3;
        n.w.class_override[old] = 2;
        n.w.hold_override[old] = 1;
        n.w.channel_left[old] = 50;
        n.w.channel_ai[old] = 1;
        n.w.spell.blind_pct[old] = 40;
        n.w.spell.dot_period[old * DOT_SLOTS] = 16;
        n.w.swing.mx[old] = 5;
        n.w.last_cast[old] = (watcher as i32, 4, 5);
        n.w.killer[watcher] = unit;
        n.w.hitters.remember(watcher, unit, 5);
        n.w.set_aggro(watcher, old, 1_000_000);
        n.w.follow_target[watcher] = unit;
        n.w.chase_set(watcher, unit, 0, 0, 0);
        n.w.attack_order[watcher] = unit;
        n.w.swing_target[watcher] = unit | ORDERED;
        n.w.swing.point[watcher] = 3;
        n.w.strike_stamp[watcher].target = unit;
        n.w.spell.taunter[watcher] = unit;
        n.w.spell.dot_src[watcher * DOT_SLOTS] = unit;
        n.w.spell.zone_left[0] = 30;
        n.w.spell.zone_follow[0] = unit + ZONE_PINNED;
        n.w.spell.chain_left[0] = 3;
        n.w.spell.chain_cur[0] = unit;
        n.w.missiles.alive[0] = 1;
        n.w.missiles.target[0] = unit;
        n.w.aura_left[0] = 20;
        n.w.aura_target[0] = unit;
        queue_order(&mut n.w, watcher, QUEUE_ATTACK, 0, 0, unit).expect("queued");
        queue_order(&mut n.w, watcher, QUEUE_ATTACK, 0, 0, clean as i32).expect("queued");
        assert!(n.w.remove_unit(old));
        n.fill_and_bury();
        n.rest();
        assert_eq!(n.vacate_all().first(), Some(&old));
        assert_eq!(n.birth(), Some(old));
        let w = &n.w;
        assert!(w.alive[old] != 0 && !w.is_vacant(old));
        assert_eq!((w.counter(old, "souls"), w.counter(clean, "souls")), (0, 4));
        assert_eq!((w.tallies[old], w.last_cast[old]), (w.tallies[clean], (NOBODY, 0, 0)));
        assert_eq!((w.seen[cap + old], w.item_lock_until[old * INV_SLOTS], w.inv_owner[old * INV_SLOTS]), (0, 0, 0));
        assert_eq!((w.class_override[old], w.hold_override[old], w.channel_left[old], w.channel_ai[old]), (-1, -1, 0, -1));
        assert_eq!((w.spell.blind_pct[old], w.spell.dot_period[old * DOT_SLOTS], w.swing.mx[old]), (0, 1, 0));
        assert_eq!((w.killer[watcher], w.follow_target[watcher], w.chase.target[watcher], w.attack_order[watcher], w.swing_target[watcher]), (-1, -1, -1, -1, -1));
        assert_eq!((w.aggro.target[watcher], w.spell.taunter[watcher], w.spell.dot_src[watcher * DOT_SLOTS]), (-1, -1, -1));
        assert_eq!((w.strike_stamp[watcher], w.swing.point[watcher]), (StrikeStamp::NONE, 0));
        assert!(!w.hitters.id.contains(&unit));
        assert_eq!((w.spell.zone_left[0], w.spell.chain_left[0], w.missiles.alive[0], w.aura_left[0]), (0, 0, 0, 0));
        assert_eq!(w.order_queue.queued(watcher), [(QUEUE_ATTACK, 0, 0, clean as i32)]);
    }

    #[test]
    fn the_live_hash_covers_the_choice_of_slots_and_the_recorded_hash_does_not() {
        let (mut a, mut b) = (Nursery::new(), Nursery::new());
        for n in [&mut a, &mut b] {
            n.fill_and_bury();
            n.rest();
            n.vacate_all();
        }
        assert_eq!(live_hash(&a.w), live_hash(&b.w));
        let recorded = state_hash(&a.w);
        a.w.slots.free.swap(0, 1);
        assert_ne!(live_hash(&a.w), live_hash(&b.w));
        assert_eq!(state_hash(&a.w), recorded);
        a.w.slots.free.swap(0, 1);
        for _ in 0..FREE_SLOTS_KEPT {
            assert_eq!(a.birth(), b.birth());
        }
        Engine::tick(&mut a.w, &[]).expect("tick");
        Engine::tick(&mut b.w, &[]).expect("tick");
        assert_eq!(live_hash(&a.w), live_hash(&b.w));
    }
}
