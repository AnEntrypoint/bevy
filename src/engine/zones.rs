use super::data::types::Effect;
use super::procs::run_effects;
use super::spell::ZONE_SLOTS;
use super::world::EngineWorld;

const ZONE_DELAY_MASK: i32 = (1 << 29) - 1;
const ZONE_PIN_TARGET: i32 = 1 << 29;
const ZONE_FOLLOW_CASTER: i32 = 1 << 30;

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
}
