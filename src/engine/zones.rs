use super::combat::strike::dist2;
use super::combat::targeting::hostile;
use super::data::types::Effect;
use super::fixed;
use super::procs::run_effects;
use super::spell::{CHAIN_SLOTS, SCALED_PERIOD, ZONE_SLOTS};
use super::status;
use super::world::EngineWorld;

const ZONE_DELAY_MASK: i32 = (1 << 29) - 1;
const ZONE_PIN_TARGET: i32 = 1 << 29;
const ZONE_FOLLOW_CASTER: i32 = 1 << 30;
const CHAIN_TYPE_MASK: i32 = 0x00FF_FFFF;
const CHAIN_GROWTH_SHIFT: u32 = 24;

pub(crate) fn grown(damage: i32, p3: i32) -> i32 {
    let percent = (p3 >> CHAIN_GROWTH_SHIFT) & 0x7F;
    (i64::from(damage) * (100 + i64::from(percent)) / 100) as i32
}

impl EngineWorld {
    pub(crate) fn zone_start(&mut self, caster: usize, x: i32, y: i32, eff: Effect, target: i32) {
        let Some(k) = (0..ZONE_SLOTS).find(|&k| self.spell.zone_left[k] <= 0) else { return };
        self.spell.zone_left[k] = eff.p2;
        self.spell.zone_caster[k] = caster as i32;
        self.spell.zone_ai[k] = eff.p0;
        self.spell.zone_x[k] = x;
        self.spell.zone_y[k] = y;
        self.spell.zone_period[k] = eff.p1;
        self.spell.zone_next[k] = eff.p1;
        self.spell.zone_delay[k] = eff.p3 & ZONE_DELAY_MASK;
        let pinned = eff.p3 & ZONE_PIN_TARGET != 0 && target >= 0 && (target as usize) < self.n;
        self.spell.zone_follow[k] = if pinned { target + 2 } else { i32::from(eff.p3 & ZONE_FOLLOW_CASTER != 0) };
        let parent = self.spell.cur_ai.max(0) as usize;
        self.spell.zone_rank[k] = self.rank_of(caster, parent) as i32;
    }

    pub(crate) fn tick_zones(&mut self) {
        for k in 0..ZONE_SLOTS {
            if self.spell.zone_left[k] <= 0 {
                continue;
            }
            if self.spell.zone_follow[k] >= 2 {
                let t = (self.spell.zone_follow[k] - 2) as usize;
                if t >= self.n || self.alive[t] == 0 {
                    self.spell.zone_left[k] = 0;
                    continue;
                }
                self.spell.zone_x[k] = self.pos_x[t];
                self.spell.zone_y[k] = self.pos_y[t];
            } else if self.spell.zone_follow[k] == 1 {
                let c = self.spell.zone_caster[k];
                if c < 0 || (c as usize) >= self.n || self.alive[c as usize] == 0 {
                    self.spell.zone_left[k] = 0;
                    continue;
                }
                self.spell.zone_x[k] = self.pos_x[c as usize];
                self.spell.zone_y[k] = self.pos_y[c as usize];
            }
            if self.spell.zone_delay[k] > 0 {
                self.spell.zone_delay[k] -= 1;
                continue;
            }
            self.spell.zone_left[k] -= 1;
            self.spell.zone_next[k] -= 1;
            if self.spell.zone_next[k] <= 0 {
                self.spell.zone_next[k] = self.spell.zone_period[k];
                let (c, ai, x, y) = (self.spell.zone_caster[k], self.spell.zone_ai[k], self.spell.zone_x[k], self.spell.zone_y[k]);
                if c >= 0 && (c as usize) < self.n && ai >= 0 && (ai as usize) < self.cat.abilities.len() {
                    self.spell.rank_override = self.spell.zone_rank[k];
                    let pinned = if self.spell.zone_follow[k] >= 2 { self.spell.zone_follow[k] - 2 } else { -1 };
                    let _ = run_effects(self, c as usize, ai as usize, x, y, pinned);
                    self.spell.rank_override = 0;
                }
            }
        }
    }

    pub(crate) fn chain_start(&mut self, caster: usize, j: usize, eff: Effect) {
        let _ = self.spell_damage(caster as i32, j, eff.p0, eff.p3 & CHAIN_TYPE_MASK);
        if eff.p1 == 0 {
            return;
        }
        let cur_ai = self.spell.cur_ai.max(0) as usize;
        let delay = self.ability_field(caster, cur_ai, SCALED_PERIOD, self.ext_of(cur_ai).period);
        let Some(k) = (0..CHAIN_SLOTS).find(|&k| self.spell.chain_left[k] <= 0) else { return };
        self.spell.chain_left[k] = eff.p1;
        self.spell.chain_caster[k] = caster as i32;
        self.spell.chain_cur[k] = j as i32;
        self.spell.chain_prev[k] = -1;
        self.spell.chain_dmg[k] = eff.p0;
        self.spell.chain_radius[k] = eff.p2;
        self.spell.chain_type[k] = eff.p3;
        self.spell.chain_dmg[k] = grown(eff.p0, eff.p3);
        self.spell.chain_delay[k] = delay.max(1);
        self.spell.chain_wait[k] = delay.max(1);
    }

    pub(crate) fn tick_chains(&mut self) {
        for k in 0..CHAIN_SLOTS {
            if self.spell.chain_left[k] <= 0 {
                continue;
            }
            self.spell.chain_wait[k] -= 1;
            if self.spell.chain_wait[k] > 0 {
                continue;
            }
            self.spell.chain_wait[k] = self.spell.chain_delay[k];
            let (caster, cur, prev) = (self.spell.chain_caster[k], self.spell.chain_cur[k], self.spell.chain_prev[k]);
            let (cx, cy) = if cur >= 0 { (self.pos_x[cur as usize], self.pos_y[cur as usize]) } else { (0, 0) };
            let found = self.collect_units(cx, cy, fixed::from_milli(self.spell.chain_radius[k]));
            let p = self.player[caster.max(0) as usize];
            let mut best: Option<(usize, i64)> = None;
            let mut fallback: Option<(usize, i64)> = None;
            for j in found {
                if j as i32 == cur || self.alive[j] == 0 || !hostile(self, p, self.player[j]) || status::invulnerable(self, j) {
                    continue;
                }
                if status::spell_immune(self, j) {
                    continue;
                }
                let d = dist2(self.pos_x[j], self.pos_y[j], cx, cy);
                let slot = if j as i32 == prev { &mut fallback } else { &mut best };
                if slot.is_none_or(|(_, b)| d < b) {
                    *slot = Some((j, d));
                }
            }
            match best.or(fallback) {
                Some((j, _)) => {
                    let _ = self.spell_damage(caster, j, self.spell.chain_dmg[k], self.spell.chain_type[k] & CHAIN_TYPE_MASK);
                    self.spell.chain_dmg[k] = grown(self.spell.chain_dmg[k], self.spell.chain_type[k]);
                    self.spell.chain_prev[k] = cur;
                    self.spell.chain_cur[k] = j as i32;
                    self.spell.chain_left[k] -= 1;
                }
                None => self.spell.chain_left[k] = 0,
            }
        }
    }
}
