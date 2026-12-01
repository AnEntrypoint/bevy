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

pub trait Hooks {
    fn invulnerable(&self, j: usize) -> bool;
    fn illusion_in_pct(&self, j: usize) -> Option<i32>;
    fn interrupt_channel(&mut self, j: usize);
    fn channel_interrupts(&self) -> bool;
    fn mitigate_mech(&self, j: usize, dmg: i32) -> i32;
    fn death_prevention(&self, j: usize) -> bool;
    fn hit_registered(&mut self, j: usize, attacker: usize);
    fn heavy_hit_min(&self) -> i32;
    fn died(&mut self, j: usize, attacker: i32);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inflicted {
    pub dealt: i32,
    pub died: bool,
    pub heavy: bool,
}

pub struct Victim<'a> {
    pub hp: &'a mut i32,
    pub alive: &'a mut bool,
    pub damage_keep: i32,
    pub response_keep: i32,
    pub last_hit: &'a mut u32,
    pub shield: &'a mut super::super::units::Shield,
    pub heavy_hit: &'a mut u32,
}

pub fn inflict(v: Victim, hooks: &mut dyn Hooks, j: usize, mut dmg: i32, attacker: i32, now: u32) -> Inflicted {
    let mut heavy = false;
    if hooks.invulnerable(j) {
        dmg = 0;
    } else if let Some(pct) = hooks.illusion_in_pct(j) {
        dmg = percent_of(dmg, pct);
    }
    if dmg > 0 {
        dmg = percent_of(dmg, v.damage_keep);
        if attacker >= 0 && attacker as usize != j {
            hooks.hit_registered(j, attacker as usize);
        }
        if hooks.channel_interrupts() {
            hooks.interrupt_channel(j);
        }
        *v.last_hit = now;
        dmg = percent_of(dmg, v.response_keep);
        dmg = hooks.mitigate_mech(j, dmg);
        dmg = super::shields::absorb(v.shield, dmg);
        if attacker >= 0 && attacker as usize != j && dmg > hooks.heavy_hit_min() {
            *v.heavy_hit = now.wrapping_add(1);
            heavy = true;
        }
    }
    if dmg >= *v.hp && hooks.death_prevention(j) {
        dmg = (*v.hp - 1).max(0);
    }
    let dealt = dmg.min(*v.hp).max(0);
    *v.hp = v.hp.wrapping_sub(dmg);
    let mut died = false;
    if *v.hp <= 0 {
        let fell = *v.alive;
        *v.hp = 0;
        *v.alive = false;
        if fell {
            died = true;
            hooks.died(j, attacker);
        }
    }
    Inflicted { dealt, died, heavy }
}

#[cfg(test)]
mod tests {
    use super::*;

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
