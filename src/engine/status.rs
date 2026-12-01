use super::fixed;
use super::spell::S_ATTACK_SPEED;
use super::world::{EngineWorld, STATUS_KINDS};

pub const EFFECT_STUN: u16 = 11;
pub const EFFECT_INVISIBILITY: u16 = 15;
pub const SLOW_NONE: i32 = fixed::ONE;

pub const STUN: usize = 0;
pub const SLOW: usize = 1;
pub const ROOT: usize = 3;
pub const INVISIBLE: usize = 4;
pub const TAUNT: usize = 5;
pub const HEX: usize = 6;
pub const DISARM: usize = 7;
pub const SPELL_IMMUNE: usize = 8;
pub const INVULNERABLE: usize = 9;
pub const PHYSICAL_IMMUNE: usize = 12;
pub const DEATH_PREVENTION: usize = 13;
pub const BLIND: usize = 14;
pub const REVEALED: usize = 15;
pub const SLEEP: usize = 16;

pub const STATUS_NAMES: [&str; STATUS_KINDS] = [
    "stun", "slow", "silence", "root", "invisibility", "taunt", "hex", "disarm", "spell_immunity", "invulnerable", "break", "mute",
    "physical_immunity", "death_prevention", "blind", "revealed", "sleep",
];

pub fn status_left(w: &EngineWorld, i: usize, kind: usize) -> i32 {
    if i >= w.n || kind >= STATUS_KINDS {
        return 0;
    }
    w.status_left[i * STATUS_KINDS + kind]
}

pub fn slow_multiplier(w: &EngineWorld, i: usize) -> i32 {
    if status_left(w, i, SLOW) > 0 { w.slow_mul[i] } else { SLOW_NONE }
}

pub fn stunned(w: &EngineWorld, i: usize) -> bool {
    status_left(w, i, STUN) > 0 || status_left(w, i, SLEEP) > 0
}

pub fn rooted(w: &EngineWorld, i: usize) -> bool {
    status_left(w, i, ROOT) > 0
}

pub fn invulnerable(w: &EngineWorld, i: usize) -> bool {
    status_left(w, i, INVULNERABLE) > 0
}

pub fn spell_immune(w: &EngineWorld, i: usize) -> bool {
    status_left(w, i, SPELL_IMMUNE) > 0
}

pub fn hexed(w: &EngineWorld, i: usize) -> bool {
    status_left(w, i, HEX) > 0
}

pub fn disarmed(w: &EngineWorld, i: usize) -> bool {
    status_left(w, i, DISARM) > 0 || hexed(w, i)
}

pub fn stat(w: &EngineWorld, i: usize, code: usize) -> i32 {
    w.spell.smod.get(i * super::spell::STAT_COUNT + code).copied().unwrap_or(0)
}

pub fn bounded_stat(w: &EngineWorld, i: usize, code: usize) -> i32 {
    let (lo, hi) = (w.spell.stat_bounds[2 * code], w.spell.stat_bounds[2 * code + 1]);
    stat(w, i, code).clamp(lo, hi)
}

pub fn attack_period(w: &EngineWorld, i: usize) -> i32 {
    let total = (100 + bounded_stat(w, i, S_ATTACK_SPEED)).max(1) as i64;
    ((w.period[i] as i64 * 100 / total) as i32).max(1)
}

pub fn is_illusion(w: &EngineWorld, j: usize) -> bool {
    w.spell.ill_out.get(j).is_some_and(|&v| v != 0)
}

pub fn status_flag(w: &EngineWorld, code: usize) -> i32 {
    w.spell.status_flags.get(code).copied().unwrap_or(0)
}

pub fn effective_speed(w: &EngineWorld, i: usize) -> i32 {
    let sets_speed = (0..STATUS_KINDS).any(|k| status_left(w, i, k) > 0 && status_flag(w, k) & super::spell::STATUS_SETS_SPEED != 0);
    if sets_speed {
        let own = w.spell.hex_speed.get(i).copied().unwrap_or(0);
        if own > 0 {
            return fixed::from_milli(own);
        }
    }
    let mul = slow_multiplier(w, i);
    let boosted = (w.speed[i] as i64 + stat(w, i, super::spell::S_SPEED) as i64 * fixed::ONE as i64 / 1000)
        * (100 + stat(w, i, super::spell::S_SPEED_PCT) as i64).max(0)
        / 100;
    let speed = if mul == SLOW_NONE { boosted as i32 } else { ((boosted * mul as i64) >> fixed::SHIFT) as i32 };
    if w.speed[i] <= 0 {
        return speed;
    }
    speed.max(w.speed_floor[i]).min(w.speed_cap[i])
}
