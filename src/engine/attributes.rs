use std::collections::BTreeMap;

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
