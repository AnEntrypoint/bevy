use std::collections::BTreeMap;

use super::data::reader::Catalog;
use super::fixed;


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

#[derive(Clone, Debug, Default)]
pub struct AttributedState {
    pub rules: AttrRules,
    pub named: BTreeMap<String, i32>,
    pub defs: Vec<Option<AttrDef>>,
    pub is_attributed: Vec<u8>,
    pub home_x: Vec<i32>,
    pub home_y: Vec<i32>,
    pub waiting: Vec<u8>,
    pub respawn_at: Vec<u32>,
    pub gold: Vec<i32>,
    pub mana_max: Vec<i32>,
}

impl AttributedState {
    pub fn new(cap: usize) -> Self {
        AttributedState {
            rules: AttrRules::default(),
            named: BTreeMap::new(),
            defs: Vec::new(),
            is_attributed: vec![0; cap],
            home_x: vec![0; cap],
            home_y: vec![0; cap],
            waiting: vec![0; cap],
            respawn_at: vec![0; cap],
            gold: vec![0; cap],
            mana_max: vec![0; cap],
        }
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

    pub fn kind_def(&self, kind: i32) -> Option<AttrDef> {
        usize::try_from(kind).ok().and_then(|k| self.defs.get(k).copied().flatten())
    }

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
}

pub const COUNTER_NONE: i64 = 0;

impl super::world::EngineWorld {
    pub fn is_attributed(&self, i: usize) -> bool {
        self.attributed.is_attributed.get(i).is_some_and(|&h| h != 0)
    }

    pub fn unit_max_mana(&self, i: usize) -> i32 {
        if !self.is_attributed(i) {
            return 0;
        }
        let base = self.attributed.kind_def(self.type_of[i]).map_or(0, |d| d.mana);
        base + super::status::stat(self, i, super::spell::S_SLOT_15)
    }

    pub fn unit_mana_regen_x100(&self, i: usize) -> i32 {
        if !self.is_attributed(i) {
            return 0;
        }
        self.attributed.kind_def(self.type_of[i]).map_or(0, |d| d.mana_regen) + super::status::stat(self, i, super::spell::S_SLOT_13)
    }

    pub fn attribute_unit(&mut self, i: usize, x: i32, y: i32) {
        let a = &mut self.attributed;
        a.is_attributed[i] = 1;
        a.home_x[i] = x;
        a.home_y[i] = y;
        a.waiting[i] = 0;
        a.respawn_at[i] = 0;
        a.gold[i] = 0;
        a.mana_max[i] = 0;
        self.energy[i] = 0;
        self.apply_attr_stats(i);
        self.hp[i] = self.hp_max[i];
    }

    pub fn hold_dead(&mut self, j: usize) {
        if !self.is_attributed(j) {
            return;
        }
        self.attributed.waiting[j] = 1;
        self.attributed.respawn_at[j] = u32::MAX;
    }

    pub fn apply_attr_stats(&mut self, i: usize) {
        if !self.is_attributed(i) || self.alive[i] == 0 || self.type_of[i] < 0 {
            return;
        }
        let Some(def) = self.cat.units.get(self.type_of[i] as usize).copied() else { return };
        let hd = self.attributed.kind_def(self.type_of[i]);
        let q16 = |x100: i64| (x100 * i64::from(fixed::ONE) / 100) as i32;
        let old_max = self.hp_max[i];
        let new_max = fixed::from_int(def.health + super::status::stat(self, i, super::spell::S_HEALTH));
        self.hp_max[i] = new_max;
        self.hp[i] = (self.hp[i] + (new_max - old_max)).clamp(0, new_max);
        let armor_x100 = hd.map_or(i64::from(def.armor) * 100, |d| i64::from(d.armor));
        self.armor[i] = q16(armor_x100);
        if def.has_weapon() {
            let base = hd.map_or(0, |d| i64::from(d.damage));
            let base = if base > 0 { base } else { i64::from(def.weapon_damage) * 100 };
            self.damage[i] = q16(base);
            if let Some(d) = hd.filter(|d| d.bat > 0) {
                let den = 10_000i64;
                let ticks = (2 * 16 * i64::from(d.bat) * 100 + den) / (2 * den);
                self.period[i] = ticks.max(1) as i32;
            }
        }
        let mana_max = self.unit_max_mana(i);
        let old_mana = self.attributed.mana_max[i];
        self.attributed.mana_max[i] = mana_max;
        self.energy[i] = (self.energy[i] + (mana_max - old_mana)).clamp(0, mana_max);
    }

    pub fn regen_mana(&mut self, i: usize) {
        let max = self.attributed.mana_max[i];
        let rate = i64::from(self.unit_mana_regen_x100(i));
        if rate <= 0 || self.energy[i] >= max {
            return;
        }
        let per = 100 * 16i64;
        let t = i64::from(self.ticks);
        let gain = ((t + 1) * rate / per - t * rate / per) as i32;
        if gain > 0 {
            self.energy[i] = (self.energy[i] + gain).min(max);
        }
    }

    pub fn set_mana_within(&mut self, i: usize, mana: i32) -> bool {
        if i >= self.n || self.alive[i] == 0 {
            return false;
        }
        let cap = if self.is_attributed(i) { self.attributed.mana_max[i] } else { i32::MAX };
        self.energy[i] = mana.clamp(0, cap);
        crate::inventory::touch(self, i);
        true
    }

    pub fn set_respawn(&mut self, i: usize, delay_s: Option<u32>) -> Result<(), &'static str> {
        if !self.is_attributed(i) || self.alive[i] != 0 || self.attributed.waiting[i] != 1 {
            return Err("not a dead attributed unit");
        }
        self.attributed.respawn_at[i] = match delay_s {
            Some(s) => self.ticks.wrapping_add(s.saturating_mul(16)),
            None => u32::MAX,
        };
        Ok(())
    }

    pub fn due_respawns(&self) -> Vec<(usize, i32, i32)> {
        (0..self.n)
            .filter(|&i| self.attributed.waiting[i] != 0 && self.ticks >= self.attributed.respawn_at[i])
            .map(|i| (i, self.attributed.home_x[i], self.attributed.home_y[i]))
            .collect()
    }

    pub fn finish_revive(&mut self, i: usize) {
        self.attributed.mana_max[i] = 0;
        self.apply_attr_stats(i);
        self.hp[i] = self.hp_max[i];
        self.attributed.waiting[i] = 0;
    }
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

    const RULES: &str = include_str!("../../../testdata/duel-routes/attr_rules.txt");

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
