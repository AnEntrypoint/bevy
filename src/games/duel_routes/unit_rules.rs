use crate::engine::fixed::{from_int, ONE};
use crate::engine::replay_commands::Command;
use crate::engine::spell::{S_ARMOR, S_ARMOR_X100};
use crate::engine::status::stat;
use crate::engine::world::EngineWorld;

use super::rules::{rule, Rules};

const MAGIC_RESIST: usize = 11;
const DAMAGE_REDUCTION: usize = 30;
const REDUCED_RESPONSE: i32 = 1;
const IMMUNE_RESPONSE: i32 = 2;
const MAX: i64 = 2_147_483_647;

fn tdiv(a: i64, b: i64) -> i64 {
    a / b
}

fn from_milli(m: i64) -> i64 {
    tdiv(m * i64::from(ONE), 1000)
}

fn eff_armour(w: &EngineWorld, u: usize) -> i64 {
    let hundredths = i64::from(stat(w, u, S_ARMOR_X100)) * i64::from(ONE) / 100;
    i64::from(w.armor[u]).wrapping_add(i64::from(from_int(stat(w, u, S_ARMOR)))).wrapping_add(hundredths)
}

fn armour_scale(armour: i64, k: i64) -> i64 {
    let one = i64::from(ONE);
    let ka = (k * armour).div_euclid(one);
    one - tdiv(ka * one, one + ka.abs())
}

fn type_def(w: &EngineWorld, u: usize) -> Option<&crate::engine::data::types::Unit> {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k))
}

fn type_speed_milli(w: &EngineWorld, u: usize) -> i64 {
    type_def(w, u).map_or(0, |def| i64::from(def.speed))
}

fn data_miss_chance(w: &EngineWorld, u: usize) -> i64 {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.unit_ext.get(k)).map_or(0, |e| i64::from(e.miss_chance))
}

fn magic_base(w: &EngineWorld, u: usize) -> i64 {
    let kind = w.type_of[u];
    i64::from(w.attributed.kind_def(kind).map_or(0, |def| def.magic_resist))
}

fn magic_keep(w: &EngineWorld, u: usize) -> i64 {
    let base = magic_base(w, u);
    let bonus = i64::from(stat(w, u, MAGIC_RESIST));
    tdiv((100 - base) * (100 - bonus), 100)
}

fn damage_keep(w: &EngineWorld, u: usize) -> i64 {
    let reduction = i64::from(stat(w, u, DAMAGE_REDUCTION)).clamp(-100, 100);
    100 - reduction
}

fn response_keep(w: &EngineWorld, u: usize, reduced_pct: i64) -> i64 {
    match i32::from(w.response[u]) {
        IMMUNE_RESPONSE => 0,
        REDUCED_RESPONSE => reduced_pct,
        _ => 100,
    }
}

fn speed_bounds(w: &EngineWorld, u: usize, speed_min: i64, speed_max: i64, point: i64) -> (i64, i64) {
    let own = i64::from(w.speed[u]);
    if own <= 0 {
        return (0, MAX);
    }
    let type_base = from_milli(type_speed_milli(w, u));
    ((speed_min * point).min(own), (speed_max * point).max(type_base))
}

pub fn on_tick(rules: &mut Rules, w: &mut EngineWorld) {
    let k = rule(w, "armour_per_point_q16");
    let speed_min = rule(w, "move_speed_min");
    let speed_max = rule(w, "move_speed_max");
    let point = rule(w, "speed_point_q16");
    let melee = rule(w, "melee_range_q16");
    let reduced_pct = rule(w, "reduced_response_pct");
    let units: Vec<usize> = (0..w.n).filter(|&u| w.alive[u] != 0).collect();
    for u in units {
        let scale = armour_scale(eff_armour(w, u), k);
        rules.emit(w, Command::SetArmourScale { unit: u, scale: scale as i32 });
        rules.emit(w, Command::SetMagicKeep { unit: u, pct: magic_keep(w, u) as i32 });
        rules.emit(w, Command::SetDamageKeep { unit: u, pct: damage_keep(w, u) as i32 });
        rules.emit(w, Command::SetResponseKeep { unit: u, pct: response_keep(w, u, reduced_pct) as i32 });
        let (floor, cap) = speed_bounds(w, u, speed_min, speed_max, point);
        rules.emit(w, Command::SetSpeedBounds { unit: u, floor: floor as i32, cap: cap as i32 });
        let range = w.range_q[u];
        let chance = if i64::from(range) <= melee { 0 } else { data_miss_chance(w, u) };
        rules.emit(w, Command::SetMissChance { unit: u, chance: chance as i32 });
    }
}
