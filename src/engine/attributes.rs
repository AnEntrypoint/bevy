use std::collections::BTreeMap;

use super::data::reader::Catalog;
use super::fixed;
use super::units::{Attributed, Position};


#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttrDef {
    pub primary: u8,
    pub base: [i32; 3],
    pub gain: [i32; 3],
    pub mana: i32,
    pub mana_regen: i32,
    pub hp_regen: i32,
    pub armor: i32,
    pub magic_resist: i32,
    pub bat: i32,
    pub damage: i32,
}

impl AttrDef {
    pub fn parse(rest: &str) -> Option<AttrDef> {
        let mut d = AttrDef::default();
        for pair in rest.split_whitespace() {
            let (k, v) = pair.split_once('=')?;
            let v: i32 = v.parse().ok()?;
            match k {
                "primary" if (0..=3).contains(&v) => d.primary = v as u8,
                "str" => d.base[0] = v,
                "agi" => d.base[1] = v,
                "int" => d.base[2] = v,
                "str_gain" => d.gain[0] = v,
                "agi_gain" => d.gain[1] = v,
                "int_gain" => d.gain[2] = v,
                "mana" => d.mana = v,
                "mana_regen" => d.mana_regen = v,
                "hp_regen" => d.hp_regen = v,
                "armor" => d.armor = v,
                "mr" if (0..=100).contains(&v) => d.magic_resist = v,
                "bat" => d.bat = v,
                "damage" => d.damage = v,
                _ => return None,
            }
        }
        let nonneg = d.base.iter().chain(d.gain.iter()).chain([d.mana, d.bat, d.damage].iter()).all(|&v| v >= 0);
        nonneg.then_some(d)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrRules {
    pub aggro_priority: bool,
    pub channel_damage_interrupt: bool,
    pub aggro_hold_s: i32,
    pub waypoint_reach_milli: i32,
}

const REQUIRED_KEYS: &[&str] = &["waypoint_reach_milli"];

impl Default for AttrRules {
    fn default() -> Self {
        AttrRules {
            aggro_priority: false,
            channel_damage_interrupt: true,
            aggro_hold_s: 3,
            waypoint_reach_milli: 0,
        }
    }
}

impl AttrRules {
    pub fn set_from_text(&mut self, text: &str) -> Option<BTreeMap<String, i32>> {
        let mut next = *self;
        let mut named = BTreeMap::new();
        let mut seen: Vec<&str> = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (key, value) = line.split_once('=')?;
            let v: i32 = value.trim().parse().ok()?;
            let key = key.trim();
            seen.push(key);
            let slot = match key {
                "channel_damage_interrupt" => {
                    if !(0..=1).contains(&v) {
                        return None;
                    }
                    next.channel_damage_interrupt = v == 1;
                    continue;
                }
                "aggro_priority" => {
                    if !(0..=1).contains(&v) {
                        return None;
                    }
                    next.aggro_priority = v == 1;
                    continue;
                }
                "aggro_hold_s" => &mut next.aggro_hold_s,
                "waypoint_reach_milli" => &mut next.waypoint_reach_milli,
                _ => {
                    named.insert(key.to_string(), v);
                    continue;
                }
            };
            *slot = v;
        }
        if !REQUIRED_KEYS.iter().all(|k| seen.contains(k)) {
            return None;
        }
        if next.aggro_hold_s < 0 || next.waypoint_reach_milli < 0 {
            return None;
        }
        *self = next;
        Some(named)
    }
}

pub trait UnitStats {
    fn stat(&self, unit: usize, slot: usize) -> i32;
}

pub const S_HEALTH: usize = 0;
pub const S_HEALTH_REGEN: usize = 1;
pub const S_MANA: usize = 13;
pub const S_MANA_REGEN: usize = 15;

pub const TICKS_PER_SECOND: u32 = 16;

#[derive(Default)]
pub struct AttrTable {
    pub rules: AttrRules,
    pub named: BTreeMap<String, i32>,
    pub defs: Vec<Option<AttrDef>>,
}

impl AttrTable {
    pub fn load(&mut self, unit_index: &dyn Fn(&str) -> Option<usize>, unit_count: usize, text: &str) -> bool {
        let mut rest = String::new();
        let mut defs = self.defs.clone();
        defs.resize(unit_count, None);
        for line in text.lines() {
            let Some(body) = line.trim().strip_prefix("attr ") else {
                rest.push_str(line);
                rest.push('\n');
                continue;
            };
            let (name, pairs) = body.trim().split_once(' ').unwrap_or((body.trim(), ""));
            let (Some(k), Some(d)) = (unit_index(name), AttrDef::parse(pairs)) else {
                return false;
            };
            defs[k] = Some(d);
        }
        let mut rules = self.rules;
        let Some(named) = rules.set_from_text(&rest) else {
            return false;
        };
        self.rules = rules;
        self.named = named;
        self.defs = defs;
        true
    }

    pub fn rule(&self, key: &str) -> Option<i32> {
        match key {
            "aggro_priority" => Some(i32::from(self.rules.aggro_priority)),
            "channel_damage_interrupt" => Some(i32::from(self.rules.channel_damage_interrupt)),
            "aggro_hold_s" => Some(self.rules.aggro_hold_s),
            "waypoint_reach_milli" => Some(self.rules.waypoint_reach_milli),
            _ => self.named.get(key).copied(),
        }
    }

    pub fn kind_def(&self, kind: u32) -> Option<AttrDef> {
        self.defs.get(kind as usize).copied().flatten()
    }

    pub fn field(&self, kind: u32, name: &str) -> Option<i32> {
        let d = self.kind_def(kind)?;
        Some(match name {
            "primary" => i32::from(d.primary),
            "str" => d.base[0],
            "agi" => d.base[1],
            "int" => d.base[2],
            "str_gain" => d.gain[0],
            "agi_gain" => d.gain[1],
            "int_gain" => d.gain[2],
            "mana" => d.mana,
            "mana_regen" => d.mana_regen,
            "hp_regen" => d.hp_regen,
            "armor" => d.armor,
            "mr" => d.magic_resist,
            "bat" => d.bat,
            "damage" => d.damage,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttrRow {
    pub alive: bool,
    pub kind: u32,
    pub attributed: Option<Attributed>,
    pub gold: i32,
    pub energy: i32,
    pub mana_max: i32,
    pub hp: i32,
    pub hp_max: i32,
    pub armor: i32,
    pub damage: i32,
    pub period: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrOut {
    Revive { unit: usize, x: i32, y: i32 },
}

pub struct Ctx<'a> {
    pub cat: &'a Catalog,
    pub table: &'a AttrTable,
    pub stats: &'a dyn UnitStats,
    pub ticks: u32,
}

fn q16(x100: i64) -> i32 {
    (x100 * fixed::ONE as i64 / 100) as i32
}

pub fn unit_max_mana(ctx: &Ctx, u: usize, row: &AttrRow) -> i32 {
    if row.attributed.is_none() {
        return 0;
    }
    let base = ctx.table.kind_def(row.kind).map_or(0, |d| d.mana);
    base + ctx.stats.stat(u, S_MANA)
}

pub fn unit_mana_regen_x100(ctx: &Ctx, u: usize, row: &AttrRow) -> i32 {
    if row.attributed.is_none() {
        return 0;
    }
    ctx.table.kind_def(row.kind).map_or(0, |d| d.mana_regen) + ctx.stats.stat(u, S_MANA_REGEN)
}

pub fn apply_attr_stats(ctx: &Ctx, u: usize, row: &mut AttrRow) {
    if row.attributed.is_none() || !row.alive {
        return;
    }
    let Some(def) = ctx.cat.units.get(row.kind as usize).copied() else {
        return;
    };
    let hd = ctx.table.kind_def(row.kind);
    let new_max = fixed::from_int(def.health + ctx.stats.stat(u, S_HEALTH));
    let old_max = row.hp_max;
    row.hp_max = new_max;
    row.hp = (row.hp + (new_max - old_max)).clamp(0, new_max);
    let armor_x100 = hd.map_or(i64::from(def.armor) * 100, |d| i64::from(d.armor));
    row.armor = q16(armor_x100);
    if def.has_weapon() {
        let base = hd.map_or(0, |d| i64::from(d.damage));
        let base = if base > 0 { base } else { i64::from(def.weapon_damage) * 100 };
        row.damage = q16(base);
        if let Some(d) = hd.filter(|d| d.bat > 0) {
            let den = 10_000i64;
            let ticks = (2 * i64::from(TICKS_PER_SECOND) * i64::from(d.bat) * 100 + den) / (2 * den);
            row.period = ticks.max(1) as i32;
        }
    }
    let mana_max = unit_max_mana(ctx, u, row);
    let old_mana = row.mana_max;
    row.mana_max = mana_max;
    row.energy = (row.energy + (mana_max - old_mana)).clamp(0, mana_max);
}

pub fn regen_mana(ctx: &Ctx, u: usize, row: &mut AttrRow) {
    let max = row.mana_max;
    let rate = i64::from(unit_mana_regen_x100(ctx, u, row));
    if rate <= 0 || row.energy >= max {
        return;
    }
    let per = 100 * i64::from(TICKS_PER_SECOND);
    let t = i64::from(ctx.ticks);
    let gain = ((t + 1) * rate / per - t * rate / per) as i32;
    if gain > 0 {
        row.energy = (row.energy + gain).min(max);
    }
}

pub fn attribute_unit(ctx: &Ctx, u: usize, row: &mut AttrRow, home: Position) {
    row.attributed = Some(Attributed { home, waiting: false, respawn_at: 0 });
    row.gold = 0;
    row.mana_max = 0;
    row.energy = 0;
    apply_attr_stats(ctx, u, row);
    row.hp = row.hp_max;
}

pub fn hold_dead(row: &mut AttrRow) {
    if let Some(a) = row.attributed.as_mut() {
        a.waiting = true;
        a.respawn_at = u32::MAX;
    }
}

pub fn set_respawn(row: &mut AttrRow, ticks: u32, delay_s: Option<u32>) -> Result<(), &'static str> {
    let Some(a) = row.attributed.as_mut() else {
        return Err("not an attributed unit");
    };
    if row.alive || !a.waiting {
        return Err("not a dead attributed unit");
    }
    a.respawn_at = match delay_s {
        Some(s) => ticks.wrapping_add(s.saturating_mul(TICKS_PER_SECOND)),
        None => u32::MAX,
    };
    Ok(())
}

pub fn tick_respawns(ctx: &Ctx, rows: &mut [AttrRow], out: &mut Vec<AttrOut>) {
    for (u, row) in rows.iter_mut().enumerate() {
        if let Some(a) = row.attributed {
            if a.waiting && ctx.ticks >= a.respawn_at {
                out.push(AttrOut::Revive { unit: u, x: a.home.x, y: a.home.y });
            }
            if row.alive {
                regen_mana(ctx, u, row);
            }
        }
    }
}

pub fn finish_revive(ctx: &Ctx, u: usize, row: &mut AttrRow) {
    row.mana_max = 0;
    apply_attr_stats(ctx, u, row);
    row.hp = row.hp_max;
    if let Some(a) = row.attributed.as_mut() {
        a.waiting = false;
    }
}

pub fn set_mana_within(row: &mut AttrRow, mana: i32) -> bool {
    if !row.alive {
        return false;
    }
    let cap = if row.attributed.is_some() { row.mana_max } else { i32::MAX };
    row.energy = mana.clamp(0, cap);
    true
}

pub fn xp_bounty(cat: &Catalog, kind: u32) -> i32 {
    cat.unit_ext.get(kind as usize).map_or(0, |e| e.xp_bounty)
}

pub fn assist_radius_milli(cat: &Catalog, kind: u32) -> i32 {
    cat.unit_ext.get(kind as usize).map_or(0, |e| e.assist_radius)
}

pub fn deny_xp_pct(cat: &Catalog, kind: u32) -> i32 {
    cat.unit_ext.get(kind as usize).map_or(0, |e| i32::from(e.deny_xp_pct))
}

#[derive(Default)]
pub struct Counters(pub BTreeMap<(usize, String), i64>);

impl Counters {
    pub fn get(&self, i: usize, name: &str) -> i64 {
        self.0.get(&(i, name.to_string())).copied().unwrap_or(0)
    }

    pub fn set(&mut self, i: usize, name: &str, value: i64) {
        self.0.insert((i, name.to_string()), value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = include_str!("../../testdata/duel-routes/attr_rules.txt");

    #[test]
    fn the_committed_rules_parse_and_set_the_scalars() {
        let mut rules = AttrRules::default();
        let named = rules.set_from_text(RULES).expect("the duel-routes rules parse");
        assert_eq!(rules.waypoint_reach_milli, 3000);
        assert_eq!(rules.aggro_hold_s, 3);
        assert!(rules.channel_damage_interrupt);
        assert!(!rules.aggro_priority);
        assert_eq!(named.get("move_speed_max"), Some(&550));
    }

    #[test]
    fn a_rules_text_without_the_required_key_is_refused() {
        let mut rules = AttrRules::default();
        assert!(rules.set_from_text("aggro_hold_s=3").is_none());
    }

    #[test]
    fn an_attribute_definition_parses_its_pairs() {
        let d = AttrDef::parse("primary=1 str=20 agi=30 int=10 armor=2 damage=12").expect("parses");
        assert_eq!(d.primary, 1);
        assert_eq!(d.base, [20, 30, 10]);
        assert_eq!(d.armor, 2);
        assert!(AttrDef::parse("bogus=1").is_none());
    }
}
