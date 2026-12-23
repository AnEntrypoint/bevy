use super::combat::strike::dist2;
use super::combat::targeting::hostile;
use super::data::types::Effect;
use super::fixed;
use super::spell::{CHAIN_SLOTS, CHAIN_TYPE_MASK, SCALED_PERIOD};
use super::status;
use super::world::EngineWorld;

const CHAIN_GROWTH_SHIFT: u32 = 24;

fn grown(damage: i32, p3: i32) -> i32 {
    let percent = (p3 >> CHAIN_GROWTH_SHIFT) & 0x7F;
    (i64::from(damage) * (100 + i64::from(percent)) / 100) as i32
}

impl EngineWorld {
    pub fn chain_start(&mut self, caster: usize, j: usize, eff: Effect) {
        self.spell_damage(caster as i32, j, eff.p0, eff.p3 & CHAIN_TYPE_MASK);
        if eff.p1 == 0 {
            return;
        }
        let ai = self.spell.cur_ai.max(0) as usize;
        let delay = self.ability_field(caster, ai, SCALED_PERIOD, self.ext_of(ai).period).max(1);
        let Some(k) = (0..CHAIN_SLOTS).find(|&k| self.spell.chain_left[k] <= 0) else { return };
        self.spell.chain_left[k] = eff.p1;
        self.spell.chain_caster[k] = caster as i32;
        self.spell.chain_cur[k] = j as i32;
        self.spell.chain_prev[k] = -1;
        self.spell.chain_radius[k] = eff.p2;
        self.spell.chain_type[k] = eff.p3;
        self.spell.chain_dmg[k] = grown(eff.p0, eff.p3);
        self.spell.chain_delay[k] = delay;
        self.spell.chain_wait[k] = delay;
    }

    pub fn tick_chains(&mut self) {
        for k in 0..CHAIN_SLOTS {
            if self.spell.chain_left[k] <= 0 {
                continue;
            }
            self.spell.chain_wait[k] -= 1;
            if self.spell.chain_wait[k] > 0 {
                continue;
            }
            self.spell.chain_wait[k] = self.spell.chain_delay[k];
            match self.next_chain_unit(k) {
                Some(j) => {
                    let (caster, cur, kind) = (self.spell.chain_caster[k], self.spell.chain_cur[k], self.spell.chain_type[k]);
                    self.spell_damage(caster, j, self.spell.chain_dmg[k], kind & CHAIN_TYPE_MASK);
                    self.spell.chain_dmg[k] = grown(self.spell.chain_dmg[k], kind);
                    self.spell.chain_prev[k] = cur;
                    self.spell.chain_cur[k] = j as i32;
                    self.spell.chain_left[k] -= 1;
                }
                None => self.spell.chain_left[k] = 0,
            }
        }
    }

    fn next_chain_unit(&self, k: usize) -> Option<usize> {
        let (caster, cur, prev) = (self.spell.chain_caster[k], self.spell.chain_cur[k], self.spell.chain_prev[k]);
        let (cx, cy) = if cur >= 0 { (self.pos_x[cur as usize], self.pos_y[cur as usize]) } else { (0, 0) };
        let p = self.player[caster.max(0) as usize];
        let mut best: Option<(usize, i64)> = None;
        let mut fallback: Option<(usize, i64)> = None;
        for j in self.collect_units(cx, cy, fixed::from_milli(self.spell.chain_radius[k])) {
            if j as i32 == cur || !hostile(self, p, self.player[j]) || status::invulnerable(self, j) || status::spell_immune(self, j) {
                continue;
            }
            let d = dist2(self.pos_x[j], self.pos_y[j], cx, cy);
            let slot = if j as i32 == prev { &mut fallback } else { &mut best };
            if slot.map_or(true, |(_, b)| d < b) {
                *slot = Some((j, d));
            }
        }
        best.or(fallback).map(|(j, _)| j)
    }
}
