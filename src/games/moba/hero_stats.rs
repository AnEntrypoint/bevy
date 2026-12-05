use std::collections::BTreeMap;

use crate::engine::bots::BotWorld;
use crate::engine::inventory::item_bonus;
use crate::engine::spell::{S_ARMOR_X100, S_ATTACK_SPEED, S_DAMAGE, S_HEALTH, S_HEALTH_REGEN, STAT_COUNT};
use crate::engine::status::stat;
use crate::engine::world::EngineWorld;

use super::rules::rule;

const S_MANA_REGEN: usize = 13;
const S_MAX_MANA: usize = 15;
const ATTRIBUTE_STATS: [(&str, usize); 3] = [("strength", 22), ("agility", 23), ("intelligence", 24)];

pub fn apply(w: &mut EngineWorld, applied: &mut BTreeMap<(usize, usize), i32>) {
    let hp_per_attr = rule(w, "hp_per_attr_a");
    let hp_regen_per_attr = rule(w, "hp_regen_per_attr_a_x100");
    let universal_pct = rule(w, "universal_damage_pct");
    let armour_per_attr = rule(w, "armour_per_attr_b_x100");
    let armour_penalty = rule(w, "armour_base_penalty_x100");
    let mana_base = rule(w, "mana_base_default");
    let mana_per_attr = rule(w, "mana_per_attr_c");
    let mana_regen_per_attr = rule(w, "mana_regen_per_attr_c_x100");
    for u in 0..w.n {
        if w.alive[u] == 0 || !w.is_hero(u) {
            continue;
        }
        let Some(def) = w.attributed.kind_def(w.type_of[u]) else { continue };
        let level = w.xp_curve().iter().filter(|&&t| t <= w.xp(u)).count() as i64;
        let attr = |w: &EngineWorld, k: usize| -> i64 {
            let (name, code) = ATTRIBUTE_STATS[k];
            i64::from(def.base[k]) + i64::from(def.gain[k]) * level + (i64::from(item_bonus(w, u, name)) + i64::from(stat(w, u, code))) * 100
        };
        let (s, a, n) = (attr(w, 0), attr(w, 1), attr(w, 2));
        let damage_x100 = match def.primary {
            0 => s,
            1 => a,
            2 => n,
            _ => (s + a + n) * universal_pct / 100,
        };
        let mana_default = if def.mana == 0 { mana_base } else { 0 };
        let targets = [
            (S_HEALTH, (hp_per_attr * s).div_euclid(100)),
            (S_HEALTH_REGEN, (hp_regen_per_attr * s).div_euclid(100)),
            (S_DAMAGE, damage_x100.div_euclid(100)),
            (S_ARMOR_X100, (a * armour_per_attr).div_euclid(100) - armour_penalty),
            (S_ATTACK_SPEED, a.div_euclid(100)),
            (S_MAX_MANA, mana_default + (mana_per_attr * n).div_euclid(100)),
            (S_MANA_REGEN, (mana_regen_per_attr * n).div_euclid(100)),
        ];
        for (code, target) in targets {
            set_bonus(w, applied, u, code, target as i32);
        }
    }
}

fn set_bonus(w: &mut EngineWorld, applied: &mut BTreeMap<(usize, usize), i32>, unit: usize, code: usize, target: i32) {
    let prev = applied.get(&(unit, code)).copied().unwrap_or(0);
    if target == prev {
        return;
    }
    if let Some(slot) = w.spell.smod.get_mut(unit * STAT_COUNT + code) {
        *slot += target - prev;
    }
    applied.insert((unit, code), target);
}
