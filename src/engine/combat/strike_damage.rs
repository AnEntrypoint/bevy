use super::super::fixed;
use super::super::inventory as inv;
use super::super::spell::{S_ATTACK_BONUS, S_BASH_CHANCE, S_BASH_TICKS, S_CRIT_CHANCE, S_CRIT_MULT, S_EVASION, S_LIFESTEAL};
use super::super::world::EngineWorld;
use super::super::status::{self, is_illusion, PHYSICAL_IMMUNE, STUN};
use super::super::fixed::ONE;
use super::super::data::types::FILTER_STRUCTURE;
use super::damage::armour_scaled;

pub trait StrikeRuntime {
    fn eff_damage(&self, w: &EngineWorld, attacker: usize) -> i32;
    fn is_attributed(&self, w: &EngineWorld, unit: usize) -> bool;
    fn is_ranged(&self, w: &EngineWorld, unit: usize) -> bool;
    fn inflict(&mut self, w: &mut EngineWorld, victim: usize, dmg: i32, attacker: i32);
    fn heal(&mut self, w: &mut EngineWorld, unit: usize, amount: i32);
    fn apply_status(&mut self, w: &mut EngineWorld, unit: usize, kind: usize, ticks: i32, mul: i32);
    fn hit_procs(&mut self, w: &mut EngineWorld, attacker: usize, victim: usize);
    fn cleave(&mut self, w: &mut EngineWorld, attacker: usize, victim: usize, raw: i32);
    fn clear_attack_bonus(&mut self, w: &mut EngineWorld, attacker: usize);
}

pub fn roll_pct(w: &mut EngineWorld, pct: i32) -> bool {
    if pct <= 0 {
        return false;
    }
    if pct >= 100 {
        return true;
    }
    w.rng = w.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    ((w.rng >> 33) % 100) < pct as u64
}

fn scale_damage(w: &EngineWorld, dmg: i32, attacker: usize, target: usize) -> i32 {
    let attack_type = super::damage::attacker_type(&w.cat, w.type_of[attacker] as u32);
    super::damage::scale_hit(dmg, super::damage::damage_factor(&w.cat, attack_type, w.type_of[target] as u32))
}

pub fn strike_pct_stealing(
    w: &mut EngineWorld,
    rt: &mut impl StrikeRuntime,
    i: usize,
    b: usize,
    pct: i32,
    extra_steal: i32,
) {
    if status::status_left(w, b, PHYSICAL_IMMUNE) > 0 {
        return;
    }
    let evade = status::stat(w, b, S_EVASION);
    if evade > 0 && inv::item_stat(w, i, inv::STAT_TRUE_STRIKE) <= 0 && roll_pct(w, evade) {
        return;
    }
    let mut raw = (rt.eff_damage(w, i) as i64 * pct as i64 / 100) as i32;
    let creep_pct = inv::item_stat(w, i, inv::STAT_CREEP_DAMAGE_PCT);
    let massive = w.cat.units[w.type_of[b] as usize].filter & inv::FILTER_MASSIVE != 0;
    if creep_pct > 0 && !rt.is_attributed(w, b) && !is_structure(w, b) && !massive {
        raw = (raw as i64 * (100 + creep_pct as i64) / 100) as i32;
    }
    let bonus = status::stat(w, i, S_ATTACK_BONUS);
    if bonus > 0 {
        raw = (raw as i64 * (100 + bonus as i64) / 100) as i32;
        rt.clear_attack_bonus(w, i);
    }
    let crit = status::stat(w, i, S_CRIT_CHANCE);
    if crit > 0 && roll_pct(w, crit) {
        raw = (raw as i64 * status::stat(w, i, S_CRIT_MULT).max(100) as i64 / 100) as i32;
    }
    let mut dmg = scale_damage(w, armour_scaled(raw, w.armour_scale[b]), i, b);
    if is_illusion(w, i) {
        dmg = (dmg as i64 * w.spell.ill_out[i] as i64 / 100) as i32;
    }
    let nonhero_block = inv::item_stat(w, b, inv::STAT_BLOCK_CHANCE_NONHERO);
    let block = if nonhero_block > 0 && !rt.is_attributed(w, i) { nonhero_block } else { inv::item_stat(w, b, inv::STAT_BLOCK_CHANCE) };
    if block > 0 && roll_pct(w, block) {
        let blocked = fixed::from_int(inv::item_stat(w, b, inv::STAT_BLOCK_AMOUNT));
        dmg = (dmg - blocked).max(0);
    }
    let before = w.hp[b];
    w.spell.attack_hit = true;
    rt.inflict(w, b, dmg, i as i32);
    w.spell.attack_hit = false;
    let dealt = (before - w.hp[b]).max(0);
    let steal = status::stat(w, i, S_LIFESTEAL) + extra_steal.max(0);
    if steal > 0 && dealt > 0 {
        rt.heal(w, i, (dealt as i64 * steal as i64 / 100) as i32);
    }
    if w.alive[b] != 0 {
        let ranged = rt.is_ranged(w, i);
        let ranged_chance = inv::item_stat(w, i, inv::STAT_BASH_CHANCE_RANGED);
        let bash = if ranged && ranged_chance > 0 { ranged_chance } else { status::stat(w, i, S_BASH_CHANCE) };
        if bash > 0 && w.ticks >= w.bash_ready[i] && roll_pct(w, bash) {
            let ticks = status::stat(w, i, S_BASH_TICKS).max(1);
            rt.apply_status(w, b, STUN, ticks, ONE);
            let extra_bonus = inv::item_stat(w, i, inv::STAT_BASH_DAMAGE);
            if extra_bonus > 0 {
                let extra = armour_scaled(fixed::from_int(extra_bonus), w.armour_scale[b]);
                rt.inflict(w, b, extra, i as i32);
            }
            let cooldown = inv::item_stat(w, i, inv::STAT_BASH_COOLDOWN);
            if cooldown > 0 {
                w.bash_ready[i] = w.ticks.saturating_add(cooldown as u32);
            }
        }
    }
    rt.cleave(w, i, b, raw);
    rt.hit_procs(w, i, b);
}

fn is_structure(w: &EngineWorld, i: usize) -> bool {
    w.filter[i] & FILTER_STRUCTURE != 0
}
