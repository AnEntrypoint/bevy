use super::super::data::reader::Catalog;
use super::super::fixed;

pub const MISS_MULT: u64 = 6364136223846793005;
pub const MISS_ADD: u64 = 1442695040888963407;

pub fn next_rng(rng: &mut u64) -> u64 {
    *rng = rng.wrapping_mul(MISS_MULT).wrapping_add(MISS_ADD);
    *rng
}

pub fn misses(rng: &mut u64, chance: i32) -> bool {
    if chance <= 0 {
        return false;
    }
    let roll = ((next_rng(rng) >> 33) & 0xFFFF) as i32;
    roll < chance
}

pub fn armour_scaled(damage: i32, scale: i32) -> i32 {
    ((i64::from(damage) * i64::from(scale)) >> fixed::SHIFT).clamp(0, i64::from(i32::MAX)) as i32
}

pub fn damage_factor(cat: &Catalog, attack_type: u8, target_kind: u32) -> i32 {
    let size = cat.unit_ext.get(target_kind as usize).map_or(0, |e| e.size);
    cat.damage_factors
        .iter()
        .find(|f| f.damage_type == attack_type && f.size == size)
        .map_or(fixed::ONE, |f| f.factor)
}

pub fn attacker_type(cat: &Catalog, kind: u32) -> u8 {
    cat.unit_ext.get(kind as usize).map_or(0, |e| e.damage_type)
}

pub fn scale_hit(dmg: i32, factor: i32) -> i32 {
    ((i64::from(dmg) * i64::from(factor)) >> fixed::SHIFT) as i32
}

pub fn magic_scaled(dmg: i32, keep_pct: i32) -> i32 {
    (i64::from(dmg) * i64::from(keep_pct) / 100) as i32
}

pub fn bonus_magic_scaled(dmg: i32, magic_resist_stat: i32) -> i32 {
    let keep = (100 - magic_resist_stat).clamp(0, 200);
    (i64::from(dmg) * i64::from(keep) / 100) as i32
}

pub fn percent_of(dmg: i32, pct: i32) -> i32 {
    (i64::from(dmg) * i64::from(pct) / 100) as i32
}

pub fn health_held(hp: i32, hp_max: i32) -> i64 {
    if hp_max < 0 { i64::from(hp as u32) } else { i64::from(hp) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inflicted {
    pub dealt: i32,
    pub died: bool,
    pub heavy: bool,
    pub interrupt: bool,
    pub hit_by: Option<usize>,
    pub death_prevented: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct InflictRules {
    pub invulnerable: bool,
    pub illusion_in_pct: Option<i32>,
    pub channel_interrupts: bool,
    pub death_prevention: bool,
    pub heavy_hit_min: i32,
    pub mechanic_keep_pct: i32,
}

impl super::super::world::EngineWorld {
    pub fn inflict(&mut self, j: usize, mut dmg: i32, attacker: i32, rules: InflictRules) -> Inflicted {
        crate::inventory::touch(self, j);
        let now = self.ticks;
        let mut interrupt = false;
        let mut hit_by = None;
        let mut heavy = false;
        if rules.invulnerable {
            dmg = 0;
        } else if let Some(pct) = rules.illusion_in_pct {
            dmg = percent_of(dmg, pct);
        }
        if dmg > 0 {
            dmg = percent_of(dmg, self.damage_keep[j]);
            self.trig_hit[j] = 1;
            if attacker >= 0 && (attacker as usize) < self.n && attacker as usize != j {
                self.hitters.remember(j, attacker, now);
                hit_by = Some(attacker as usize);
            }
            interrupt = rules.channel_interrupts;
            self.last_hit[j] = now;
            dmg = percent_of(dmg, self.response_keep[j]);
            dmg = percent_of(dmg, rules.mechanic_keep_pct);
            dmg = self.absorb_shield(j, dmg);
            if attacker >= 0 && attacker as usize != j && dmg > rules.heavy_hit_min {
                self.heavy_hit[j] = now.wrapping_add(1);
                heavy = true;
            }
        }
        let mut death_prevented = false;
        let held = health_held(self.hp[j], self.hp_max[j]);
        if i64::from(dmg) >= held && rules.death_prevention {
            dmg = (held - 1).max(0) as i32;
            death_prevented = true;
        }
        let dealt = i64::from(dmg).min(held).max(0) as i32;
        self.hp[j] = self.hp[j].wrapping_sub(dmg);
        self.log_hit(attacker, j, dealt);
        self.tally_hit(attacker, j, dealt);
        let mut died = false;
        if i64::from(dmg) >= held {
            if self.alive[j] != 0 {
                died = true;
            }
            self.hp[j] = 0;
            self.alive[j] = 0;
            self.trig_death[j] = 1;
            self.stats.deaths += 1;
        }
        Inflicted { dealt, died, heavy, interrupt, hit_by, death_prevented }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapter::load_native;

    const RULES: InflictRules =
        InflictRules { invulnerable: false, illusion_in_pct: None, channel_interrupts: false, death_prevention: false, heavy_hit_min: i32::MAX, mechanic_keep_pct: 100 };

    #[test]
    fn a_fountain_whose_health_wraps_loses_what_a_hit_takes_and_dies_only_when_all_is_gone() {
        let image = include_bytes!("../../../../testdata/moba/moba.osdt");
        let mut w = load_native(image, include_str!("../../../../testdata/moba/attr_rules.txt"), 1024).expect("moba loads");
        let fountain = (0..w.n).find(|&u| w.cat.name(w.cat.units[w.type_of[u] as usize].name) == "fountain").expect("a fountain");
        assert!(w.hp_max[fountain] < 0, "fifty thousand points wrap in the hashed state");
        let full = health_held(w.hp[fountain], w.hp_max[fountain]);
        assert_eq!(full, 50_000 * i64::from(fixed::ONE));
        let blocked = w.inflict(fountain, 0, -1, RULES);
        assert!(!blocked.died && w.alive[fountain] == 1);
        let hit = w.inflict(fountain, 100 * fixed::ONE, -1, RULES);
        assert!(!hit.died && w.alive[fountain] == 1);
        assert_eq!(health_held(w.hp[fountain], w.hp_max[fountain]), full - i64::from(hit.dealt));
        assert_eq!(hit.dealt, 100 * fixed::ONE);
        let mut died = false;
        for _ in 0..2 {
            died = w.inflict(fountain, 30_000 * fixed::ONE, -1, RULES).died;
        }
        assert!(died && w.alive[fountain] == 0 && w.hp[fountain] == 0);
    }

    #[test]
    fn the_miss_roll_is_the_sims_lcg() {
        let mut rng = 1u64;
        let first = next_rng(&mut rng);
        assert_eq!(first, 1u64.wrapping_mul(MISS_MULT).wrapping_add(MISS_ADD));
        assert!(!misses(&mut 1u64, 0));
    }

    #[test]
    fn percentages_round_down() {
        assert_eq!(percent_of(7, 50), 3);
        assert_eq!(magic_scaled(200, 75), 150);
    }
}
