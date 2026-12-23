use super::aggro::Fired;
use super::combat::strike::{dist2, is_structure, strike_ready};
use super::combat::targeting::hostile;
use super::data::types::NO_INDEX;
use super::fixed;
use super::inventory::{change_items, item_def, slot_active, smod_add, touch, ITEM_FLAG_NEUTRAL, INV_SLOTS, MAIN_SLOTS, NEUTRAL_SLOT, STASH_SLOTS};
use super::native_hooks::{revive_unit_at, sight_of, NativeHooks};
use super::orders::{dispatch, queue};
use super::refusal::Refusal;
use super::spell::STAT_COUNT;
use super::status::{self, PHYSICAL_IMMUNE, SLOW, SLOW_NONE, TAUNT};
use super::timed_life::timed_spawn_group;
use super::world::{EngineWorld, ABILITY_SLOTS, STATUS_KINDS, TALLY_DAMAGE_DEALT, TALLY_DAMAGE_TAKEN, TALLY_STRUCTURE_DAMAGE};

impl EngineWorld {
    pub fn tally(&mut self, unit: usize, kind: usize, amount: i32) {
        let known = self.type_of.get(unit).is_some_and(|&k| self.attributed.kind_def(k).is_some());
        if amount > 0 && known {
            self.tallies[unit][kind] = self.tallies[unit][kind].saturating_add(i64::from(amount));
        }
    }

    pub fn tally_hit(&mut self, attacker: i32, victim: usize, dealt: i32) {
        self.tally(victim, TALLY_DAMAGE_TAKEN, dealt);
        let Some(a) = usize::try_from(attacker).ok().filter(|&a| a < self.n && a != victim) else { return };
        self.tally(a, TALLY_DAMAGE_DEALT, dealt);
        if is_structure(self, victim) && hostile(self, self.player[a], self.player[victim]) {
            self.tally(a, TALLY_STRUCTURE_DAMAGE, dealt);
        }
    }

    pub fn last_cast_of(&self, unit: usize) -> (i32, i32, i32) {
        self.last_cast.get(unit).copied().unwrap_or((-1, 0, 0))
    }

    pub fn take_casts(&mut self) -> Vec<(usize, usize)> {
        self.logs.take_casts()
    }

    pub fn take_procs(&mut self) -> Vec<(usize, usize)> {
        std::mem::take(&mut self.spell.proc_log).into_iter().map(|(u, a)| (u as usize, a as usize)).collect()
    }

    pub fn take_fired(&mut self) -> Vec<Fired> {
        std::mem::take(&mut self.aggro.fired)
    }

    pub fn recent_hitters(&self, unit: usize, window: u32) -> Vec<usize> {
        if unit >= self.n {
            return Vec::new();
        }
        self.hitters.recent(unit, window, self.ticks, self.n).into_iter().map(|u| u as usize).collect()
    }

    pub fn take_recent_hitters(&mut self, unit: usize, window: u32) -> Vec<usize> {
        let out = self.recent_hitters(unit, window);
        if unit < self.n {
            self.hitters.clear(unit);
        }
        out
    }

    pub fn heavy_hit_age(&self, unit: usize) -> Option<u32> {
        let stamp = *self.heavy_hit.get(unit)?;
        (stamp != 0).then(|| self.ticks.wrapping_sub(stamp.wrapping_sub(1)))
    }

    pub fn add_kill(&mut self, unit: usize, n: u32) {
        if unit < self.n {
            self.unit_kills[unit] = self.unit_kills[unit].saturating_add(n);
        }
    }

    pub fn add_credit(&mut self, unit: usize, n: u32) {
        if unit < self.n {
            self.unit_credits[unit] = self.unit_credits[unit].saturating_add(n);
        }
    }

    pub fn strike_lands(&self, unit: usize) -> bool {
        unit < self.n
            && status::status_left(self, unit, PHYSICAL_IMMUNE) == 0
            && !status::invulnerable(self, unit)
            && self.response_keep[unit] != 0
    }

    pub fn can_strike(&self, unit: usize, target: usize) -> bool {
        if unit >= self.n || target >= self.n || status::stunned(self, unit) || status::disarmed(self, unit) {
            return false;
        }
        let player = self.player[unit];
        let (visible, detected) = sight_of(self, player, target);
        strike_ready(self, unit, target, visible, detected)
    }

    pub fn taunter_of(&self, unit: usize) -> Option<usize> {
        if status::status_left(self, unit, TAUNT) <= 0 {
            return None;
        }
        usize::try_from(self.spell.taunter[unit]).ok().filter(|&t| t < self.n && self.alive[t] != 0)
    }

    pub fn attr_field(&self, unit: usize, name: &str) -> Option<i32> {
        let def = self.attributed.kind_def(*self.type_of.get(unit)?)?;
        Some(match name {
            "primary" => def.primary as i32,
            "str" => def.base[0],
            "agi" => def.base[1],
            "int" => def.base[2],
            "str_gain" => def.gain[0],
            "agi_gain" => def.gain[1],
            "int_gain" => def.gain[2],
            "mana" => def.mana,
            "mana_regen" => def.mana_regen,
            "hp_regen" => def.hp_regen,
            "armor" => def.armor,
            "mr" => def.magic_resist,
            "bat" => def.bat,
            "damage" => def.damage,
            _ => return None,
        })
    }

    pub fn ability_gate(&self, ai: usize) -> Option<(u16, u32, u8)> {
        let ability = self.cat.abilities.get(ai)?;
        Some((self.ext_of(ai).flags, u32::from(ability.filter), ability.target))
    }

    pub fn ability_named(&self, name: &str) -> Option<usize> {
        self.cat.abilities.iter().position(|a| self.cat.name(a.name) == name)
    }

    pub fn unit_kind_named(&self, name: &str) -> Option<usize> {
        self.cat.units.iter().position(|u| self.cat.name(u.name) == name)
    }

    pub fn item_named(&self, name: &str) -> Option<usize> {
        self.cat.items.iter().position(|i| self.cat.name(i.name) == name)
    }

    pub fn ability_slot(&self, unit: usize, name: &str) -> Option<usize> {
        if unit >= self.n {
            return None;
        }
        (0..ABILITY_SLOTS).find(|&slot| self.ability_in_slot(unit, slot).is_some_and(|a| self.cat.name(self.cat.abilities[a].name) == name))
    }

    pub fn item_ability_at(&self, unit: usize, slot: usize) -> Option<usize> {
        if unit >= self.n || slot >= INV_SLOTS || !slot_active(slot) {
            return None;
        }
        let key = unit * INV_SLOTS + slot;
        if self.inv_count[key] == 0 {
            return None;
        }
        item_def(self, self.inv_kind[key]).map(|d| d.ability).filter(|&a| a != NO_INDEX).map(usize::from)
    }

    pub fn cast_in_range(&self, unit: usize, ai: usize, x: i32, y: i32) -> bool {
        if unit >= self.n {
            return false;
        }
        let range = self.cast_range_of(unit, ai);
        if range <= 0 {
            return true;
        }
        let reach = i64::from(fixed::from_milli(range));
        dist2(self.pos_x[unit], self.pos_y[unit], x, y) <= reach * reach
    }

    pub fn timed_spawn_effect(&mut self, caster: usize, kind: i32, life: i32, x: i32, y: i32) -> Option<usize> {
        if caster >= self.n || kind < 0 || kind as usize >= self.cat.units.len() {
            return None;
        }
        let mut born = None;
        let summoned = timed_spawn_group(
            self,
            |w, p, kind, x, y| {
                let unit = w.spawn_for(p, kind, x, y);
                born = unit.or(born);
                unit
            },
            caster,
            kind,
            life,
            1,
            0,
            x,
            y,
        );
        self.stats.summoned += summoned;
        born
    }

    pub fn revive_at_point(&mut self, unit: usize, x: i32, y: i32) -> bool {
        unit < self.n && self.alive[unit] == 0 && self.is_attributed(unit) && self.type_of[unit] >= 0 && revive_unit_at(self, unit, x, y)
    }

    pub fn enroll_attributed(&mut self, unit: usize, x: i32, y: i32) {
        if unit < self.n {
            super::load::enroll_attributed(self, unit, x, y);
        }
    }

    pub fn refresh_attr_stats(&mut self, unit: usize) {
        if unit < self.n {
            self.apply_attr_stats(unit);
        }
    }

    pub fn add_stat_bonus(&mut self, unit: usize, code: usize, delta: i32) {
        if unit < self.n && code < STAT_COUNT {
            smod_add(self, unit, code, delta);
            self.apply_attr_stats(unit);
        }
    }

    pub fn grant_status(&mut self, unit: usize, kind: usize, ticks: i32, mul: i32) {
        self.apply_status(unit, kind, ticks, mul.clamp(0, SLOW_NONE));
    }

    pub fn clear_status(&mut self, unit: usize, kind: usize) {
        if unit < self.n && kind < STATUS_KINDS {
            self.status_left[unit * STATUS_KINDS + kind] = 0;
            if kind == SLOW {
                self.slow_mul[unit] = SLOW_NONE;
            }
            touch(self, unit);
        }
    }

    pub fn issue_follow(&mut self, unit: usize, leader: usize) -> Result<(), Refusal> {
        dispatch::issue_follow(self, &mut NativeHooks, unit, leader).map_err(|r| self.reject(r))
    }

    pub fn queue_order(&mut self, unit: usize, kind: u8, x: i32, y: i32, target: i32) -> Result<(), Refusal> {
        queue::queue_order(self, unit, kind, x, y, target).map_err(|r| self.reject(r))
    }

    pub fn queue_clear(&mut self, unit: usize) -> bool {
        queue::queue_clear(self, unit)
    }

    pub fn stash_item(&mut self, unit: usize, slot: usize) -> bool {
        if unit >= self.n || self.alive[unit] == 0 || slot >= INV_SLOTS {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        let base = unit * INV_SLOTS;
        let (kind, count) = (self.inv_kind[base + slot], self.inv_count[base + slot]);
        let Some(def) = item_def(self, kind).filter(|_| count > 0) else {
            self.refuse(Refusal::NoItem);
            return false;
        };
        let stack_max = u32::from(def.stack_max);
        let target = (0..STASH_SLOTS)
            .find(|&s| stack_max > 0 && self.stash_kind[base + s] == kind && self.stash_count[base + s] + count <= stack_max)
            .or_else(|| (0..STASH_SLOTS).find(|&s| self.stash_count[base + s] == 0));
        let Some(s) = target else {
            self.refuse(Refusal::InventoryFull);
            return false;
        };
        let attributed = self.is_attributed(unit);
        change_items(self, unit, attributed, |w| {
            w.stash_kind[base + s] = kind;
            w.stash_count[base + s] += count;
            w.inv_kind[base + slot] = 0;
            w.inv_count[base + slot] = 0;
            w.item_lock_until[base + slot] = 0;
            w.item_lock_kind[base + slot] = 0;
        });
        true
    }

    pub fn move_item(&mut self, unit: usize, from: usize, to: usize) -> bool {
        if unit >= self.n || self.alive[unit] == 0 || from >= INV_SLOTS || to >= INV_SLOTS || from == to {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        let base = unit * INV_SLOTS;
        let fits = |w: &EngineWorld, kind: u32, slot: usize| match item_def(w, kind) {
            None => true,
            Some(d) if d.flags & ITEM_FLAG_NEUTRAL != 0 => slot >= MAIN_SLOTS,
            Some(_) => slot != NEUTRAL_SLOT,
        };
        let a = (self.inv_kind[base + from], self.inv_count[base + from]);
        let b = (self.inv_kind[base + to], self.inv_count[base + to]);
        if (a.1 == 0 && b.1 == 0) || !fits(self, a.0, to) || !fits(self, b.0, from) {
            self.refuse(Refusal::NoItem);
            return false;
        }
        let owners = (self.inv_owner[base + from], self.inv_owner[base + to]);
        let attributed = self.is_attributed(unit);
        change_items(self, unit, attributed, |w| {
            w.inv_kind.swap(base + from, base + to);
            w.inv_count.swap(base + from, base + to);
            w.item_cd.swap(base + from, base + to);
            w.item_lock_until.swap(base + from, base + to);
            w.item_lock_kind.swap(base + from, base + to);
        });
        self.inv_owner[base + from] = owners.1;
        self.inv_owner[base + to] = owners.0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::adapter::load_native;
    use super::*;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");

    fn world() -> EngineWorld {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        crate::seam::Engine::draft_heroes(&mut w, &[0, 5]);
        w
    }

    fn hero(w: &EngineWorld) -> usize {
        (0..w.n).find(|&u| w.is_attributed(u) && w.alive[u] != 0).expect("a hero is placed")
    }

    #[test]
    fn damage_is_tallied_for_the_attacker_and_the_victim_without_moving_the_hash() {
        let mut w = world();
        let caster = hero(&w);
        let before = w.state_hash();
        w.tally_hit(caster as i32, caster, 500);
        assert_eq!(w.counter(caster, "sim_damage_taken"), 500);
        assert_eq!(w.counter(caster, "sim_damage_dealt"), 0);
        assert_eq!(w.state_hash(), before);
    }

    #[test]
    fn a_status_is_granted_and_cleared() {
        let mut w = world();
        let unit = hero(&w);
        w.grant_status(unit, SLOW, 32, SLOW_NONE / 2);
        assert_eq!(status::status_left(&w, unit, SLOW), 32);
        assert_eq!(status::slow_multiplier(&w, unit), SLOW_NONE / 2);
        w.clear_status(unit, SLOW);
        assert_eq!(status::slow_multiplier(&w, unit), SLOW_NONE);
    }

    #[test]
    fn a_timed_unit_dies_when_its_life_ends() {
        let mut w = world();
        let caster = hero(&w);
        let kind = w.type_of[caster];
        let (x, y) = (w.pos_x[caster], w.pos_y[caster]);
        let unit = w.timed_spawn_effect(caster, kind, 3, x, y).expect("the unit is born");
        for _ in 0..5 {
            w.tick_orders(&[]).expect("tick");
        }
        assert_eq!(w.alive[unit], 0);
    }
}
