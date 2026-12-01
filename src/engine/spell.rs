use super::data::types::{Ability, Effect};
use super::data::reader::LoadError;

pub const FIRST_SPELL_KIND: u16 = 20;
pub const K_DOT: u16 = 20;
pub const K_STATUS: u16 = 21;
pub const K_TIMED_STAT: u16 = 22;
pub const K_AOE: u16 = 23;
pub const K_CHAIN: u16 = 25;
pub const K_ZONE: u16 = 26;
pub const K_RESOURCE: u16 = 28;
pub const K_IF_KILL: u16 = 29;
pub const K_ATTACK: u16 = 30;
pub const K_POINT_MOVE: u16 = 31;
pub const K_REFRESH: u16 = 32;
pub const K_DISPLACE: u16 = 34;
pub const K_DAMAGE_BY: u16 = 35;
pub const K_ITEM_FORM: u16 = 36;
pub const K_EXECUTE: u16 = 37;
pub const K_WALL: u16 = 38;

const DISPLACE_FALLOFF: i32 = 8;
const DISPLACE_MODE_MAX: i32 = 4;
const DAMAGE_BY_MIN: i32 = 1;
const DAMAGE_BY_MAX: i32 = 9;
const FORM_SWAP: i32 = 0;
const FORM_SPEND_CHARGE: i32 = 1;

fn displace_params_valid(p0: i32, p1: i32, p2: i32, p3: i32) -> bool {
    p0 >= 0
        && p2 >= 0
        && p3 >= 0
        && ((0..=DISPLACE_MODE_MAX).contains(&p1)
            || ((DISPLACE_FALLOFF..=DISPLACE_FALLOFF + DISPLACE_MODE_MAX).contains(&p1) && p3 > 0))
}

fn damage_by_params_valid(p0: i32, p1: i32, p2: i32, p3: i32) -> bool {
    p0 >= 0 && (DAMAGE_BY_MIN..=DAMAGE_BY_MAX).contains(&p1) && p2 & 3 != 0 && spell_type_valid(p2) && p3 >= 0
}

fn item_form_params_valid(p1: i32, p2: i32, p3: i32) -> bool {
    (FORM_SWAP..=FORM_SPEND_CHARGE).contains(&p1) && p2 >= 0 && p3 >= 0
}

pub const FLAG_PASSIVE: u16 = 1;
pub const FLAG_AURA: u16 = 2;
pub const FLAG_PROC_ATTACK: u16 = 4;
pub const FLAG_PROC_ATTACKED: u16 = 8;
pub const FLAG_PIERCE: u16 = 16;
pub const FLAG_GROUND_PULSE: u16 = 32;
pub const FLAG_COUNTED: u16 = 64;
pub const FLAG_PASSIVE_STATS: u16 = 128;
pub const FLAG_CASTABLE_WITHOUT_SKILL: u16 = 1024;
pub const FLAG_MASK: u16 = 2047;

pub const STATUS_ENDS_CHANNEL: i32 = 1;
pub const STATUS_PIERCES_IMMUNITY: i32 = 2;
pub const STATUS_NO_RESIST: i32 = 4;
pub const STATUS_RECORDS_SOURCE: i32 = 8;
pub const STATUS_SETS_SPEED: i32 = 16;
pub const STATUS_BLOCKS_PROCS: i32 = 32;

pub const SPELL_KIND_MASK: i32 = 3;
pub const SPELL_ATTACK_SHIFT: i32 = 2;
pub const SPELL_ATTACK_MAX: i32 = 9;
const CHAIN_TYPE_MASK: i32 = 0x00FF_FFFF;

pub fn spell_type_valid(value: i32) -> bool {
    value >= 0 && (value >> SPELL_ATTACK_SHIFT) <= SPELL_ATTACK_MAX
}

pub const STAT_COUNT: usize = 32;
pub const S_DAMAGE: usize = 0;
pub const S_ARMOR: usize = 1;
pub const S_HEALTH: usize = 2;
pub const S_SPEED: usize = 3;
pub const S_RANGE: usize = 4;
pub const S_EVASION: usize = 5;
pub const S_CRIT_CHANCE: usize = 6;
pub const S_CRIT_MULT: usize = 7;
pub const S_CLEAVE: usize = 8;
pub const S_CLEAVE_RADIUS: usize = 9;
pub const S_LIFESTEAL: usize = 10;
pub const S_MAGIC_RESIST: usize = 11;
pub const S_ATTACK_SPEED: usize = 12;
pub const S_SLOT_13: usize = 13;
pub const S_HEALTH_REGEN: usize = 14;
pub const S_SLOT_15: usize = 15;
pub const S_SPELL_AMP: usize = 16;
pub const S_BASH_CHANCE: usize = 17;
pub const S_BASH_TICKS: usize = 18;
pub const S_SPEED_PCT: usize = 19;
pub const S_CDR: usize = 20;
pub const S_STATUS_RESIST: usize = 21;
pub const S_SPELL_LIFESTEAL: usize = 25;
pub const S_ARMOR_X100: usize = 26;
pub const S_CAST_RANGE: usize = 27;
pub const S_CLEAVE_W0: usize = 28;
pub const S_CLEAVE_W1: usize = 29;
pub const S_DENY_MARK: usize = 30;
pub const S_ATTACK_BONUS: usize = 31;

pub const SCALED_SLOTS: usize = 6;
pub const MOD_SLOTS: usize = 8;
const AXTN_RECORD: usize = 256;
const AXTN_SCALED_AT: usize = 40;
const AXTN_MODS_AT: usize = 160;
pub const MOD_FIELD_FIRST: u8 = 250;
pub const SCALED_CAST_POINT: u8 = 251;
pub const SCALED_CAST_RANGE: u8 = 252;
pub const SCALED_PERIOD: u8 = 253;
pub const SCALED_CHANCE: u8 = 254;
const SKILL_RANKS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scaled {
    pub used: bool,
    pub effect: u8,
    pub param: u8,
    pub values: [i32; SKILL_RANKS],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mod {
    pub used: bool,
    pub cond: u8,
    pub effect: u8,
    pub param: u8,
    pub mode: u8,
    pub delta: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AbilityExt {
    pub flags: u16,
    pub cast_point: u16,
    pub period: i32,
    pub cast_range: i32,
    pub chance: i32,
    pub scatter_min: i32,
    pub scatter_max: i32,
    pub charges: i32,
    pub charge_restore: i32,
    pub break_range: i32,
    pub line_extra: i32,
    pub scaled: [Scaled; SCALED_SLOTS],
    pub mods: [Mod; MOD_SLOTS],
}

fn le_i32(b: &[u8], at: usize) -> i32 {
    i32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub fn parse_ext(
    bytes: &[u8],
    (off, count): (usize, usize),
    abilities: &[Ability],
    _effects: &[Effect],
) -> Result<Vec<AbilityExt>, LoadError> {
    if count != abilities.len() {
        return Err(LoadError::Range("AXTN count is not the ABIL count"));
    }
    let mut out = Vec::with_capacity(count);
    for (n, ability) in abilities.iter().enumerate() {
        let at = off + n * AXTN_RECORD;
        let rec = bytes.get(at..at + AXTN_RECORD).ok_or(LoadError::Truncated("AXTN record"))?;
        let flags = u16::from_le_bytes([rec[0], rec[1]]);
        if flags & !FLAG_MASK != 0 {
            return Err(LoadError::Range("AXTN flags"));
        }
        let mut e = AbilityExt {
            flags,
            cast_point: u16::from_le_bytes([rec[2], rec[3]]),
            period: le_i32(rec, 4),
            cast_range: le_i32(rec, 8),
            chance: le_i32(rec, 12),
            scatter_min: le_i32(rec, 16),
            scatter_max: le_i32(rec, 20),
            charges: le_i32(rec, 24),
            charge_restore: le_i32(rec, 28),
            break_range: le_i32(rec, 32),
            line_extra: le_i32(rec, 36),
            ..AbilityExt::default()
        };
        if e.period < 0
            || e.cast_range < 0
            || !(0..=100).contains(&e.chance)
            || e.scatter_min < 0
            || e.scatter_max < e.scatter_min
            || e.charges < 0
            || e.charge_restore < 0
            || e.break_range < 0
            || e.line_extra < 0
        {
            return Err(LoadError::Range("AXTN header"));
        }
        for k in 0..SCALED_SLOTS {
            let s = AXTN_SCALED_AT + k * 20;
            if rec[s] == 0 {
                continue;
            }
            let (effect, param) = (rec[s + 1], rec[s + 2]);
            let header = (SCALED_CAST_POINT..=SCALED_CHANCE).contains(&effect);
            if !(header || (effect as usize) < ability.effect_count as usize) || param >= 4 {
                return Err(LoadError::Range("AXTN scaled entry"));
            }
            let mut values = [0; SKILL_RANKS];
            for (r, v) in values.iter_mut().enumerate() {
                *v = le_i32(rec, s + 4 + 4 * r);
            }
            e.scaled[k] = Scaled { used: true, effect, param, values };
        }
        for k in 0..MOD_SLOTS {
            let m = AXTN_MODS_AT + k * 12;
            if rec[m] == 0 {
                continue;
            }
            let (cond, effect, param, mode) = (rec[m + 1], rec[m + 2], rec[m + 3], rec[m + 4]);
            let field = effect >= MOD_FIELD_FIRST;
            let ok = cond < 10
                && mode <= 1
                && if field {
                    effect < MOD_FIELD_FIRST + 5
                } else {
                    (effect as usize) < ability.effect_count as usize && param < 4
                };
            if !ok {
                return Err(LoadError::Range("AXTN modifier"));
            }
            e.mods[k] = Mod { used: true, cond, effect, param, mode, delta: le_i32(rec, m + 8) };
        }
        out.push(e);
    }
    Ok(out)
}

pub fn spell_effect_error(e: &Effect) -> Option<&'static str> {
    let ok = match e.kind {
        K_DOT => e.p0 >= 0 && e.p1 >= 1 && e.p2 >= 1 && spell_type_valid(e.p3),
        K_STATUS => (0..STATUS_KINDS as i32).contains(&e.p0) && e.p1 >= 1,
        K_TIMED_STAT => (0..STAT_COUNT as i32).contains(&e.p0) && e.p2 >= 1 && (0..=1).contains(&e.p3),
        K_AOE => e.p0 >= 0 && (0..=63).contains(&e.p1) && (0..=16).contains(&e.p2) && e.p3 >= 0,
        K_CHAIN => e.p0 >= 0 && e.p1 >= 0 && e.p2 >= 0 && spell_type_valid(e.p3 & CHAIN_TYPE_MASK),
        K_ZONE => e.p0 >= 0 && e.p1 >= 1 && e.p2 >= 1 && e.p3 >= 0,
        K_RESOURCE => e.p0 >= 0 && (0..=3).contains(&e.p1) && e.p2 >= 0 && (e.p2 == 0 || e.p1 == 1),
        K_IF_KILL => (1..=16).contains(&e.p0),
        K_ATTACK => e.p0 >= 0 && e.p1 >= 0,
        K_POINT_MOVE => e.p0 >= 0,
        K_REFRESH => (1..=3).contains(&e.p0),
        K_DISPLACE => displace_params_valid(e.p0, e.p1, e.p2, e.p3),
        K_WALL => e.p0 > 0 && e.p1 >= 1 && (0..=1).contains(&e.p3),
        K_DAMAGE_BY => damage_by_params_valid(e.p0, e.p1, e.p2, e.p3),
        K_ITEM_FORM => e.p0 >= 0 && item_form_params_valid(e.p1, e.p2, e.p3),
        K_EXECUTE => e.p0 >= 0 && e.p1 >= 0 && e.p2 & 3 != 0 && (0..=1).contains(&e.p3),
        _ => return Some("unknown spell effect kind"),
    };
    (!ok).then_some("spell effect parameters")
}

pub const STATUS_KINDS: usize = 17;
