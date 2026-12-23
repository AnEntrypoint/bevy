use crate::seam::{PlayerId, UnitView};

use super::aggro::{self, TICKS_PER_SECOND};
use super::buckets::rebucket;
use super::chase;
use super::data::reader::EFFECT_STAT;
use super::data::types::{Effect, Unit, SKILL_RANKS};
use super::facing::FULL_TURN;
use super::fixed;
use super::hash;
use super::inventory::{smod_add, touch};
use super::orders::dispatch;
use super::orders::memory;
use super::orders::queue::QUEUE_MAX;
use super::refusal::Refusal;
use super::spawn::{self, SpawnHooks};
use super::spawn_groups;
use super::spell::{APPLIED, FLAG_PASSIVE, FLAG_PASSIVE_STATS};
use super::world::{EngineWorld, ABILITY_SLOTS, MAX_PLAYERS, TALLY_NAMES};

struct PassiveRefresh;

impl SpawnHooks for PassiveRefresh {
    fn refresh_passives(&mut self, w: &mut EngineWorld, unit: usize) {
        w.refresh_passives(unit);
    }
}

fn param_mut(eff: &mut Effect, param: u8) -> &mut i32 {
    match param {
        0 => &mut eff.p0,
        1 => &mut eff.p1,
        2 => &mut eff.p2,
        _ => &mut eff.p3,
    }
}

pub fn shown_health(hp: i32, hp_max: i32) -> (i32, i32) {
    if hp_max >= 0 {
        return (hp, hp_max);
    }
    let (full, most) = (i64::from(hp as u32), i64::from(hp_max as u32));
    let top = i64::from(i32::MAX);
    ((full.min(most) * top / most) as i32, i32::MAX)
}

impl EngineWorld {
    pub fn unit_live(&self, i: usize) -> bool {
        i < self.n && self.alive[i] != 0
    }

    pub fn classify(&self, def: &Unit) -> u8 {
        spawn::classify(def)
    }

    pub fn order_unit(&mut self, i: usize, x: i32, y: i32) -> Result<(), String> {
        dispatch::order_unit(self, i, x, y)
    }

    pub fn order_all(&mut self, player: PlayerId, x: i32, y: i32) -> Result<(), String> {
        dispatch::order_all(self, player, x, y);
        Ok(())
    }

    pub fn order(&mut self, i: usize, x: i32, y: i32) {
        dispatch::order(self, i, x, y);
    }

    pub fn save_order(&mut self, i: usize, x: i32, y: i32) -> bool {
        memory::save_order(self, i, x, y)
    }

    pub fn restore_order(&mut self, i: usize) -> bool {
        let alive = self.unit_live(i);
        memory::restore_order(self, i, alive, dispatch::order)
    }

    pub fn adopt_order_queue(&mut self, old: &EngineWorld, i: usize) {
        self.order_queue.clear(i);
        for (kind, x, y, target) in old.order_queue.queued(i) {
            let slot = i * QUEUE_MAX + usize::from(self.order_queue.len[i]);
            self.order_queue.kind[slot] = kind;
            self.order_queue.x[slot] = x;
            self.order_queue.y[slot] = y;
            self.order_queue.target[slot] = target;
            self.order_queue.len[i] += 1;
        }
    }

    pub fn set_aggro(&mut self, i: usize, target: usize, hold: u32) {
        aggro::set_aggro(self, i, target, hold);
    }

    pub fn set_hold_override(&mut self, i: usize, hold: Option<bool>) -> Result<(), &'static str> {
        aggro::set_hold_override(self, i, hold)
    }

    pub fn set_class_override(&mut self, i: usize, class: Option<u8>) -> Result<(), &'static str> {
        aggro::set_class_override(self, i, class)
    }

    pub fn chase_set(&mut self, i: usize, target: i32, kind: u8, x: i32, y: i32) {
        chase::chase_set(self, i, target, kind, x, y);
    }

    pub fn join_spawn_group(&mut self, i: usize) -> Result<(), &'static str> {
        spawn_groups::join_spawn_group(self, i)
    }

    pub fn set_group_home(&mut self, i: usize, x: i32, y: i32) -> Result<(), &'static str> {
        spawn_groups::set_group_home(self, i, x, y)
    }

    pub fn set_respawn_kind(&mut self, i: usize, kind: u32) -> Result<(), &'static str> {
        spawn_groups::set_respawn_kind(self, i, kind)
    }

    pub fn set_respawn_heading(
        &mut self,
        i: usize,
        heading: Option<i32>,
    ) -> Result<(), &'static str> {
        spawn_groups::set_respawn_heading(self, i, heading)
    }

    pub fn set_attributed_respawn(
        &mut self,
        i: usize,
        delay_s: Option<u32>,
    ) -> Result<(), &'static str> {
        if !self.is_attributed(i) || self.unit_live(i) || self.attributed.waiting[i] != 1 {
            return Err("not a dead attributed");
        }
        self.attributed.respawn_at[i] = match delay_s {
            Some(s) => self.ticks.wrapping_add(s.saturating_mul(TICKS_PER_SECOND)),
            None => u32::MAX,
        };
        Ok(())
    }

    pub fn spawn_for(&mut self, player: PlayerId, kind: u32, x: i32, y: i32) -> Option<usize> {
        spawn::spawn_for(self, &mut PassiveRefresh, player, kind, x, y)
    }

    pub fn spawn_at(&mut self, index: usize, kind: u32, player: PlayerId, x: i32, y: i32) -> bool {
        spawn::spawn_at(self, &mut PassiveRefresh, index, kind, player, x, y)
    }

    pub fn spawn_image(
        &mut self,
        caster: usize,
        x: i32,
        y: i32,
        life: i32,
        out: i32,
        inc: i32,
    ) -> Option<usize> {
        if caster >= self.n || self.type_of[caster] < 0 {
            return None;
        }
        let kind = self.type_of[caster] as u32;
        let player = self.player[caster];
        let j = self.spawn_for(player, kind, x, y)?;
        self.hp_max[j] = self.hp_max[caster];
        self.hp[j] = self.hp_max[caster];
        self.damage[j] = self.damage[caster];
        self.armor[j] = self.armor[caster];
        self.speed[j] = self.speed[caster];
        self.lengthen_image_reach(j, caster);
        self.spell.ill_out[j] = out.max(1);
        self.spell.ill_in[j] = inc.max(1);
        self.expiry.expires[j] = self.ticks.wrapping_add(life.max(1) as u32);
        touch(self, j);
        Some(j)
    }

    pub fn refresh_passives(&mut self, i: usize) {
        let mut changed = false;
        for slot in 0..ABILITY_SLOTS {
            let idx = i * ABILITY_SLOTS + slot;
            let ai = self.abil_idx[idx];
            if ai < 0 {
                continue;
            }
            let ai = ai as usize;
            let ability = self.cat.abilities[ai];
            let learned = ability.skill.is_none() || self.abil_rank[idx] > 0;
            let ext = self.cat.ext.get(ai).copied().unwrap_or_default();
            if ext.flags & (FLAG_PASSIVE | FLAG_PASSIVE_STATS) == 0 {
                continue;
            }
            for k in 0..usize::from(ability.effect_count).min(APPLIED) {
                if self.cat.effects[ability.effect_first as usize + k].kind != EFFECT_STAT {
                    continue;
                }
                let eff = self.resolved_effect(i, ai, k);
                let want = if learned { eff.p1 } else { 0 };
                let at = idx * APPLIED + k;
                let delta = want - self.spell.applied[at];
                if delta != 0 {
                    self.spell.applied[at] = want;
                    smod_add(self, i, eff.p0 as usize, delta);
                    changed = true;
                }
            }
        }
        if changed {
            self.apply_attr_stats(i);
        }
    }

    pub fn resolved_effect(&self, caster: usize, ai: usize, idx: usize) -> Effect {
        let first = self.cat.abilities[ai].effect_first as usize;
        let mut eff = self.cat.effects[first + idx];
        let Some(ext) = self.cat.ext.get(ai) else {
            return eff;
        };
        let rank = self.rank_of(caster, ai).clamp(1, SKILL_RANKS) - 1;
        for s in ext
            .scaled
            .iter()
            .filter(|s| s.used && usize::from(s.effect) == idx)
        {
            *param_mut(&mut eff, s.param) = s.values[rank];
        }
        for m in ext.mods.iter().filter(|m| {
            m.used && usize::from(m.effect) == idx && (self.spell.upg[caster] >> m.cond) & 1 != 0
        }) {
            let p = param_mut(&mut eff, m.param);
            *p = if m.mode == 1 {
                *p + (i64::from(*p) * i64::from(m.delta) / 100) as i32
            } else {
                *p + m.delta
            };
        }
        eff
    }

    pub fn set_heading(&mut self, i: usize, heading: i32) -> bool {
        if i >= self.n {
            return false;
        }
        self.heading[i] = heading.rem_euclid(FULL_TURN);
        true
    }

    pub fn set_turn_rate(&mut self, i: usize, deg_per_s: i32) -> bool {
        if i >= self.n {
            return false;
        }
        let per_tick = if deg_per_s <= 0 {
            0
        } else {
            ((i64::from(deg_per_s) * i64::from(FULL_TURN) / 360) / i64::from(TICKS_PER_SECOND))
                .clamp(1, i64::from(FULL_TURN / 2)) as i32
        };
        self.turn_step[i] = per_tick;
        true
    }

    pub fn set_hold_fire(&mut self, i: usize, on: bool) -> bool {
        if i >= self.n {
            return false;
        }
        self.hold_fire[i] = u8::from(on);
        true
    }

    pub fn set_strike_on_move(&mut self, i: usize, on: bool) -> bool {
        if i >= self.n {
            return false;
        }
        self.strike_on_move[i] = u8::from(on);
        true
    }

    pub fn set_base_period(&mut self, i: usize, ticks: i32) -> bool {
        if !self.unit_live(i) || ticks <= 0 {
            return false;
        }
        self.period[i] = ticks;
        touch(self, i);
        true
    }

    pub fn remove_unit(&mut self, i: usize) -> bool {
        if !self.unit_live(i) {
            return false;
        }
        self.alive[i] = 0;
        touch(self, i);
        rebucket(self);
        true
    }

    pub fn revive_unit(&mut self, i: usize, x: i32, y: i32) -> bool {
        if i >= self.n || self.alive[i] != 0 || self.is_vacant(i) {
            return false;
        }
        let (x, y) = dispatch::clamp_to_grid(self, x, y);
        self.alive[i] = 1;
        self.pos_x[i] = x;
        self.pos_y[i] = y;
        self.tgt_x[i] = x;
        self.tgt_y[i] = y;
        self.vel_x[i] = 0;
        self.vel_y[i] = 0;
        self.routed[i] = 0;
        self.blocked[i] = 0;
        touch(self, i);
        rebucket(self);
        true
    }

    pub fn set_position(&mut self, i: usize, x: i32, y: i32) -> bool {
        if !self.unit_live(i) {
            return false;
        }
        let (x, y) = dispatch::clamp_to_grid(self, x, y);
        self.pos_x[i] = x;
        self.pos_y[i] = y;
        touch(self, i);
        rebucket(self);
        true
    }

    pub fn set_health(&mut self, i: usize, hp: i32, hp_max: i32) -> bool {
        if !self.unit_live(i) {
            return false;
        }
        self.hp[i] = hp;
        self.hp_max[i] = hp_max;
        true
    }

    pub fn set_owner(&mut self, i: usize, p: PlayerId) -> Result<(), Refusal> {
        if !self.unit_live(i) {
            return Err(self.reject(Refusal::NoTarget));
        }
        if usize::from(p) >= MAX_PLAYERS {
            return Err(self.reject(Refusal::InvalidPlayer));
        }
        self.player[i] = p;
        if self.fog {
            let divisor = self
                .attributed
                .rule("night_sight_divisor")
                .unwrap_or(1)
                .max(1);
            self.vision_refresh(divisor);
        }
        Ok(())
    }

    pub fn set_team(&mut self, p: PlayerId, team: u8) -> Result<(), Refusal> {
        if usize::from(p) >= MAX_PLAYERS {
            return Err(self.reject(Refusal::InvalidPlayer));
        }
        if usize::from(team) >= MAX_PLAYERS {
            return Err(self.reject(Refusal::InvalidTeam));
        }
        let pi = usize::from(p);
        self.team[pi] = team;
        for q in 0..MAX_PLAYERS {
            if self.team[q] == team {
                self.vision[pi] |= 1 << q;
                self.vision[q] |= 1 << pi;
            } else {
                self.vision[pi] &= !(1 << q);
                self.vision[q] &= !(1 << pi);
            }
        }
        Ok(())
    }

    pub fn set_alliance(&mut self, a: PlayerId, b: PlayerId, on: bool) -> Result<(), Refusal> {
        if usize::from(a) >= MAX_PLAYERS || usize::from(b) >= MAX_PLAYERS {
            return Err(self.reject(Refusal::InvalidPlayer));
        }
        if a == b {
            return Ok(());
        }
        let (ai, bi) = (usize::from(a), usize::from(b));
        if on {
            self.alliance[ai] |= 1 << bi;
            self.alliance[bi] |= 1 << ai;
        } else {
            self.alliance[ai] &= !(1 << bi);
            self.alliance[bi] &= !(1 << ai);
        }
        Ok(())
    }

    pub fn unit_views(&self, player: PlayerId) -> Vec<UnitView> {
        (0..self.n)
            .filter(|&i| self.alive[i] != 0 && self.visible(player, i, &|_, _| false))
            .map(|i| UnitView {
                id: i as u32,
                x: fixed::to_int(self.pos_x[i]),
                y: fixed::to_int(self.pos_y[i]),
                hp: shown_health(self.hp[i], self.hp_max[i]).0,
                owner: self.player[i],
                kind: self.kind[i],
            })
            .collect()
    }

    pub fn state_hash(&self) -> u64 {
        hash::state_hash(self)
    }

    pub fn player(&self, i: usize) -> PlayerId {
        if i >= self.n {
            0
        } else {
            self.player[i]
        }
    }

    pub fn counter(&self, i: usize, name: &str) -> i64 {
        self.counters
            .get(&(i, name.to_string()))
            .copied()
            .unwrap_or(0)
            + TALLY_NAMES.iter().position(|&n| n == name).map_or(0, |kind| self.tallies.get(i).map_or(0, |t| t[kind]))
    }
}
