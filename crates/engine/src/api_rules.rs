use super::combat::credit::roll_bounty as roll_bounty_amount;
use super::combat::damage::{magic_scaled, next_rng, InflictRules};
use super::combat::death::record_death;
use super::combat::targeting::hostile;
use super::data::reader::EFFECT_STAT;
use super::data::types::{Effect, NO_INDEX};
use super::fixed;
use super::fog::bump_vision_generation;
use super::groups::group_died;
use super::inventory::{change_items, item_def, slot_active, touch, ITEM_FLAG_CONSUMABLE};
use super::refusal::Refusal;
use super::spell::{FIRST_SPELL_KIND, STAT_COUNT};
use super::status::{self, DEATH_PREVENTION, EFFECT_INVISIBILITY, EFFECT_STUN};
use super::timed_life::{timed_spawn_group, SPAWN_UNIT_PER_RANK};
use super::waypoints::request_destination;
use super::world::{EngineWorld, ABILITY_SLOTS, BUFF_SLOTS, INV_SLOTS};

const EFFECT_DAMAGE: u16 = 0;
const EFFECT_HEAL: u16 = 1;
const EFFECT_MOVE: u16 = 2;
const EFFECT_SPAWN: u16 = 3;
const EFFECT_BUFF: u16 = 4;
const EFFECT_ISSUE_ORDER: u16 = 5;
const EFFECT_REMOVE_BEHAVIOUR: u16 = 6;
const EFFECT_CREATE_HEALER: u16 = 7;
const EFFECT_USE_CALLDOWN: u16 = 8;
const EFFECT_VITAL_FRACTION: u16 = 9;
const EFFECT_SHIELD_BONUS: u16 = 10;
const EFFECT_TIMED_SPAWN: u16 = 17;
const EFFECT_CARRY: u16 = 19;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Ability(usize),
    Item(usize),
}

impl EngineWorld {
    pub fn apply_effect(&mut self, caster: usize, filter: u32, eff: Effect, tx: i32, ty: i32, target: i32, may_call: bool) {
        let p = self.player[caster];
        let c = caster as i32;
        let target_unit = usize::try_from(target).ok().filter(|&j| j < self.n);
        match eff.kind {
            EFFECT_DAMAGE if eff.p2 != 0 => self.typed_damage(caster, eff, tx, ty, target),
            EFFECT_DAMAGE => {
                if eff.p1 == 0 {
                    self.damage_target(c, p, eff.p0, target);
                } else {
                    self.damage_area(c, p, eff.p0, fixed::from_milli(eff.p1), tx, ty);
                }
            }
            EFFECT_HEAL => {
                let amount = match (eff.p2, target_unit) {
                    (1, _) => fixed::from_int(eff.p0),
                    (2, Some(j)) => (i64::from(self.hp_max[j]) * i64::from(eff.p0) / 10_000) as i32,
                    _ => eff.p0,
                };
                if eff.p1 == 0 {
                    self.heal_target(c, p, amount, target);
                } else {
                    self.heal_area(c, p, amount, fixed::from_milli(eff.p1), tx, ty);
                }
            }
            EFFECT_MOVE => self.move_caster(caster, eff.p0, [eff.p1, eff.p2, eff.p3], tx, ty),
            EFFECT_SPAWN => {
                let (sx, sy) = if eff.p1 == 0 && eff.p2 == 0 {
                    (tx, ty)
                } else {
                    (self.pos_x[caster] + fixed::from_milli(eff.p1), self.pos_y[caster] + fixed::from_milli(eff.p2))
                };
                if let Some(j) = self.spawn_for(p, eff.p0 as u32, sx, sy) {
                    self.stats.summoned += 1;
                    request_destination(self, j, p);
                }
            }
            EFFECT_BUFF => {
                if let Some(j) = target_unit.filter(|&j| self.meets_filter(j, filter)) {
                    self.buff_unit(c, p, j, eff.p0, eff.p1, false);
                }
            }
            EFFECT_STAT => self.stat_bonus(caster, target, eff.p0, eff.p1),
            EFFECT_TIMED_SPAWN => {
                let by_rank = eff.p3 & SPAWN_UNIT_PER_RANK != 0;
                let kind = if by_rank {
                    eff.p0 + self.rank_of(caster, self.spell.cur_ai.max(0) as usize).max(1) as i32 - 1
                } else {
                    eff.p0
                };
                let summoned = timed_spawn_group(
                    self,
                    |w, player, unit_kind, x, y| w.spawn_for(player, unit_kind, x, y),
                    caster,
                    kind,
                    eff.p1,
                    eff.p2,
                    eff.p3 & !SPAWN_UNIT_PER_RANK,
                    tx,
                    ty,
                );
                self.stats.summoned += summoned;
            }
            EFFECT_CARRY => self.friendly_request_effect(caster, target),
            EFFECT_STUN..=EFFECT_INVISIBILITY => self.status_effect_from(caster, eff, target),
            k if k >= FIRST_SPELL_KIND => self.spell_effect(caster, eff, tx, ty, target),
            EFFECT_ISSUE_ORDER => self.issue_order(caster, eff.p0, eff.p1, tx, ty, target),
            EFFECT_REMOVE_BEHAVIOUR => {
                let _ = self.remove_behaviour(caster, eff.p0, fixed::from_milli(eff.p1), tx, ty, 0);
            }
            EFFECT_SHIELD_BONUS => self.shield_bonus_locked(caster, target, eff.p0, eff.p1, eff.p2),
            EFFECT_VITAL_FRACTION => self.vital_fraction(caster, target, eff.p0, eff.p1, eff.p2, eff.p3),
            EFFECT_CREATE_HEALER => {
                let rad = fixed::from_milli(eff.p1);
                if !self.create_healer(c, p, eff.p0, rad, eff.p2, eff.p3, tx, ty, target) {
                    self.refuse(Refusal::NoHealerSlot);
                }
            }
            EFFECT_USE_CALLDOWN => {
                if !may_call {
                    self.refuse(Refusal::CalldownNested);
                    return;
                }
                let called = self.cat.abilities[eff.p0 as usize];
                let first = called.effect_first as usize;
                for k in 0..called.effect_count as usize {
                    let e: Effect = self.cat.effects[first + k];
                    self.apply_effect(caster, u32::from(called.filter), e, tx, ty, target, false);
                }
            }
            _ => self.refuse(Refusal::EffectUnsupported),
        }
    }

    pub fn cast_ability(&mut self, i: usize, slot: usize, target: i32, x: i32, y: i32) -> bool {
        if i >= self.n || self.alive[i] == 0 || slot >= ABILITY_SLOTS {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        let idx = i * ABILITY_SLOTS + slot;
        let ai = self.abil_idx[idx];
        if ai < 0 || ai as usize >= self.cat.abilities.len() {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        self.cast_index(i, ai as usize, Slot::Ability(idx), target, x, y)
    }

    pub fn use_item(&mut self, i: usize, slot: usize, target: i32, x: i32, y: i32) -> bool {
        if i >= self.n || self.alive[i] == 0 || slot >= INV_SLOTS || !slot_active(slot) {
            self.refuse(Refusal::NoSlot);
            return false;
        }
        let key = i * INV_SLOTS + slot;
        let held = (self.inv_kind[key], self.inv_count[key]);
        let def = item_def(self, held.0);
        let ability = def.map_or(NO_INDEX, |d| d.ability);
        if ability == NO_INDEX {
            self.refuse(Refusal::NoItem);
            return false;
        }
        self.expiry.casting_slot = slot as i32;
        let cast = self.cast_index(i, usize::from(ability), Slot::Item(key), target, x, y);
        self.expiry.casting_slot = -1;
        let untouched = (self.inv_kind[key], self.inv_count[key]) == held;
        if cast && untouched && def.is_some_and(|d| d.flags & ITEM_FLAG_CONSUMABLE != 0) {
            self.consume_item_charge(i, slot);
        }
        cast
    }

    pub fn consume_item_charge(&mut self, i: usize, slot: usize) {
        let key = i * INV_SLOTS + slot;
        let attributed = i < self.n && self.is_attributed(i) && self.alive[i] != 0 && self.type_of[i] >= 0;
        change_items(self, i, attributed, |w| {
            if w.inv_count[key] > 1 {
                w.inv_count[key] -= 1;
            } else {
                w.inv_kind[key] = 0;
                w.inv_count[key] = 0;
            }
        });
        touch(self, i);
    }

    pub fn settle_death(&mut self, j: usize, attacker: i32) {
        if !status::is_illusion(self, j) {
            record_death(self, j, attacker);
            self.hold_dead(j);
            group_died(self, j);
        }
    }

    pub fn hurt_typed(&mut self, j: usize, dmg: i32, attacker: i32) {
        if j >= self.n {
            return;
        }
        let before = self.hp[j];
        let rules = self.hit_rules(j);
        let out = self.inflict(j, dmg, attacker, rules);
        if out.interrupt {
            self.interrupt_channel(j);
        }
        if out.died {
            self.settle_death(j, attacker);
        }
        self.stats.ability_damage = self.stats.ability_damage.wrapping_add(before - self.hp[j]);
    }

    pub fn damage_target(&mut self, caster: i32, p: u8, dmg: i32, target: i32) {
        if dmg <= 0 || target < 0 || target as usize >= self.n {
            return;
        }
        let j = target as usize;
        if target == caster || self.alive[j] == 0 || !hostile(self, p, self.player[j]) {
            return;
        }
        self.hurt_by(j, dmg, caster);
    }

    pub fn apply_buff(&mut self, j: usize, kind: i32, ticks: i32) -> bool {
        touch(self, j);
        let base = j * BUFF_SLOTS;
        let mut free = None;
        for k in 0..BUFF_SLOTS {
            let slot = base + k;
            if self.buff_kind[slot] == kind {
                self.buff_left[slot] = ticks;
                return true;
            }
            if self.buff_kind[slot] < 0 && free.is_none() {
                free = Some(slot);
            }
        }
        match free {
            Some(slot) => {
                self.buff_kind[slot] = kind;
                self.buff_left[slot] = ticks;
                true
            }
            None => {
                self.stats.buffs_dropped += 1;
                false
            }
        }
    }

    pub fn pack_timed_stat(&mut self, j: usize, stat: usize, amount: i32, ticks: i32, key: i32) -> bool {
        if j >= self.n || self.alive[j] == 0 || stat >= STAT_COUNT || ticks <= 0 || key >= 0 {
            return false;
        }
        let eff = Effect { kind: 0, p0: stat as i32, p1: amount, p2: ticks, p3: 0 };
        self.timed_stat_keyed(j, eff, key);
        true
    }

    pub fn set_status_flags(&mut self, kind: usize, bits: i32) -> bool {
        match self.spell.status_flags.get_mut(kind) {
            Some(flags) => {
                *flags = bits;
                true
            }
            None => false,
        }
    }

    pub fn set_stat_bounds(&mut self, code: usize, lo: i32, hi: i32) -> bool {
        if code >= STAT_COUNT || lo > hi {
            return false;
        }
        self.spell.stat_bounds[2 * code] = lo;
        self.spell.stat_bounds[2 * code + 1] = hi;
        true
    }

    pub fn set_speed_bounds(&mut self, i: usize, floor: i32, cap: i32) {
        if i < self.n {
            self.speed_floor[i] = floor;
            self.speed_cap[i] = cap;
        }
    }

    pub fn set_miss_chance(&mut self, i: usize, chance: i32) {
        if i < self.n {
            self.miss_chance[i] = chance;
        }
    }

    pub fn set_armour_scale(&mut self, i: usize, scale: i32) {
        if i < self.n {
            self.armour_scale[i] = scale;
        }
    }

    pub fn set_damage_keep(&mut self, i: usize, pct: i32) {
        if i < self.n {
            self.damage_keep[i] = pct;
        }
    }

    pub fn set_magic_keep(&mut self, i: usize, pct: i32) {
        if i < self.n {
            self.magic_keep[i] = pct;
        }
    }

    pub fn set_response_keep(&mut self, i: usize, pct: i32) {
        if i < self.n {
            self.response_keep[i] = pct;
        }
    }

    pub fn set_invulnerable(&mut self, i: usize, ticks: u32) -> Result<(), &'static str> {
        super::aggro::set_invulnerable(self, i, ticks)
    }

    pub fn set_healing(&mut self, i: usize, hp_per_s: i32) -> Result<(), &'static str> {
        super::aggro::set_healing(self, i, hp_per_s)
    }

    pub fn set_damage_reduction(&mut self, i: usize, pct: u8) -> Result<(), &'static str> {
        super::aggro::set_damage_reduction(self, i, pct)
    }

    pub fn set_fog(&mut self, on: bool) {
        bump_vision_generation();
        self.fog = on;
    }

    pub fn set_clock(&mut self, night: bool, day_cycle: [u32; 3]) {
        self.night = night;
        self.day_cycle = day_cycle;
    }

    pub fn set_counter(&mut self, i: usize, name: &str, value: i64) {
        self.counters.insert((i, name.to_string()), value);
    }

    pub fn random_bits(&mut self) -> u64 {
        next_rng(&mut self.rng) >> 11
    }

    pub fn roll_bounty(&mut self, j: usize) -> i32 {
        if j >= self.n {
            return 0;
        }
        let Some(ext) = self.cat.unit_ext.get(self.type_of[j] as usize).copied() else {
            return 0;
        };
        roll_bounty_amount(&ext, &mut self.rng)
    }

    pub fn set_skill_rank(&mut self, unit: usize, slot: usize, rank: u8) -> Option<u8> {
        let tree = self.rank_tree(unit, slot)?;
        let rank = (rank as usize).min(tree.max_rank as usize) as u8;
        self.abil_rank[unit * ABILITY_SLOTS + slot] = rank;
        self.refresh_passives(unit);
        Some(rank)
    }

    pub fn set_ability_cooldown(&mut self, i: usize, slot: usize, ticks: i32) {
        if slot < ABILITY_SLOTS && i < self.cap {
            self.abil_cd[i * ABILITY_SLOTS + slot] = ticks;
            touch(self, i);
        }
    }

    pub fn set_upgrade_bit(&mut self, i: usize, bit: u32, on: bool) -> Result<(), Refusal> {
        if i >= self.n || self.alive[i] == 0 || bit > 9 {
            return Err(self.reject(Refusal::NoSlot));
        }
        let mask = 1i32 << bit;
        self.spell.upg[i] = if on { self.spell.upg[i] | mask } else { self.spell.upg[i] & !mask };
        self.refresh_passives(i);
        touch(self, i);
        Ok(())
    }

    pub fn take_resource(&mut self, i: usize, want: i32) -> i32 {
        if i >= self.n || self.alive[i] == 0 || want <= 0 {
            return 0;
        }
        let taken = want.min(self.amount[i]).max(0);
        self.amount[i] -= taken;
        touch(self, i);
        taken
    }

    fn hit_rules(&self, j: usize) -> InflictRules {
        InflictRules {
            invulnerable: status::invulnerable(self, j),
            illusion_in_pct: status::is_illusion(self, j).then_some(self.spell.ill_in[j]),
            channel_interrupts: self.spell.damage_interrupts,
            death_prevention: status::status_left(self, j, DEATH_PREVENTION) > 0,
            heavy_hit_min: self.spell.heavy_hit_min,
            mechanic_keep_pct: self.mechanic_keep_pct(j),
        }
    }

    fn mechanic_keep_pct(&self, j: usize) -> i32 {
        if self.ticks < self.aggro.invuln_until.get(j).copied().unwrap_or(0) {
            0
        } else {
            100 - i32::from(self.aggro.reduce_pct.get(j).copied().unwrap_or(0))
        }
    }

    fn hurt_by(&mut self, j: usize, dmg: i32, attacker: i32) {
        if j >= self.n {
            return;
        }
        let dmg = magic_scaled(dmg, self.magic_keep[j]);
        self.hurt_typed(j, dmg, attacker);
    }
}
