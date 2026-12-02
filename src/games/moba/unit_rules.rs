use crate::engine::fixed::ONE;
use crate::engine::replay_commands::Command;
use crate::engine::status::stat;
use crate::engine::world::EngineWorld;

use super::externals;
use super::rules::{rule, MobaRules, Record};

const MAGIC_RESIST: usize = 11;
const DAMAGE_REDUCTION: usize = 30;
const REDUCED_RESPONSE: i32 = 1;
const IMMUNE_RESPONSE: i32 = 2;
const MAX: i64 = 2_147_483_647;
const MAX_POINTS: i64 = 120;
const EASY_TOWER_TAKES_PCT: i64 = 150;

fn tdiv(a: i64, b: i64) -> i64 {
    a / b
}

fn armour_scale(armour: i64, k: i64) -> i64 {
    let one = i64::from(ONE);
    let decay = one - k;
    if armour >= 0 {
        let ka = (k * armour).div_euclid(one);
        return one - tdiv(ka * one, one + ka);
    }
    let depth = -armour;
    let whole = depth.div_euclid(one);
    let part = depth.rem_euclid(one);
    let mut power = one;
    for _ in 0..whole.min(MAX_POINTS) {
        power = (power * decay).div_euclid(one);
    }
    power = (power * (one - (k * part).div_euclid(one))).div_euclid(one);
    2 * one - power
}

fn eff_armour(w: &EngineWorld, u: usize) -> i64 {
    let one = i64::from(ONE);
    let hundredths = i64::from(stat(w, u, crate::engine::spell::S_ARMOR_X100)) * one / 100;
    i64::from(w.armor[u]).wrapping_add(i64::from(crate::engine::fixed::from_int(stat(w, u, crate::engine::spell::S_ARMOR)))).wrapping_add(hundredths)
}

fn magic_base(w: &EngineWorld, u: usize) -> i64 {
    i64::from(w.attributed.kind_def(w.type_of[u]).map_or(0, |def| def.magic_resist))
}

fn magic_keep(w: &EngineWorld, u: usize) -> i64 {
    tdiv((100 - magic_base(w, u)) * (100 - i64::from(stat(w, u, MAGIC_RESIST))), 100)
}

fn damage_keep(w: &EngineWorld, u: usize) -> i64 {
    let reduction = i64::from(stat(w, u, DAMAGE_REDUCTION)).clamp(-100, 100);
    let mut keep = 100 - reduction;
    if externals::easy_mode_tower(w, u) {
        keep = keep * EASY_TOWER_TAKES_PCT / 100;
    }
    keep
}

fn response_keep(w: &EngineWorld, u: usize, reduced_pct: i64) -> i64 {
    match i32::from(w.response[u]) {
        IMMUNE_RESPONSE => 0,
        REDUCED_RESPONSE => reduced_pct,
        _ => 100,
    }
}

fn data_miss(w: &EngineWorld, u: usize) -> i64 {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.unit_ext.get(k)).map_or(0, |e| i64::from(e.miss_chance))
}

fn type_speed_milli(w: &EngineWorld, u: usize) -> i64 {
    usize::try_from(w.type_of[u]).ok().and_then(|k| w.cat.units.get(k)).map_or(0, |def| i64::from(def.speed))
}

fn speed_bounds(w: &EngineWorld, u: usize, speed_min: i64, speed_max: i64, point: i64) -> (i64, i64) {
    let own = i64::from(w.speed[u]);
    if own <= 0 {
        return (0, MAX);
    }
    if let Some(hasted) = externals::haste_speed(w, u) {
        return (hasted, hasted);
    }
    if let Some(locked) = externals::speed_lock(w, u) {
        return (locked, locked);
    }
    let type_base = tdiv(type_speed_milli(w, u) * i64::from(ONE), 1000);
    let floor_value = speed_min * point;
    let ceil_value = speed_max * point;
    (floor_value.min(own), ceil_value.max(type_base))
}

pub fn apply_turn_rate(rules: &mut MobaRules, w: &mut EngineWorld, unit: usize, rec: &mut Record) {
    let rate = externals::turn_rate(w, unit);
    if rate > 0 {
        rules.emit(w, Command::SetTurnRate { unit, deg: rate as i32 });
    }
    rec.turn = true;
}

pub fn on_tick(rules: &mut MobaRules, w: &mut EngineWorld) {
    let k = rule(w, "armour_per_point_q16");
    let speed_min = rule(w, "move_speed_min");
    let speed_max = rule(w, "move_speed_max");
    let point = rule(w, "speed_point_q16");
    let melee = rule(w, "melee_range_q16");
    let reduced_pct = rule(w, "reduced_response_pct");
    let units: Vec<usize> = (0..w.n).filter(|&u| w.alive[u] != 0).collect();
    for u in units {
        let mut rec = rules.applied.remove(&u).unwrap_or_default();
        if !rec.turn {
            apply_turn_rate(rules, w, u, &mut rec);
        }
        let armour = armour_scale(eff_armour(w, u), k);
        if rec.armour != Some(armour) {
            rec.armour = Some(armour);
            rules.emit(w, Command::SetArmourScale { unit: u, scale: armour as i32 });
        }
        let magic = magic_keep(w, u);
        if rec.magic != Some(magic) {
            rec.magic = Some(magic);
            rules.emit(w, Command::SetMagicKeep { unit: u, pct: magic as i32 });
        }
        let damage = damage_keep(w, u);
        if rec.damage != Some(damage) {
            rec.damage = Some(damage);
            rules.emit(w, Command::SetDamageKeep { unit: u, pct: damage as i32 });
        }
        let response = response_keep(w, u, reduced_pct);
        if rec.response != Some(response) {
            rec.response = Some(response);
            rules.emit(w, Command::SetResponseKeep { unit: u, pct: response as i32 });
        }
        let (floor, cap) = speed_bounds(w, u, speed_min, speed_max, point);
        if rec.floor != Some(floor) || rec.cap != Some(cap) {
            rec.floor = Some(floor);
            rec.cap = Some(cap);
            rules.emit(w, Command::SetSpeedBounds { unit: u, floor: floor as i32, cap: cap as i32 });
        }
        let range = w.range_q[u];
        let mut miss = if i64::from(range) <= melee { 0 } else { data_miss(w, u) };
        miss = miss.max(externals::blind_miss(w, u));
        let blinded = externals::blinded_miss(w, u);
        if blinded > miss {
            miss = blinded;
        }
        if rec.miss != Some(miss) {
            rec.miss = Some(miss);
            rules.emit(w, Command::SetMissChance { unit: u, chance: miss as i32 });
        }
        rules.applied.insert(u, rec);
    }
}
