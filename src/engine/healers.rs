use super::combat::targeting::hostile;
use super::world::{EngineWorld, HEALER_SLOTS};

pub const COUNTER_HEALING: &str = "sim_healing";

impl EngineWorld {
    pub fn credit_healing(&mut self, caster: i32, gained: i32) {
        if let Ok(c) = usize::try_from(caster) {
            if c < self.n && self.is_attributed(c) {
                *self.counters.entry((c, COUNTER_HEALING.to_string())).or_insert(0) += i64::from(gained);
            }
        }
    }

    pub fn heal_area(&mut self, caster: i32, p: u8, amt: i32, rad: i32, x: i32, y: i32) {
        if amt <= 0 {
            return;
        }
        for j in self.collect_units(x, y, rad) {
            if self.alive[j] == 0 || hostile(self, p, self.player[j]) {
                continue;
            }
            let before = self.hp[j];
            self.hp[j] = self.hp[j].wrapping_add(amt);
            if self.hp[j] > self.hp_max[j] {
                self.hp[j] = self.hp_max[j];
            }
            self.credit_healing(caster, self.hp[j] - before);
            crate::engine::inventory::touch(self, j);
        }
    }

    pub fn heal_target(&mut self, caster: i32, p: u8, amt: i32, target: i32) {
        if amt <= 0 {
            return;
        }
        let Ok(j) = usize::try_from(target) else { return };
        if j >= self.n || self.alive[j] == 0 || hostile(self, p, self.player[j]) {
            return;
        }
        let before = self.hp[j];
        self.hp[j] = self.hp[j].wrapping_add(amt).min(self.hp_max[j]);
        self.credit_healing(caster, self.hp[j] - before);
        crate::engine::inventory::touch(self, j);
    }

    pub fn free_healer(&self) -> Option<usize> {
        (0..HEALER_SLOTS).find(|&k| self.aura_left[k] <= 0)
    }

    pub fn create_healer(&mut self, caster: i32, p: u8, amt: i32, rad: i32, period: i32, life: i32, x: i32, y: i32, receiver: i32) -> bool {
        let Some(k) = self.free_healer() else { return false };
        self.aura_target[k] = receiver;
        self.aura_caster[k] = caster;
        self.aura_player[k] = p;
        self.aura_amt[k] = amt;
        self.aura_rad[k] = rad;
        self.aura_period[k] = period;
        self.aura_timer[k] = period;
        self.aura_left[k] = life;
        self.aura_x[k] = x;
        self.aura_y[k] = y;
        true
    }

    pub fn tick_healers(&mut self) {
        for k in 0..HEALER_SLOTS {
            if self.aura_left[k] <= 0 {
                continue;
            }
            self.aura_timer[k] -= 1;
            if self.aura_timer[k] <= 0 {
                let (caster, p, amt, rad) = (self.aura_caster[k], self.aura_player[k], self.aura_amt[k], self.aura_rad[k]);
                let (x, y) = (self.aura_x[k], self.aura_y[k]);
                if rad == 0 {
                    let receiver = self.aura_target[k];
                    self.heal_target(caster, p, amt, receiver);
                } else {
                    self.heal_area(caster, p, amt, rad, x, y);
                }
                self.aura_timer[k] = self.aura_period[k];
            }
            self.aura_left[k] -= 1;
        }
    }
}
