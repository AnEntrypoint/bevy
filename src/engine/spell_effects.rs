use super::combat::damage::{armour_scaled, bonus_magic_scaled, damage_factor, magic_scaled, scale_hit, InflictRules};
use super::combat::death::record_death;
use super::combat::strike::dist2;
use super::data::types::Effect;
use super::fixed;
use super::groups::group_died;
use super::spell::{K_ATTACK, K_DAMAGE_BY, K_DISPLACE, K_DOT, K_EXECUTE, K_ITEM_FORM, K_POINT_MOVE, K_REFRESH, K_RESOURCE, K_STATUS, K_TIMED_STAT, K_WALL, SPELL_KIND_MASK, STATUS_ENDS_CHANNEL, STATUS_NO_RESIST, STATUS_PIERCES_IMMUNITY, STATUS_RECORDS_SOURCE, STATUS_SETS_SPEED, S_ARMOR, S_DAMAGE, S_LIFESTEAL, S_MAGIC_RESIST, S_SPELL_AMP, S_SPELL_LIFESTEAL, S_STATUS_RESIST, STAT_COUNT, TMOD_SLOTS, DOT_SLOTS};
use super::status::{self, BLIND, DEATH_PREVENTION, PHYSICAL_IMMUNE};
use super::world::STATUS_KINDS;
use super::spell_runtime::{SpellHooks, SLOW_NONE};
use super::world::EngineWorld;

pub const SPELL_ATTACK_SHIFT: i32 = 2;
pub const AOE_CAP: usize = 2048;
const SLOW: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unhandled {
    Strike { caster: usize, target: usize, pct: i32, steal: i32 },
    OtherModule(u16),
}

impl EngineWorld {
    fn effect_key(&self) -> i32 {
        self.spell.cur_ai * 64 + self.spell.cur_eff
    }

    fn valid_unit(&self, u: i32) -> Option<usize> {
        usize::try_from(u).ok().filter(|&x| x < self.n)
    }

    pub fn turned_away(&self, caster: usize, j: usize) -> bool {
        j < self.n && !self.spell.pierce && status::spell_immune(self, j) && self.hostile_players(self.player[caster], self.player[j])
    }

    fn hostile_players(&self, a: u8, b: u8) -> bool {
        super::combat::targeting::hostile(self, a, b)
    }

    fn status_flag(&self, code: usize) -> i32 {
        self.spell.status_flags.get(code).copied().unwrap_or(0)
    }

    pub fn apply_status(&mut self, i: usize, kind: usize, ticks: i32, mul: i32) {
        if i >= self.n || self.alive[i] == 0 || kind >= STATUS_KINDS || ticks <= 0 {
            return;
        }
        let at = i * STATUS_KINDS + kind;
        if kind == SLOW {
            let held = self.status_left[at] > 0;
            let mul = mul.clamp(0, SLOW_NONE);
            self.slow_mul[i] = if held { self.slow_mul[i].min(mul) } else { mul };
        }
        self.status_left[at] = self.status_left[at].max(ticks);
        if self.status_flag(kind) & STATUS_ENDS_CHANNEL != 0 {
            self.interrupt_channel(i);
        }
        self.changed_at[i] = self.ticks;
    }

    pub fn interrupt_channel(&mut self, i: usize) {
        if self.channel_left[i] > 0 {
            self.channel_left[i] = 0;
            self.channel_ai[i] = -1;
            self.changed_at[i] = self.ticks;
        }
    }

    pub fn status_with_source(&mut self, caster: usize, j: usize, code: usize, ticks: i32, mul: i32) {
        let flags = self.status_flag(code);
        let hostile = self.hostile_players(self.player[caster], self.player[j]);
        let resist = if hostile && flags & STATUS_NO_RESIST == 0 { status::stat(self, j, S_STATUS_RESIST).clamp(0, 100) as i64 } else { 0 };
        let ticks = (ticks as i64 * (100 - resist) / 100) as i32;
        if ticks <= 0 {
            return;
        }
        if flags & STATUS_RECORDS_SOURCE != 0 {
            self.spell.taunter[j] = caster as i32;
        }
        self.apply_status(j, code, ticks, mul);
        if flags & STATUS_ENDS_CHANNEL != 0 {
            self.interrupt_channel(j);
        }
    }

    pub fn spell_damage(&mut self, caster: i32, j: usize, amount: i32, dtype: i32) -> bool {
        self.spell.kill_flag = false;
        if amount <= 0 || j >= self.n || self.alive[j] == 0 {
            return false;
        }
        let kind = dtype & SPELL_KIND_MASK;
        let attack = dtype >> SPELL_ATTACK_SHIFT;
        if kind == 1 && status::status_left(self, j, PHYSICAL_IMMUNE) > 0 {
            return false;
        }
        let mut dmg = fixed::from_int(amount);
        if let Some(c) = self.valid_unit(caster) {
            let amp = status::stat(self, c, S_SPELL_AMP);
            if amp != 0 {
                dmg = (dmg as i64 * (100 + amp as i64) / 100) as i32;
            }
        }
        dmg = match kind {
            1 => armour_scaled(dmg, self.armour_scale[j]),
            2 if attack > 0 => bonus_magic_scaled(dmg, status::stat(self, j, S_MAGIC_RESIST)),
            2 => magic_scaled(dmg, self.magic_keep[j]),
            _ => dmg,
        };
        if attack > 0 {
            let factor = damage_factor(&self.cat, (attack - 1) as u8, self.type_of[j].max(0) as u32);
            dmg = scale_hit(dmg, factor);
        }
        let before = self.hp[j];
        let rules = InflictRules {
            invulnerable: status::invulnerable(self, j),
            illusion_in_pct: status::is_illusion(self, j).then_some(self.spell.ill_in[j]),
            channel_interrupts: self.spell.damage_interrupts,
            death_prevention: status::status_left(self, j, DEATH_PREVENTION) > 0,
            heavy_hit_min: self.spell.heavy_hit_min,
            mechanic_keep_pct: 100,
        };
        let out = self.inflict(j, dmg, caster, rules);
        if out.interrupt {
            self.interrupt_channel(j);
        }
        if out.died && !status::is_illusion(self, j) {
            record_death(self, j, caster);
            self.hold_dead(j);
            group_died(self, j);
        }
        let dealt = before - self.hp[j];
        if dealt > 0 {
            if let Some(c) = self.valid_unit(caster) {
                let steal = if kind == 1 { status::stat(self, c, S_LIFESTEAL) } else { status::stat(self, c, S_SPELL_LIFESTEAL) };
                if steal > 0 && self.alive[c] != 0 {
                    self.heal_unit(c, (dealt as i64 * steal as i64 / 100) as i32);
                }
            }
        }
        self.spell.kill_flag = self.alive[j] == 0;
        self.spell.kill_flag
    }

    pub fn heal_unit(&mut self, i: usize, amount: i32) {
        if amount > 0 && self.alive[i] != 0 {
            self.hp[i] = self.hp[i].wrapping_add(amount).min(self.hp_max[i]);
            self.changed_at[i] = self.ticks;
        }
    }

    pub fn set_hp_within(&mut self, i: usize, hp: i32) -> bool {
        if i >= self.n || self.alive[i] == 0 {
            return false;
        }
        self.hp[i] = hp.clamp(fixed::ONE, self.hp_max[i].max(fixed::ONE));
        self.changed_at[i] = self.ticks;
        true
    }

    pub fn collect_units(&self, x: i32, y: i32, rad: i32) -> Vec<usize> {
        let r2 = i64::from(rad) * i64::from(rad);
        (0..self.n).filter(|&j| self.alive[j] != 0 && dist2(self.pos_x[j], self.pos_y[j], x, y) <= r2).take(AOE_CAP).collect()
    }

    pub fn typed_damage(&mut self, caster: usize, eff: Effect, tx: i32, ty: i32, target: i32) {
        let p = self.player[caster];
        if eff.p1 == 0 {
            if let Some(j) = self.valid_unit(target) {
                if j != caster && self.hostile_players(p, self.player[j]) && !self.turned_away(caster, j) {
                    self.spell_damage(caster as i32, j, eff.p0, eff.p2);
                }
            }
            return;
        }
        for j in self.collect_units(tx, ty, fixed::from_milli(eff.p1)) {
            if j != caster && self.alive[j] != 0 && self.hostile_players(p, self.player[j]) && !self.turned_away(caster, j) {
                self.spell_damage(caster as i32, j, eff.p0, eff.p2);
            }
        }
    }

    fn dot_effect(&mut self, caster: usize, j: usize, eff: Effect) {
        let key = self.effect_key();
        let base = j * DOT_SLOTS;
        let slot = (base..base + DOT_SLOTS)
            .find(|&k| self.spell.dot_left[k] > 0 && self.spell.dot_src[k] == caster as i32 && self.spell.dot_key[k] == key)
            .or_else(|| (base..base + DOT_SLOTS).find(|&k| self.spell.dot_left[k] <= 0))
            .or_else(|| (base..base + DOT_SLOTS).min_by_key(|&k| self.spell.dot_left[k]));
        let Some(k) = slot else { return };
        self.spell.dot_src[k] = caster as i32;
        self.spell.dot_key[k] = key;
        self.spell.dot_amt[k] = eff.p0;
        self.spell.dot_period[k] = eff.p1;
        self.spell.dot_left[k] = eff.p2;
        self.spell.dot_next[k] = eff.p1;
        self.spell.dot_type[k] = eff.p3;
        self.changed_at[j] = self.ticks;
    }

    pub(crate) fn timed_stat_keyed(&mut self, j: usize, eff: Effect, key: i32) {
        let code = eff.p0 as usize;
        let mut amount = eff.p1;
        if eff.p3 == 1 {
            amount = match code {
                S_DAMAGE => (fixed::to_int(self.damage[j]) as i64 * eff.p1 as i64 / 100) as i32,
                S_ARMOR => (fixed::to_int(self.armor[j]) as i64 * eff.p1 as i64 / 100) as i32,
                _ => amount,
            };
        }
        let base = j * TMOD_SLOTS;
        let slot = (base..base + TMOD_SLOTS)
            .find(|&k| self.spell.tmod_code[k] == eff.p0 && self.spell.tmod_key[k] == key)
            .or_else(|| (base..base + TMOD_SLOTS).find(|&k| self.spell.tmod_code[k] < 0))
            .or_else(|| (base..base + TMOD_SLOTS).min_by_key(|&k| self.spell.tmod_left[k]));
        let Some(k) = slot else { return };
        if self.spell.tmod_code[k] >= 0 {
            let old = self.spell.tmod_code[k] as usize;
            self.spell.smod[j * STAT_COUNT + old] -= self.spell.tmod_amt[k];
        }
        self.spell.tmod_code[k] = eff.p0;
        self.spell.tmod_amt[k] = amount;
        self.spell.tmod_left[k] = eff.p2;
        self.spell.tmod_key[k] = key;
        self.spell.smod[j * STAT_COUNT + code] += amount;
    }

    pub fn clear_timed_mods(&mut self, j: usize, buffs: bool) {
        for k in j * TMOD_SLOTS..(j + 1) * TMOD_SLOTS {
            let code = self.spell.tmod_code[k];
            if code < 0 || (self.spell.tmod_amt[k] > 0) != buffs {
                continue;
            }
            self.spell.smod[j * STAT_COUNT + code as usize] -= self.spell.tmod_amt[k];
            self.spell.tmod_code[k] = -1;
            self.spell.tmod_left[k] = 0;
        }
        self.changed_at[j] = self.ticks;
    }

    pub fn clear_dots(&mut self, j: usize) {
        for k in j * DOT_SLOTS..(j + 1) * DOT_SLOTS {
            self.spell.dot_left[k] = 0;
        }
        self.changed_at[j] = self.ticks;
    }

    fn resource_effect(&mut self, caster: usize, j: usize, eff: Effect) {
        let cap_of = |w: &EngineWorld, u: usize| if w.is_attributed(u) { w.attributed.mana_max[u] } else { i32::MAX };
        match eff.p1 {
            0 => {
                let cap = cap_of(self, j);
                self.energy[j] = self.energy[j].saturating_add(eff.p0).min(cap);
            }
            3 => {
                if j == caster || self.is_attributed(j) || self.hostile_players(self.player[caster], self.player[j]) {
                    return;
                }
                let gain = (fixed::to_int(self.hp[j]) as i64 * eff.p0 as i64 / 100) as i32;
                let cap = cap_of(self, caster);
                self.energy[caster] = self.energy[caster].saturating_add(gain).min(cap);
                self.spell_damage(caster as i32, j, 32767, 3);
            }
            _ => {
                let taken = eff.p0.min(self.energy[j]).max(0);
                self.energy[j] -= taken;
                if eff.p2 > 0 && taken > 0 {
                    let dealt = ((taken as i64 * eff.p2 as i64 + 50) / 100).min(32767) as i32;
                    self.spell_damage(caster as i32, j, dealt, eff.p3);
                }
                if eff.p1 == 2 {
                    let cap = cap_of(self, caster);
                    self.energy[caster] = self.energy[caster].saturating_add(taken).min(cap);
                }
            }
        }
    }

    pub fn spell_effect(&mut self, caster: usize, eff: Effect, tx: i32, ty: i32, target: i32) -> Option<Unhandled> {
        let recv = self.valid_unit(target).filter(|&j| self.alive[j] != 0);
        match eff.kind {
            K_CHAIN => {
                if let Some(j) = recv.filter(|&j| !self.turned_away(caster, j)) {
                    self.chain_start(caster, j, eff);
                }
                None
            }
            K_ZONE => {
                self.zone_start(caster, tx, ty, eff, target);
                None
            }
            K_DOT => {
                if let Some(j) = recv.filter(|&j| !self.turned_away(caster, j)) {
                    self.dot_effect(caster, j, eff);
                }
                None
            }
            K_STATUS => {
                let code = eff.p0 as usize;
                let pierce = self.status_flag(code) & STATUS_PIERCES_IMMUNITY != 0;
                if let Some(j) = recv.filter(|&j| pierce || !self.turned_away(caster, j)) {
                    if self.status_flag(code) & STATUS_SETS_SPEED != 0 {
                        self.spell.hex_speed[j] = eff.p2;
                    }
                    if code == BLIND {
                        let pct = if eff.p2 <= 0 { 100 } else { eff.p2.min(100) };
                        let held = status::status_left(self, j, BLIND) > 0;
                        self.spell.blind_pct[j] = if held { self.spell.blind_pct[j].max(pct) } else { pct };
                    }
                    self.status_with_source(caster, j, code, eff.p1, SLOW_NONE);
                }
                None
            }
            K_ATTACK => recv
                .filter(|&j| j != caster && self.hostile_players(self.player[caster], self.player[j]))
                .map(|j| Unhandled::Strike { caster, target: j, pct: eff.p0, steal: eff.p1 }),
            K_TIMED_STAT => {
                if let Some(j) = recv.filter(|&j| !self.turned_away(caster, j)) {
                    let key = self.effect_key();
                    self.timed_stat_keyed(j, eff, key);
                }
                None
            }
            K_RESOURCE => {
                if let Some(j) = recv {
                    self.resource_effect(caster, j, eff);
                }
                None
            }
            K_DISPLACE => {
                self.displace_effect(caster, eff, tx, ty, target);
                None
            }
            K_WALL => {
                self.wall_effect(caster, eff, tx, ty);
                None
            }
            K_POINT_MOVE => {
                self.point_move_effect(caster, tx, ty);
                None
            }
            K_REFRESH => {
                self.refresh_effect(caster, eff);
                None
            }
            K_DAMAGE_BY => {
                self.damage_by_effect(caster, eff, target);
                None
            }
            K_ITEM_FORM => {
                self.item_form_effect(caster, eff);
                None
            }
            K_EXECUTE => {
                self.execute_effect(caster, eff, target);
                None
            }
            K_AOE => self.aoe_effect(caster, eff, tx, ty),
            other => Some(Unhandled::OtherModule(other)),
        }
    }

    pub fn apply_effects(&mut self, caster: usize, ability: usize, tx: i32, ty: i32, target: i32) -> Vec<Unhandled> {
        let Some(ab) = self.cat.abilities.get(ability).copied() else { return Vec::new() };
        let mut unhandled = Vec::new();
        for k in 0..usize::from(ab.effect_count) {
            let Some(eff) = self.cat.effects.get(ab.effect_first as usize + k).copied() else { break };
            self.spell.cur_ai = ability as i32;
            self.spell.cur_eff = k as i32;
            if let Some(u) = self.spell_effect(caster, eff, tx, ty, target) {
                unhandled.push(u);
            }
        }
        unhandled
    }
}

pub struct EffectRuntime {
    pub unhandled: Vec<Unhandled>,
}

impl SpellHooks for EffectRuntime {
    fn dot_damage(&mut self, w: &mut EngineWorld, source: i32, target: usize, amount: i32, dtype: i32) {
        w.spell_damage(source, target, amount, dtype);
    }

    fn channel_pulse(&mut self, w: &mut EngineWorld, unit: usize, ability: usize) {
        let (x, y, t) = (w.channel_x[unit], w.channel_y[unit], w.channel_target[unit]);
        self.unhandled.extend(w.apply_effects(unit, ability, x, y, t));
    }

    fn finish_cast(&mut self, w: &mut EngineWorld, unit: usize, ability: usize, x: i32, y: i32, target: i32) {
        self.unhandled.extend(w.apply_effects(unit, ability, x, y, target));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_attack_bit_shifts_past_the_kind_bits() {
        use super::super::world::MAX_PLAYERS;
        assert_eq!(SPELL_ATTACK_SHIFT, 2);
        assert_eq!(MAX_PLAYERS, 16);
    }
}

impl EngineWorld {
    pub(crate) fn aoe_effect(&mut self, caster: usize, eff: Effect, tx: i32, ty: i32) -> Option<Unhandled> {
        let ai = self.spell.cur_ai.max(0) as usize;
        let first = self.spell.cur_eff.max(0) as usize;
        let Some(ab) = self.cat.abilities.get(ai).copied() else { return None };
        let n = eff.p2.max(0) as usize;
        let inners: Vec<(usize, Effect)> = (1..=n).filter_map(|e| self.cat.effects.get(ab.effect_first as usize + first + e).copied().map(|eff| (first + e, eff))).collect();
        if eff.p1 & 16 != 0 {
            let (x, y) = (self.pos_x[caster], self.pos_y[caster]);
            for (index, inner) in inners {
                self.spell.cur_eff = index as i32;
                if let Some(u) = self.spell_effect(caster, inner, x, y, caster as i32) {
                    return Some(u);
                }
            }
            return None;
        }
        if eff.p1 & 8 != 0 || (eff.p3 as u32) & !0xFFF != 0 {
            return Some(Unhandled::OtherModule(eff.kind));
        }
        let (cx, cy) = if eff.p1 & 4 != 0 { (self.pos_x[caster], self.pos_y[caster]) } else { (tx, ty) };
        let radius = fixed::from_milli(eff.p0) as i64;
        let land_only = eff.p1 & 1 != 0;
        let p = self.player[caster];
        let wanted = (eff.p3 as u32) & 0xFFF;
        let structure: u32 = 1 << 6;
        let mut picked: Vec<usize> = Vec::new();
        for j in 0..self.n {
            if picked.len() >= AOE_CAP {
                break;
            }
            if self.alive[j] == 0 {
                continue;
            }
            let (dx, dy) = ((self.pos_x[j] - cx) as i64, (self.pos_y[j] - cy) as i64);
            if dx * dx + dy * dy > radius * radius {
                continue;
            }
            let friend = !self.hostile_players(p, self.player[j]);
            let team_ok = match eff.p1 & 3 {
                0 => !friend,
                1 => friend,
                2 => friend && j != caster,
                _ => true,
            };
            let kind_ok = if wanted == 0 { self.filter[j] & structure == 0 } else { self.filter[j] & wanted == wanted };
            let airborne = self.flying[j] != 0;
            if !team_ok || !kind_ok || (land_only && airborne) || self.turned_away(caster, j) {
                continue;
            }
            picked.push(j);
        }
        let mut first_unhandled = None;
        for j in picked {
            let (x, y) = (self.pos_x[j], self.pos_y[j]);
            for &(index, inner) in &inners {
                self.spell.cur_eff = index as i32;
                if let Some(u) = self.spell_effect(caster, inner, x, y, j as i32) {
                    first_unhandled.get_or_insert(u);
                }
            }
        }
        first_unhandled
    }
}
