use super::inventory::INV_SLOTS;
use super::spell::{DOT_SLOTS, STAT_COUNT, TMOD_SLOTS};
use super::world::{EngineWorld, ABILITY_SLOTS, BUFF_SLOTS, STATUS_KINDS};

const SLOW: usize = 1;
pub const SLOW_NONE: i32 = super::fixed::ONE;

pub trait SpellHooks {
    fn dot_damage(&mut self, w: &mut EngineWorld, source: i32, target: usize, amount: i32, dtype: i32);
    fn channel_pulse(&mut self, w: &mut EngineWorld, unit: usize, ability: usize);
    fn finish_cast(&mut self, w: &mut EngineWorld, unit: usize, ability: usize, x: i32, y: i32, target: i32);
}

impl EngineWorld {
    pub fn tick_statuses(&mut self) {
        for i in 0..self.n {
            let base = i * STATUS_KINDS;
            if self.alive[i] == 0 {
                for k in 0..STATUS_KINDS {
                    self.status_left[base + k] = 0;
                }
                continue;
            }
            for k in 0..STATUS_KINDS {
                if self.status_left[base + k] > 0 {
                    self.status_left[base + k] -= 1;
                    if self.status_left[base + k] == 0 {
                        if k == SLOW {
                            self.slow_mul[i] = SLOW_NONE;
                        }
                        self.changed_at[i] = self.ticks;
                    }
                }
            }
        }
    }

    pub fn tick_buffs(&mut self) {
        for i in 0..self.n {
            for k in 0..BUFF_SLOTS {
                let slot = i * BUFF_SLOTS + k;
                if self.buff_kind[slot] < 0 {
                    continue;
                }
                if self.alive[i] == 0 {
                    self.buff_kind[slot] = -1;
                    continue;
                }
                self.buff_left[slot] -= 1;
                if self.buff_left[slot] <= 0 {
                    self.buff_kind[slot] = -1;
                    self.changed_at[i] = self.ticks;
                }
            }
        }
    }

    pub fn tick_cooldowns(&mut self, i: usize) {
        for slot in 0..ABILITY_SLOTS {
            let idx = i * ABILITY_SLOTS + slot;
            if self.abil_cd[idx] > 0 {
                self.abil_cd[idx] -= 1;
                if self.abil_cd[idx] == 0 {
                    self.trig_ready[idx] = 1;
                }
            }
        }
        for key in i * INV_SLOTS..(i + 1) * INV_SLOTS {
            self.item_cd[key] = (self.item_cd[key] - 1).max(0);
        }
    }

    pub fn tick_tmods(&mut self, i: usize) {
        for k in i * TMOD_SLOTS..(i + 1) * TMOD_SLOTS {
            if self.spell.tmod_code[k] < 0 {
                continue;
            }
            self.spell.tmod_left[k] -= 1;
            if self.spell.tmod_left[k] <= 0 {
                let (code, amt) = (self.spell.tmod_code[k] as usize, self.spell.tmod_amt[k]);
                self.spell.tmod_code[k] = -1;
                self.spell.smod[i * STAT_COUNT + code] -= amt;
            }
        }
    }

    pub fn tick_dots(&mut self, i: usize, hooks: &mut dyn SpellHooks) {
        for k in i * DOT_SLOTS..(i + 1) * DOT_SLOTS {
            if self.spell.dot_left[k] <= 0 {
                continue;
            }
            self.spell.dot_left[k] -= 1;
            self.spell.dot_next[k] -= 1;
            if self.spell.dot_next[k] <= 0 {
                self.spell.dot_next[k] = self.spell.dot_period[k];
                let (src, amt, dtype) = (self.spell.dot_src[k], self.spell.dot_amt[k], self.spell.dot_type[k]);
                hooks.dot_damage(self, src, i, amt, dtype);
                if self.alive[i] == 0 {
                    return;
                }
            }
        }
    }

    pub fn tick_channel(&mut self, i: usize, hooks: &mut dyn SpellHooks) {
        self.vel_x[i] = 0;
        self.vel_y[i] = 0;
        self.tgt_x[i] = self.pos_x[i];
        self.tgt_y[i] = self.pos_y[i];
        self.channel_left[i] -= 1;
        let ai = self.channel_ai[i];
        let ability = usize::try_from(ai).ok().filter(|&a| a < self.cat.abilities.len());
        let pulsing = ability.is_some_and(|a| self.cat.channels.get(a).is_some_and(|c| c.channelled) && self.ability_period(a) > 0);
        if pulsing {
            hooks.channel_pulse(self, i, ability.unwrap_or(0));
        }
        if self.channel_left[i] > 0 {
            return;
        }
        self.channel_ai[i] = -1;
        if let (false, Some(a)) = (pulsing, ability) {
            let (x, y, t) = (self.channel_x[i], self.channel_y[i], self.channel_target[i]);
            hooks.finish_cast(self, i, a, x, y, t);
        }
    }

    fn ability_period(&self, ability: usize) -> i32 {
        self.cat.ext.get(ability).map_or(0, |e| e.period)
    }

    pub fn tick_spells(&mut self, hooks: &mut dyn SpellHooks) {
        self.tick_chains();
        self.tick_zones();
        for i in 0..self.n {
            if self.alive[i] == 0 {
                for k in i * STAT_COUNT..(i + 1) * STAT_COUNT {
                    self.spell.smod[k] = 0;
                }
                for k in i * TMOD_SLOTS..(i + 1) * TMOD_SLOTS {
                    self.spell.tmod_code[k] = -1;
                }
                continue;
            }
            self.tick_tmods(i);
            self.tick_dots(i, hooks);
            super::procs::tick_auras(self, i);
        }
    }
}
