use super::api_items::ItemRequest;
use super::api_rules::Slot;
use super::combat::damage::magic_scaled;
use super::combat::strike::{dist2, is_structure};
use super::combat::targeting::hostile;
use super::data::types::{Effect, SKILL_RANKS};
use super::fixed;
use super::inventory::touch;
use super::movement::isqrt;
use super::orders::dispatch::{clamp_to_grid, move_fixed};
use super::projectiles::launch_missile;
use super::refusal::Refusal;
use super::seam::Casting;
use super::spell::{AbilityExt, FLAG_CASTABLE_WITHOUT_SKILL, SCALED_CAST_POINT, SCALED_CAST_RANGE, SCALED_CHANCE, SCALED_PERIOD, STATUS_PIERCES_IMMUNITY, S_CAST_RANGE, S_CDR, TARGET_UNIT, TARGET_UNIT_OR_POINT};
use super::status::{self, EFFECT_STUN};
use super::world::{EngineWorld, ABILITY_SLOTS, BUFF_SLOTS, ORDER_STOP};

const EFFECT_SPAWN: u16 = 3;
const EFFECT_CREATE_HEALER: u16 = 7;
const MOD_COOLDOWN: u8 = 250;
const MOD_ENERGY: u8 = 251;
const MOD_RANGE: u8 = 252;
const MOD_CAST_POINT: u8 = 253;
const MOD_CHARGE_RESTORE: u8 = 254;
const AREA_BUF: usize = 289 * 8;

impl EngineWorld {
    pub fn cast_index(&mut self, i: usize, ai: usize, cd: Slot, target: i32, x: i32, y: i32) -> bool {
        let ability = self.cat.abilities[ai];
        let rank = match cd {
            Slot::Ability(k) => Some(self.abil_rank[k] as usize),
            Slot::Item(_) => None,
        };
        let (energy_cost, cooldown_ticks) = match (ability.skill.as_ref(), rank) {
            (Some(skill), Some(rank)) if rank > 0 => (skill.energy[rank - 1], skill.cooldown[rank - 1]),
            (Some(_), Some(_)) => {
                self.refuse(Refusal::NotLearned);
                return false;
            }
            (None, Some(0)) if self.is_attributed(i) && self.ext_of(ai).flags & FLAG_CASTABLE_WITHOUT_SKILL == 0 => {
                self.refuse(Refusal::NotLearned);
                return false;
            }
            _ => (ability.energy, ability.cooldown),
        };
        let (energy_cost, cooldown_ticks) = self.cast_costs(i, ai, energy_cost, cooldown_ticks);
        if self.slot_cooldown(cd) > 0 { self.refuse(Refusal::Cooldown); return false; }
        if let Slot::Ability(k) = cd {
            if !self.has_charge(k, ai) { self.refuse(Refusal::Cooldown); return false; }
        }
        if self.energy[i] < energy_cost { self.refuse(Refusal::Energy); return false; }
        let live_unit = target >= 0 && (target as usize) < self.n && self.alive[target as usize] != 0;
        let target = if ability.target == TARGET_UNIT_OR_POINT && !live_unit { -1 } else { target };
        let (tx, ty): (i32, i32) = match ability.target {
            0 => (self.pos_x[i], self.pos_y[i]),
            TARGET_UNIT_OR_POINT if live_unit => (self.pos_x[target as usize], self.pos_y[target as usize]),
            TARGET_UNIT => {
                if target < 0 || target as usize >= self.n || self.alive[target as usize] == 0 { self.refuse(Refusal::NoTarget); return false; }
                (self.pos_x[target as usize], self.pos_y[target as usize])
            }
            _ => (x, y),
        };
        let first = ability.effect_first as usize;
        let count = ability.effect_count as usize;
        let spawns = self.cat.effects[first..first + count].iter().any(|e| e.kind == EFFECT_SPAWN);
        if spawns && !self.has_free_slot() { self.refuse(Refusal::NoSpawnSlot); return false; }
        let heals = self.cat.effects[first..first + count].iter().any(|e| e.kind == EFFECT_CREATE_HEALER);
        if heals && self.free_healer().is_none() { self.refuse(Refusal::NoHealerSlot); return false; }
        if ability.is_projectile() && self.missiles.free().is_none() { self.refuse(Refusal::NoMissileSlot); return false; }
        let absorbed = self.absorbs_cast(i, ai, target);
        self.stats.casts += 1;
        self.last_cast[i] = (target, x, y);
        if !absorbed { self.logs.push_cast(i as u32, ai as u16); }
        if let Slot::Ability(k) = cd { self.spend_charge(i, k, ai); }
        self.energy[i] -= energy_cost;
        self.set_slot_cooldown(cd, cooldown_ticks);
        if absorbed { return true; }
        let channelled = self.cat.channels.get(ai).is_some_and(|c| c.channelled);
        let point = self.cast_point_of(i, ai);
        if channelled {
            self.start_channel(i, ai, tx, ty, target);
        } else if point > 0 {
            self.start_cast_point(i, ai, tx, ty, target, point);
        } else {
            self.finish_cast(i, ai, tx, ty, target);
        }
        true
    }

    pub fn damage_area(&mut self, caster: i32, p: u8, dmg: i32, rad: i32, x: i32, y: i32) {
        if dmg <= 0 { return; }
        for j in self.gather(x, y, rad) {
            let j = j as usize;
            if j as i32 == caster || self.alive[j] == 0 || !hostile(self, p, self.player[j]) { continue; }
            let scaled = magic_scaled(dmg, self.magic_keep[j]);
            self.hurt_typed(j, scaled, caster);
        }
    }

    pub fn move_caster(&mut self, caster: usize, cap_milli: i32, path: [i32; 3], tx: i32, ty: i32) {
        if status::rooted(self, caster) { self.refuse(Refusal::Rooted); return; }
        let diagonal2 = (self.grid.w as i64 * 1000).pow(2) + (self.grid.h as i64 * 1000).pow(2);
        if cap_milli <= 0 || (cap_milli as i64).pow(2) > diagonal2 { self.refuse(Refusal::MoveRange); return; }
        let cap = fixed::from_milli(cap_milli) as i64;
        let (cx, cy) = (self.pos_x[caster] as i64, self.pos_y[caster] as i64);
        let (dx, dy) = (tx as i64 - cx, ty as i64 - cy);
        let d2 = dx * dx + dy * dy;
        let (nx, ny) = if d2 <= cap * cap {
            (tx, ty)
        } else {
            let d = isqrt(d2);
            ((cx + dx * cap / d) as i32, (cy + dy * cap / d) as i32)
        };
        let start = (self.pos_x[caster], self.pos_y[caster]);
        if !self.teleport(caster, nx, ny) { self.refuse(Refusal::NoTeleport); return; }
        if path[0] > 0 && path[1] != 0 {
            let end = (self.pos_x[caster], self.pos_y[caster]);
            self.path_hits(caster, start, end, path);
        }
    }

    pub fn buff_unit(&mut self, caster: i32, p: u8, j: usize, kind: i32, ticks: i32, remove: bool) {
        if j >= self.n || self.alive[j] == 0 || kind < 0 { return; }
        if remove { self.clear_buff(j, kind); return; }
        if j as i32 == caster || !hostile(self, p, self.player[j]) { return; }
        self.apply_buff(j, kind, ticks);
    }

    pub fn friendly_request_effect(&mut self, caster: usize, target: i32) {
        if target < 0 || target as usize >= self.n { return; }
        self.item_requests.push(ItemRequest::Carry { caster, target: target as usize });
    }

    pub fn status_effect_from(&mut self, caster: usize, eff: Effect, target: i32) {
        if target < 0 || target as usize >= self.n { return; }
        let j = target as usize;
        let code = (eff.kind as usize).saturating_sub(EFFECT_STUN as usize);
        let pierces = self.spell.status_flags.get(code).copied().unwrap_or(0) & STATUS_PIERCES_IMMUNITY != 0;
        if pierces || !self.turned_away(caster, j) {
            let ticks = if eff.p2 > 0 && self.is_attributed(j) { eff.p2 } else { eff.p0 };
            self.status_with_source(caster, j, code, ticks, eff.p1);
        }
    }

    pub fn issue_order(&mut self, caster: usize, order: i32, point: i32, tx: i32, ty: i32, target: i32) {
        let r = if target >= 0 && (target as usize) < self.n { target as usize } else { caster };
        if self.alive[r] == 0 { self.refuse(Refusal::NoTarget); return; }
        let stop = i32::from(ORDER_STOP);
        let (x, y) = match order {
            o if o == stop && point == 1 => (tx, ty),
            o if o == stop => (self.pos_x[caster], self.pos_y[caster]),
            _ => (self.pos_x[r], self.pos_y[r]),
        };
        move_fixed(self, r, x, y);
    }

    pub fn remove_behaviour(&mut self, caster: usize, kind: i32, rad: i32, x: i32, y: i32, cost: i32) -> Result<(), Refusal> {
        if caster >= self.n || self.alive[caster] == 0 { return Err(self.reject(Refusal::NoTarget)); }
        if cost > 0 { self.spend_energy(caster, cost)?; }
        for j in self.gather(x, y, rad) {
            let j = j as usize;
            if self.alive[j] != 0 { self.clear_buff(j, kind); }
        }
        Ok(())
    }

    pub fn shield_bonus_locked(&mut self, caster: usize, target: i32, amount: i32, duration: i32, lock: i32) {
        if caster >= self.n { self.refuse(Refusal::NoTarget); return; }
        let r = if target >= 0 && (target as usize) < self.n { target as usize } else { caster };
        if self.alive[r] == 0 { self.refuse(Refusal::NoTarget); return; }
        if lock > 0 && self.is_attributed(r) {
            if self.ticks < self.shield_lock[r] { return; }
            self.shield_lock[r] = self.ticks.saturating_add(lock as u32);
        }
        if amount > 0 {
            let added = fixed::from_int(amount);
            self.shield[r] = self.shield[r].saturating_add(added);
            if duration > 0 {
                self.shield_timed[r] = self.shield_timed[r].saturating_add(added);
                self.shield_until[r] = self.ticks.saturating_add(duration as u32);
            }
            touch(self, r);
        }
    }

    pub fn vital_fraction(&mut self, caster: usize, target: i32, vital: i32, frac: i32, mode: i32, of_max: i32) {
        if caster >= self.n { self.refuse(Refusal::NoTarget); return; }
        let r = if target >= 0 && (target as usize) < self.n { target as usize } else { caster };
        if self.alive[r] == 0 { self.refuse(Refusal::NoTarget); return; }
        let life = vital == 0;
        let base = match (life, of_max == 0) {
            (true, true) => self.hp[r],
            (true, false) => self.hp_max[r],
            (false, true) => self.shield[r],
            (false, false) => self.shield_max[r],
        };
        let amount = ((i64::from(base) * i64::from(frac)) >> 16) as i32;
        let current = if life { self.hp[r] } else { self.shield[r] };
        let next = if mode == 0 { current.wrapping_sub(amount) } else { amount };
        if life {
            self.set_life(r, next, caster as i32);
        } else {
            self.shield[r] = next.max(0);
            touch(self, r);
        }
    }

    pub fn rank_of(&self, unit: usize, ai: usize) -> usize {
        if self.spell.rank_override > 0 { return self.spell.rank_override as usize; }
        let base = unit * ABILITY_SLOTS;
        match (base..base + ABILITY_SLOTS).find(|&k| self.abil_idx[k] == ai as i32) {
            Some(k) if self.cat.abilities[ai].skill.is_some() => self.abil_rank[k] as usize,
            Some(_) | None => 1,
        }
    }

    pub fn ext_of(&self, ai: usize) -> AbilityExt {
        self.cat.ext.get(ai).copied().unwrap_or_default()
    }

    fn upgrade_on(&self, unit: usize, cond: u8) -> bool {
        (self.spell.upg[unit] >> cond) & 1 != 0
    }

    pub fn ability_field(&self, caster: usize, ai: usize, which: u8, base: i32) -> i32 {
        let Some(ext) = self.cat.ext.get(ai) else { return base };
        let rank = self.rank_of(caster, ai).clamp(1, SKILL_RANKS) - 1;
        let scaled_code = match which { MOD_RANGE => Some(SCALED_CAST_RANGE), SCALED_PERIOD | SCALED_CHANCE => Some(which), _ => None };
        let mut v = base;
        if let Some(code) = scaled_code {
            if let Some(s) = ext.scaled.iter().find(|s| s.used && s.effect == code) { v = s.values[rank]; }
        }
        let field = match which { SCALED_PERIOD | SCALED_CHANCE => None, other => Some(other) };
        if let Some(field) = field {
            for m in ext.mods.iter().filter(|m| m.used && m.effect == field && self.upgrade_on(caster, m.cond)) {
                v = if m.mode == 1 { v + (i64::from(v) * i64::from(m.delta) / 100) as i32 } else { v + m.delta };
            }
        }
        v
    }

    pub fn cast_costs(&self, caster: usize, ai: usize, energy: i32, cooldown: i32) -> (i32, i32) {
        let energy = self.ability_field(caster, ai, MOD_ENERGY, energy).max(0);
        let cooldown = self.ability_field(caster, ai, MOD_COOLDOWN, cooldown).max(0);
        let cdr = i64::from(status::bounded_stat(self, caster, S_CDR));
        (energy, (i64::from(cooldown) * (100 - cdr) / 100) as i32)
    }

    fn cast_point_of(&self, caster: usize, ai: usize) -> i32 {
        let ext = self.ext_of(ai);
        let rank = self.rank_of(caster, ai).clamp(1, SKILL_RANKS) - 1;
        let mut v = i32::from(ext.cast_point);
        if let Some(s) = ext.scaled.iter().find(|s| s.used && s.effect == SCALED_CAST_POINT) { v = s.values[rank]; }
        for m in ext.mods.iter().filter(|m| m.used && m.effect == MOD_CAST_POINT && self.upgrade_on(caster, m.cond)) {
            v = if m.mode == 1 { v + (i64::from(v) * i64::from(m.delta) / 100) as i32 } else { v + m.delta };
        }
        v.max(0)
    }

    pub fn cast_under_way(&self, i: usize) -> Option<Casting> {
        let left = self.channel_left[i];
        let ai = usize::try_from(self.channel_ai[i]).ok().filter(|&ai| left > 0 && ai < self.cat.abilities.len())?;
        let channel = self.cat.channels.get(ai).filter(|channel| channel.channelled);
        let ticks = channel.map_or_else(|| self.cast_point_of(i, ai), |channel| channel.duration).max(left);
        Some(Casting { started: self.ticks.saturating_sub(1 + (ticks - left) as u32), ticks: ticks as u32, channelled: channel.is_some() })
    }

    fn max_charges(&self, ai: usize) -> i32 {
        self.ext_of(ai).charges
    }

    fn has_charge(&self, k: usize, ai: usize) -> bool {
        self.max_charges(ai) == 0 || self.spell.charge_n[k] != 0
    }

    fn spend_charge(&mut self, i: usize, k: usize, ai: usize) {
        let max = self.max_charges(ai);
        if max == 0 { return; }
        if self.spell.charge_n[k] < 0 { self.spell.charge_n[k] = max; }
        if self.spell.charge_n[k] == max {
            self.spell.charge_t[k] = self.charge_restore_ticks(i, ai);
        }
        self.spell.charge_n[k] -= 1;
    }

    pub fn charge_wait(&self, unit: usize, slot: usize) -> i32 {
        let k = unit * ABILITY_SLOTS + slot;
        let charged = self.ability_in_slot(unit, slot).is_some_and(|ai| self.max_charges(ai) > 0);
        if charged && self.spell.charge_n[k] == 0 { self.spell.charge_t[k].max(1) } else { 0 }
    }

    pub fn charge_restore_ticks(&self, i: usize, ai: usize) -> i32 {
        self.ability_field(i, ai, MOD_CHARGE_RESTORE, self.ext_of(ai).charge_restore).max(1)
    }

    pub fn cast_range_of(&self, caster: usize, ai: usize) -> i32 {
        let range = self.ability_field(caster, ai, MOD_RANGE, self.ext_of(ai).cast_range).max(0);
        if range > 0 { range + status::stat(self, caster, S_CAST_RANGE) + self.worn_cast_range(caster, ai) } else { 0 }
    }

    fn slot_cooldown(&self, cd: Slot) -> i32 {
        match cd { Slot::Ability(k) => self.abil_cd[k], Slot::Item(k) => self.item_cd[k] }
    }

    fn set_slot_cooldown(&mut self, cd: Slot, ticks: i32) {
        match cd { Slot::Ability(k) => self.abil_cd[k] = ticks, Slot::Item(k) => self.item_cd[k] = ticks }
    }

    fn start_channel(&mut self, i: usize, ai: usize, tx: i32, ty: i32, target: i32) {
        self.channel_left[i] = self.cat.channels.get(ai).map_or(0, |c| c.duration);
        self.channel_ai[i] = ai as i32;
        self.channel_x[i] = tx;
        self.channel_y[i] = ty;
        self.channel_target[i] = target;
        self.tgt_x[i] = self.pos_x[i];
        self.tgt_y[i] = self.pos_y[i];
        self.vel_x[i] = 0;
        self.vel_y[i] = 0;
        touch(self, i);
    }

    fn start_cast_point(&mut self, i: usize, ai: usize, tx: i32, ty: i32, target: i32, ticks: i32) {
        self.start_channel(i, ai, tx, ty, target);
        self.channel_left[i] = ticks;
    }

    pub fn finish_cast(&mut self, i: usize, ai: usize, tx: i32, ty: i32, target: i32) {
        if self.cat.abilities[ai].is_projectile() {
            let mut missiles = std::mem::take(&mut self.missiles);
            launch_missile(self, &mut missiles, i, ai, tx, ty, target);
            self.missiles = missiles;
        } else {
            self.apply_effects(i, ai, tx, ty, target);
        }
    }

    fn spend_energy(&mut self, i: usize, amount: i32) -> Result<(), Refusal> {
        if i >= self.n || self.alive[i] == 0 { return Err(self.reject(Refusal::NoTarget)); }
        if amount > self.energy[i] { return Err(self.reject(Refusal::Energy)); }
        self.energy[i] -= amount.max(0);
        touch(self, i);
        Ok(())
    }

    fn gather(&self, x: i32, y: i32, rad: i32) -> Vec<u32> {
        let rad = rad.max(0);
        let rcells = (fixed::round(rad) + 1).min(8);
        let rad2 = i64::from(rad) * i64::from(rad);
        let (cx, cy) = (fixed::to_int(x), fixed::to_int(y));
        let (w, h) = (self.grid.w as i32, self.grid.h as i32);
        let mut found: Vec<(i32, u32)> = (0..self.n)
            .filter(|&j| self.alive[j] != 0)
            .filter_map(|j| {
                let (ux, uy) = (fixed::to_int(self.pos_x[j]), fixed::to_int(self.pos_y[j]));
                let inside_grid = ux >= 0 && uy >= 0 && ux < w && uy < h;
                let in_window = (ux - cx).abs() <= rcells && (uy - cy).abs() <= rcells;
                let in_radius = dist2(self.pos_x[j], self.pos_y[j], x, y) <= rad2;
                (inside_grid && in_window && in_radius).then(|| (uy * w + ux, j as u32))
            })
            .collect();
        found.sort_unstable();
        found.into_iter().take(AREA_BUF).map(|(_, j)| j).collect()
    }

    fn clear_buff(&mut self, j: usize, kind: i32) {
        if j >= self.n { return; }
        touch(self, j);
        for k in 0..BUFF_SLOTS {
            if self.buff_kind[j * BUFF_SLOTS + k] == kind { self.buff_kind[j * BUFF_SLOTS + k] = -1; }
        }
    }

    pub fn teleport(&mut self, i: usize, x: i32, y: i32) -> bool {
        if i >= self.n || self.alive[i] == 0 { return false; }
        let (x, y) = clamp_to_grid(self, x, y);
        if self.flying[i] == 0 && self.move_tree_half >= 0 && !self.obstacles.is_empty() { self.clear_trees_square(x, y, self.move_tree_half, self.move_tree_regrow); }
        if self.flying[i] == 0 && !self.grid.walkable(fixed::to_int(x), fixed::to_int(y)) { return false; }
        self.pos_x[i] = x;
        self.pos_y[i] = y;
        self.tgt_x[i] = x;
        self.tgt_y[i] = y;
        self.vel_x[i] = 0;
        self.vel_y[i] = 0;
        self.routed[i] = 0;
        self.blocked[i] = 0;
        touch(self, i);
        true
    }

    fn carried_to(&mut self, j: usize, x: i32, y: i32) {
        let (x, y) = clamp_to_grid(self, x, y);
        if self.flying[j] == 0 && !self.grid.walkable(fixed::to_int(x), fixed::to_int(y)) { return; }
        self.pos_x[j] = x;
        self.pos_y[j] = y;
        self.tgt_x[j] = x;
        self.tgt_y[j] = y;
        self.vel_x[j] = 0;
        self.vel_y[j] = 0;
        self.routed[j] = 0;
        self.blocked[j] = 0;
        self.interrupt_channel(j);
        touch(self, j);
    }

    fn path_hits(&mut self, caster: usize, start: (i32, i32), end: (i32, i32), path: [i32; 3]) {
        const CARRY: i32 = 1;
        const DAMAGE: i32 = 2;
        let half = fixed::from_milli(path[0]) as i64;
        let (sx, sy) = (start.0 as i64, start.1 as i64);
        let (dx, dy) = (end.0 as i64 - sx, end.1 as i64 - sy);
        let len = isqrt(dx * dx + dy * dy);
        if len == 0 { return; }
        let owner = self.player[caster];
        for j in 0..self.n {
            if j == caster || self.alive[j] == 0 || !hostile(self, owner, self.player[j]) || is_structure(self, j) || self.turned_away(caster, j) { continue; }
            let (wx, wy) = (self.pos_x[j] as i64 - sx, self.pos_y[j] as i64 - sy);
            let along = (wx * dx + wy * dy) / len;
            let across = (wx * dy - wy * dx) / len;
            if along < -half || along > len + half || across.abs() > half + i64::from(self.radius[j]) { continue; }
            if path[1] & DAMAGE != 0 { self.spell_damage(caster as i32, j, path[2], 2); }
            if path[1] & CARRY != 0 && self.is_attributed(j) && self.alive[j] != 0 {
                let px = end.0 as i64 + dy * across / len;
                let py = end.1 as i64 - dx * across / len;
                self.carried_to(j, px as i32, py as i32);
            }
        }
    }

    fn set_life(&mut self, j: usize, value: i32, attacker: i32) {
        self.hp[j] = value.clamp(0, self.hp_max[j]);
        touch(self, j);
        if self.hp[j] == 0 && self.alive[j] != 0 {
            self.alive[j] = 0;
            self.trig_death[j] = 1;
            self.stats.deaths += 1;
            self.settle_death(j, attacker);
        }
    }
}
