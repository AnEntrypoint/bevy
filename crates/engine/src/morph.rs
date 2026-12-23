use super::fixed;
use super::inventory::{item_stat, touch, STAT_ATTACK_RANGE};
use super::spell::S_HEALTH;
use super::status;
use super::world::EngineWorld;

impl EngineWorld {
    pub fn morph(&mut self, i: usize, kind: u32) -> bool {
        if i >= self.n || self.alive[i] == 0 || kind as usize >= self.cat.units.len() || self.type_of[i] < 0 {
            return false;
        }
        let def = self.cat.units[kind as usize];
        let own_range = self.cat.units.get(self.type_of[i] as usize).filter(|own| own.has_weapon()).map_or(0, |own| fixed::from_milli(own.weapon_range));
        let worn_range = |w: &Self| fixed::from_milli(item_stat(w, i, STAT_ATTACK_RANGE));
        let gained_range = self.range_q[i] - own_range - worn_range(self);
        let (hp, hp_max) = (self.hp[i] as i64, self.hp_max[i].max(1) as i64);
        self.type_of[i] = kind as i32;
        self.filter[i] = def.filter;
        self.response[i] = def.response;
        self.flying[i] = u8::from(def.is_air());
        self.kind[i] = self.classify(&def);
        self.radius[i] = fixed::from_milli(def.radius);
        self.speed[i] = fixed::from_milli(def.speed);
        self.armor[i] = fixed::from_int(def.armor);
        if def.has_weapon() {
            self.damage[i] = fixed::from_int(def.weapon_damage);
            self.range_q[i] = fixed::from_milli(def.weapon_range) + gained_range + worn_range(self);
            self.range_sq[i] = fixed::mul(self.range_q[i], self.range_q[i]);
            self.period[i] = def.weapon_period.max(1);
        }
        self.sight_cells[i] = fixed::round(fixed::from_milli(def.sight)).max(0);
        let new_max = fixed::from_int(def.health + status::stat(self, i, S_HEALTH));
        self.hp_max[i] = new_max;
        self.hp[i] = ((new_max as i64 * hp / hp_max) as i32).clamp(1, new_max.max(1));
        if self.is_attributed(i) {
            let kept = self.hp[i] as i64 * 1000 / new_max.max(1) as i64;
            self.apply_attr_stats(i);
            let max = self.hp_max[i];
            self.hp[i] = ((max as i64 * kept / 1000) as i32).clamp(1, max.max(1));
        }
        touch(self, i);
        true
    }

    pub fn set_flying(&mut self, i: usize, on: bool) {
        if i < self.n && self.alive[i] != 0 {
            self.flying[i] = u8::from(on);
            touch(self, i);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::adapter::load_native;
    use crate::fixed;
    use crate::inventory::smod_add;
    use crate::spell::S_RANGE;

    const IMAGE: &[u8] = include_bytes!("../../../testdata/moba/moba.osdt");
    const RULES: &str = include_str!("../../../testdata/moba/attr_rules.txt");
    const GAIN_MILLI: i32 = 6594;

    #[test]
    fn a_range_bonus_outlives_a_change_of_kind_and_ends_without_a_debt() {
        let mut w = load_native(IMAGE, RULES, 1024).expect("moba loads");
        let kind_of = |w: &crate::world::EngineWorld, name: &str| w.cat.unit_index(name).expect("the kind is in the catalogue") as u32;
        let (own, form) = (kind_of(&w, "terrorblade"), kind_of(&w, "terrorblade_demon_form"));
        let unit = (0..w.n).find(|&u| w.alive[u] != 0 && w.type_of[u] >= 0).expect("a unit");
        assert!(w.morph(unit, own));
        let before = w.range_q[unit];
        smod_add(&mut w, unit, S_RANGE, GAIN_MILLI);
        let gained = w.range_q[unit];
        assert_eq!(gained, before + fixed::from_milli(GAIN_MILLI));
        assert!(w.morph(unit, form));
        assert_eq!(w.range_q[unit], fixed::from_milli(w.cat.units[form as usize].weapon_range) + gained - before);
        assert_eq!(w.range_sq[unit], fixed::mul(w.range_q[unit], w.range_q[unit]));
        assert!(w.morph(unit, own));
        smod_add(&mut w, unit, S_RANGE, -GAIN_MILLI);
        assert_eq!(w.range_q[unit], before);
    }
}
