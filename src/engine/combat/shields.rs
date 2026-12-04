use super::super::fixed;
use super::super::world::EngineWorld;

impl EngineWorld {
    pub fn absorb_shield(&mut self, j: usize, dmg: i32) -> i32 {
        if self.shield[j] <= 0 {
            return dmg;
        }
        let taken = dmg.min(self.shield[j]);
        self.shield[j] -= taken;
        self.shield_timed[j] = (self.shield_timed[j] - taken).max(0);
        dmg - taken
    }

    pub fn expire_shields(&mut self) {
        for i in 0..self.n {
            let until = self.shield_until[i];
            if until != 0 && self.ticks >= until {
                self.shield[i] = (self.shield[i] - self.shield_timed[i]).max(0);
                self.shield_timed[i] = 0;
                self.shield_until[i] = 0;
            }
        }
    }

    pub fn shield_bonus(&mut self, r: usize, amount: i32, duration: i32, lock: i32, attributed: bool) -> Result<(), &'static str> {
        if self.alive[r] == 0 {
            return Err("no target");
        }
        if lock > 0 && attributed {
            if self.ticks < self.shield_lock[r] {
                return Ok(());
            }
            self.shield_lock[r] = self.ticks.saturating_add(lock as u32);
        }
        if amount > 0 {
            let added = fixed::from_int(amount);
            self.shield[r] = self.shield[r].saturating_add(added);
            if duration > 0 {
                self.shield_timed[r] = self.shield_timed[r].saturating_add(added);
                self.shield_until[r] = self.ticks.saturating_add(duration as u32);
            }
        }
        Ok(())
    }

    pub fn regen_shield(&mut self, i: usize) {
        let k = self.type_of[i];
        if k < 0 || self.alive[i] == 0 {
            return;
        }
        let Some(rule) = self.cat.regen.get(k as usize).copied() else { return };
        if rule.shield_per_tick <= 0 || self.shield[i] >= self.shield_max[i] {
            return;
        }
        if self.ticks.wrapping_sub(self.last_hit[i]) < rule.delay as u32 {
            return;
        }
        self.shield[i] = self.shield[i].saturating_add(fixed::from_int(rule.shield_per_tick)).min(self.shield_max[i]);
    }

    pub fn regen_health(&mut self, i: usize, extra_per_tick: i32) {
        let k = self.type_of[i];
        if k < 0 || self.alive[i] == 0 {
            return;
        }
        let (base, delay) = match self.cat.regen.get(k as usize).copied() {
            Some(rule) => (((i64::from(rule.hp_per_tick) * i64::from(fixed::ONE)) / 1000) as i32, rule.delay as u32),
            None => (0, 0),
        };
        let per_tick = base.saturating_add(extra_per_tick);
        if per_tick <= 0 || self.hp[i] >= self.hp_max[i] {
            return;
        }
        if self.ticks.wrapping_sub(self.last_hit[i]) < delay {
            return;
        }
        self.hp[i] = self.hp[i].saturating_add(per_tick).min(self.hp_max[i]);
        crate::engine::inventory::touch(self, i);
    }
}

