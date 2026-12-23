use super::combat::credit::rand_below;
use super::combat::strike::dist2;
use super::fixed;
use super::inventory::INV_SLOTS;
use super::spell::{DOT_SLOTS, FLAG_GROUND_PULSE, SCALED_PERIOD, STAT_COUNT, TMOD_SLOTS};
use super::world::{EngineWorld, ABILITY_SLOTS, BUFF_SLOTS, STATUS_KINDS};

const SLOW: usize = 1;
pub const SLOW_NONE: i32 = super::fixed::ONE;
const SCATTER_DIRECTIONS: [(i64, i64); 16] = [
    (1000, 0), (924, 383), (707, 707), (383, 924), (0, 1000), (-383, 924), (-707, 707), (-924, 383),
    (-1000, 0), (-924, -383), (-707, -707), (-383, -924), (0, -1000), (383, -924), (707, -707), (924, -383),
];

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
                        crate::inventory::touch(self, i);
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
                    crate::inventory::touch(self, i);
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
                crate::inventory::smod_add(self, i, code, -amt);
            }
        }
    }

    pub fn tick_dots(&mut self, i: usize) {
        for k in i * DOT_SLOTS..(i + 1) * DOT_SLOTS {
            if self.spell.dot_left[k] <= 0 {
                continue;
            }
            self.spell.dot_left[k] -= 1;
            self.spell.dot_next[k] -= 1;
            if self.spell.dot_next[k] <= 0 {
                self.spell.dot_next[k] = self.spell.dot_period[k];
                let (src, amt, dtype) = (self.spell.dot_src[k], self.spell.dot_amt[k], self.spell.dot_type[k]);
                self.spell_damage(src, i, amt, dtype);
                if self.alive[i] == 0 {
                    return;
                }
            }
        }
    }

    pub fn tick_channel(&mut self, i: usize) {
        self.vel_x[i] = 0;
        self.vel_y[i] = 0;
        self.tgt_x[i] = self.pos_x[i];
        self.tgt_y[i] = self.pos_y[i];
        self.channel_left[i] -= 1;
        let ai = self.channel_ai[i];
        let ability = usize::try_from(ai).ok().filter(|&a| a < self.cat.abilities.len());
        let pulsing = ability.is_some_and(|a| self.cat.channels.get(a).is_some_and(|c| c.channelled) && self.ability_period(a) > 0);
        if pulsing {
            self.channel_pulse(i, ability.unwrap_or(0));
        }
        if self.channel_left[i] > 0 {
            return;
        }
        self.channel_ai[i] = -1;
        if let (false, Some(a)) = (pulsing, ability) {
            let (x, y, t) = (self.channel_x[i], self.channel_y[i], self.channel_target[i]);
            self.finish_cast(i, a, x, y, t);
        }
    }

    fn ability_period(&self, ability: usize) -> i32 {
        self.cat.ext.get(ability).map_or(0, |e| e.period)
    }

    fn channel_pulse(&mut self, i: usize, ai: usize) {
        let ext = self.ext_of(ai);
        let period = self.ability_field(i, ai, SCALED_PERIOD, ext.period).max(1);
        if self.channel_left[i] % period != 0 {
            return;
        }
        let target = self.channel_target[i];
        if ext.break_range > 0 && target >= 0 {
            let t = target as usize;
            let far = i64::from(fixed::from_milli(ext.break_range + self.worn_cast_range(i, ai)));
            if t >= self.n || self.alive[t] == 0 || dist2(self.pos_x[i], self.pos_y[i], self.pos_x[t], self.pos_y[t]) > far * far {
                self.interrupt_channel(i);
                return;
            }
        }
        let grounded = ext.flags & FLAG_GROUND_PULSE != 0;
        let (mut x, mut y) = if grounded { (self.channel_x[i], self.channel_y[i]) } else { (self.pos_x[i], self.pos_y[i]) };
        if ext.scatter_max > 0 {
            let (dx, dy) = self.scatter_offset(ext.scatter_min, ext.scatter_max);
            x += dx;
            y += dy;
        }
        self.apply_effects(i, ai, x, y, target);
    }

    fn scatter_offset(&mut self, min: i32, max: i32) -> (i32, i32) {
        let (dx, dy) = SCATTER_DIRECTIONS[rand_below(&mut self.rng, SCATTER_DIRECTIONS.len() as u32) as usize];
        let reach = min + rand_below(&mut self.rng, (max - min).max(1) as u32) as i32;
        let r = i64::from(fixed::from_milli(reach));
        ((r * dx / 1000) as i32, (r * dy / 1000) as i32)
    }

    fn tick_charges(&mut self, i: usize) {
        for slot in 0..ABILITY_SLOTS {
            let k = i * ABILITY_SLOTS + slot;
            let Ok(ai) = usize::try_from(self.abil_idx[k]) else { continue };
            let ext = self.ext_of(ai);
            if ext.charges == 0 {
                continue;
            }
            if self.spell.charge_n[k] < 0 {
                if self.cat.abilities[ai].skill.is_some() && self.abil_rank[k] == 0 {
                    continue;
                }
                self.spell.charge_n[k] = ext.charges;
            }
            if self.spell.charge_n[k] < ext.charges {
                self.spell.charge_t[k] -= 1;
                if self.spell.charge_t[k] <= 0 {
                    self.spell.charge_n[k] += 1;
                    if self.spell.charge_n[k] < ext.charges {
                        self.spell.charge_t[k] = self.charge_restore_ticks(i, ai);
                    }
                }
            }
        }
    }

    pub fn tick_spells(&mut self) {
        self.tick_chains();
        self.tick_zones();
        for i in 0..self.n {
            if self.alive[i] == 0 {
                if self.spell.smod[i * STAT_COUNT..(i + 1) * STAT_COUNT].iter().any(|&v| v != 0) {
                    crate::spawn::clear_timed(self, i);
                }
                continue;
            }
            self.tick_charges(i);
            self.tick_tmods(i);
            self.tick_dots(i);
            super::procs::tick_auras(self, i);
            super::procs::tick_item_auras(self, i);
            self.tick_displace(i);
        }
    }
}
