use super::data::reader::EFFECT_STAT;
use super::data::types::{Ability, Effect, Item, Name, Prereq, Regen, Research, Unit, UnitExt, NO_INDEX};
use super::fixed;
use super::inventory::{self, INV_SLOTS, ITEM_COMPONENTS, ITEM_STAT_COUNT, STAT_DAMAGE, STAT_HEALTH, STAT_SLOT_0};
use super::refusal::Refusal;
use super::world::{EngineWorld, ABILITY_SLOTS, MAX_PLAYERS};

pub const MOD_EFFECTS: [&str; 7] = ["damage", "heal", "move", "spawn", "buff", "shield", "stat"];

pub const STAT_NAMES: [&str; 5] = ["damage", "armor", "health", "speed", "range"];

const MOD_TARGET_NONE: u8 = 0;
const MOD_TARGET_UNIT: u8 = 1;
const MOD_TARGET_POINT: u8 = 2;
const MOD_TARGET_UNIT_OR_POINT: u8 = 3;
const MAX_EFFECTS: usize = u8::MAX as usize;

pub struct AbilitySpec<'a> {
    pub name: &'a str,
    pub cooldown: i32,
    pub energy: i32,
    pub target: u8,
    pub filter: u16,
    pub effects: Vec<Effect>,
}

pub fn effect_kind(name: &str) -> Option<u16> {
    match name {
        "shield" => Some(10),
        "stat" => Some(EFFECT_STAT),
        _ => MOD_EFFECTS[..5].iter().position(|k| *k == name).map(|k| k as u16),
    }
}

pub fn stat_code(name: &str) -> Option<i32> {
    STAT_NAMES.iter().position(|k| *k == name).map(|k| k as i32)
}

#[derive(Clone)]
pub struct UnitSpec {
    pub name: String,
    pub model: String,
    pub health: i32,
    pub speed: i32,
    pub radius: i32,
    pub armor: i32,
    pub shield: i32,
    pub sight: i32,
    pub filter: u32,
    pub cost: i32,
    pub bounty: i32,
    pub weapon: Option<(i32, i32, i32)>,
    pub abilities: Vec<String>,
}

#[derive(Clone)]
pub struct ItemSpec {
    pub name: String,
    pub cost: i32,
    pub armor: i32,
    pub damage: i32,
    pub health: i32,
    pub ability: Option<String>,
}

#[derive(Clone)]
pub struct UpgradeSpec {
    pub name: String,
    pub building: String,
    pub time: i32,
    pub cost: i32,
    pub gas: i32,
    pub effect: Effect,
    pub filter: u32,
    pub requires: Vec<String>,
    pub unlocks: Vec<String>,
}

pub fn target_code(name: &str) -> Option<u8> {
    match name {
        "none" => Some(MOD_TARGET_NONE),
        "unit" => Some(MOD_TARGET_UNIT),
        "point" => Some(MOD_TARGET_POINT),
        "unit_or_point" => Some(MOD_TARGET_UNIT_OR_POINT),
        _ => None,
    }
}

fn valid_ability_name(s: &str) -> bool {
    s.as_bytes().first().is_some_and(|c| c.is_ascii_lowercase())
        && s.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

impl EngineWorld {
    pub fn define_ability(&mut self, spec: AbilitySpec) -> Result<usize, &'static str> {
        if !valid_ability_name(spec.name) {
            return Err("invalid_name");
        }
        if spec.effects.len() > MAX_EFFECTS {
            return Err("too_many_effects");
        }
        if spec.cooldown < 0 || spec.energy < 0 {
            return Err("negative_cost");
        }
        let existing = self.cat.abilities.iter().position(|a| self.cat.name(a.name) == spec.name);
        let name = match existing {
            Some(i) => self.cat.abilities[i].name,
            None => self.intern(spec.name),
        };
        let effect_first = self.cat.effects.len() as u32;
        self.cat.effects.extend_from_slice(&spec.effects);
        let ability = Ability { name, flags: 0, cooldown: spec.cooldown, energy: spec.energy, target: spec.target, effect_count: spec.effects.len() as u8, effect_first, projectile_speed: 0, initial_cooldown: 0, filter: spec.filter, skill: None };
        match existing {
            Some(i) => {
                self.cat.abilities[i] = ability;
                self.cat.ext[i] = Default::default();
                Ok(i)
            }
            None => {
                self.cat.abilities.push(ability);
                self.cat.ext.push(Default::default());
                Ok(self.cat.abilities.len() - 1)
            }
        }
    }

    fn intern(&mut self, text: &str) -> Name {
        let offset = self.cat.strs.len() as u32;
        self.cat.strs.extend_from_slice(text.as_bytes());
        Name { offset, len: text.len() as u16 }
    }

    pub fn define_unit(&mut self, spec: &UnitSpec) -> Result<usize, &'static str> {
        if !valid_ability_name(&spec.name) {
            return Err("invalid_name");
        }
        if spec.health <= 0 || spec.speed < 0 || spec.radius < 0 || spec.armor < 0 || spec.shield < 0 || spec.sight < 0 || spec.cost < 0 || spec.bounty < 0 {
            return Err("negative_stat");
        }
        if spec.abilities.len() > ABILITY_SLOTS {
            return Err("too_many_abilities");
        }
        let mut abilities = Vec::new();
        for name in &spec.abilities {
            let at = self.cat.abilities.iter().position(|a| self.cat.name(a.name) == name.as_str()).ok_or("unknown_ability")?;
            abilities.push(at as u16);
        }
        let existing = self.cat.unit_index(&spec.name);
        let name = match existing {
            Some(i) => self.cat.units[i].name,
            None => self.intern(&spec.name),
        };
        let model = self.intern(&spec.model);
        let abil_first = self.cat.uabl.len() as u32;
        let abil_count = abilities.len() as u16;
        self.cat.uabl.extend(abilities);
        let (weapon_damage, weapon_range, weapon_period) = spec.weapon.unwrap_or((0, 0, 0));
        let unit = Unit { name, model, flags: u16::from(spec.weapon.is_some()), health: spec.health, speed: spec.speed, radius: spec.radius, resource_a: spec.cost, abil_first, abil_count, filter: spec.filter, shield: spec.shield, armor: spec.armor, weapon_damage, weapon_range, weapon_period, sight: spec.sight, product: NO_INDEX, ..Unit::default() };
        let ext = UnitExt { bounty: spec.bounty, ..UnitExt::default() };
        match existing {
            Some(i) => {
                self.cat.units[i] = unit;
                self.cat.unit_ext[i] = ext;
                Ok(i)
            }
            None => {
                self.cat.units.push(unit);
                self.cat.unit_ext.push(ext);
                self.cat.regen.push(Regen::default());
                Ok(self.cat.units.len() - 1)
            }
        }
    }

    pub fn define_item(&mut self, spec: &ItemSpec) -> Result<usize, &'static str> {
        if !valid_ability_name(&spec.name) {
            return Err("invalid_name");
        }
        if spec.cost < 0 {
            return Err("negative_cost");
        }
        let ability = match spec.ability.as_deref() {
            None => NO_INDEX,
            Some(a) => self.cat.abilities.iter().position(|x| self.cat.name(x.name) == a).ok_or("unknown_ability")? as u16,
        };
        let existing = self.cat.items.iter().position(|i| self.cat.name(i.name) == spec.name.as_str());
        let name = match existing {
            Some(i) => self.cat.items[i].name,
            None => self.intern(&spec.name),
        };
        let mut stats = [0; ITEM_STAT_COUNT];
        stats[STAT_SLOT_0] = spec.armor;
        stats[STAT_DAMAGE] = spec.damage;
        stats[STAT_HEALTH] = spec.health;
        let item = Item { name, cost: spec.cost, stats, ability, aura: NO_INDEX, tags: u8::MAX, components: [NO_INDEX; ITEM_COMPONENTS], ..Item::default() };
        match existing {
            Some(i) => {
                self.cat.items[i] = item;
                Ok(i)
            }
            None => {
                self.cat.items.push(item);
                Ok(self.cat.items.len() - 1)
            }
        }
    }

    pub fn define_upgrade(&mut self, spec: &UpgradeSpec) -> Result<usize, &'static str> {
        if !valid_ability_name(&spec.name) {
            return Err("invalid_name");
        }
        if spec.time < 0 || spec.cost < 0 || spec.gas < 0 {
            return Err("negative_cost");
        }
        let building = self.cat.unit_index(&spec.building).ok_or("unknown_unit")? as u16;
        let mut requires = Vec::new();
        for r in &spec.requires {
            requires.push(self.research_index(r).ok_or("unknown_upgrade")?);
        }
        let mut unlocks = Vec::new();
        for u in &spec.unlocks {
            unlocks.push(self.cat.unit_index(u).ok_or("unknown_unit")?);
        }
        let existing = self.research_index(&spec.name);
        let name = match existing {
            Some(r) => self.cat.research[r].name,
            None => self.intern(&spec.name),
        };
        let effect = self.cat.effects.len() as u32;
        self.cat.effects.push(spec.effect);
        let rec = Research { name, building, time: spec.time, resource_a: spec.cost, gas: spec.gas, effect, applies_mask: spec.filter, to_new: true };
        let r = match existing {
            Some(r) => {
                self.cat.research[r] = rec;
                r
            }
            None => {
                let old = self.cat.research.len();
                self.cat.research.push(rec);
                let mut grown = vec![0u8; (old + 1) * MAX_PLAYERS];
                for p in 0..MAX_PLAYERS {
                    grown[p * (old + 1)..p * (old + 1) + old].copy_from_slice(&self.researched[p * old..(p + 1) * old]);
                }
                self.researched = grown;
                old
            }
        };
        for q in requires {
            self.cat.prereqs.push(Prereq { target_kind: 1, requirement_kind: 1, target: r as u16, requirement: q as u16 });
        }
        for u in unlocks {
            self.cat.prereqs.push(Prereq { target_kind: 0, requirement_kind: 1, target: u as u16, requirement: r as u16 });
        }
        Ok(r)
    }

    pub fn research_index(&self, name: &str) -> Option<usize> {
        self.cat.research.iter().position(|r| self.cat.name(r.name) == name)
    }

    pub fn research_bit(&self, player: u8, r: usize) -> bool {
        let rc = self.cat.research.len();
        r < rc && (player as usize) < MAX_PLAYERS && self.researched[player as usize * rc + r] != 0
    }

    pub fn set_research_bit(&mut self, player: u8, r: usize, on: bool) -> bool {
        let rc = self.cat.research.len();
        if r >= rc || (player as usize) >= MAX_PLAYERS {
            return false;
        }
        self.researched[player as usize * rc + r] = u8::from(on);
        true
    }

    pub fn apply_research(&mut self, r: usize, i: usize) -> bool {
        if r >= self.cat.research.len() || i >= self.n || self.alive[i] == 0 {
            return false;
        }
        let rec = self.cat.research[r];
        if !self.meets_filter(i, rec.applies_mask) {
            return false;
        }
        let Some(eff) = self.cat.effects.get(rec.effect as usize).copied() else {
            return false;
        };
        self.apply_effect(i, 0, eff, self.pos_x[i], self.pos_y[i], i as i32, true);
        true
    }

    pub(crate) fn stat_bonus(&mut self, caster: usize, target: i32, stat: i32, amount: i32) {
        let r = if target >= 0 && (target as usize) < self.n { target as usize } else { caster };
        if r >= self.n || self.alive[r] == 0 {
            self.refuse(Refusal::NoTarget);
            return;
        }
        match stat {
            0 => self.damage[r] = self.damage[r].saturating_add(fixed::from_int(amount)),
            1 => self.armor[r] = self.armor[r].saturating_add(fixed::from_int(amount)),
            2 => {
                let by = fixed::from_int(amount);
                self.hp_max[r] = self.hp_max[r].saturating_add(by);
                self.hp[r] = self.hp[r].saturating_add(by).clamp(1, self.hp_max[r].max(1));
            }
            3 => self.speed[r] = self.speed[r].saturating_add(fixed::from_milli(amount)),
            4 => {
                self.range_q[r] = self.range_q[r].saturating_add(fixed::from_milli(amount));
                self.range_sq[r] = fixed::mul(self.range_q[r], self.range_q[r]);
            }
            _ => self.refuse(Refusal::EffectUnsupported),
        }
        inventory::touch(self, r);
    }

    pub fn killer_of(&self, i: usize) -> Option<usize> {
        self.killer.get(i).and_then(|&k| usize::try_from(k).ok())
    }

    pub fn ability_in_slot(&self, i: usize, slot: usize) -> Option<usize> {
        if i >= self.cap || slot >= ABILITY_SLOTS {
            return None;
        }
        usize::try_from(self.abil_idx[i * ABILITY_SLOTS + slot]).ok()
    }

    pub fn set_item_cooldown(&mut self, i: usize, slot: usize, ticks: i32) {
        if i < self.cap && slot < INV_SLOTS {
            self.item_cd[i * INV_SLOTS + slot] = ticks.max(0);
        }
    }

    pub fn item_cooldown(&self, i: usize, slot: usize) -> i32 {
        if i >= self.cap || slot >= INV_SLOTS {
            return 0;
        }
        self.item_cd[i * INV_SLOTS + slot]
    }

    pub fn give_ability(&mut self, unit: usize, slot: usize, name: &str) -> bool {
        if unit >= self.n || self.alive[unit] == 0 || slot >= ABILITY_SLOTS {
            return false;
        }
        let Some(ai) = self.cat.abilities.iter().position(|a| self.cat.name(a.name) == name) else { return false };
        let at = unit * ABILITY_SLOTS + slot;
        self.abil_idx[at] = ai as i32;
        self.abil_cd[at] = 0;
        self.abil_rank[at] = 0;
        self.abil_on = true;
        true
    }

    pub fn add_unit_gold(&mut self, unit: usize, amount: i32) -> bool {
        if !self.is_attributed(unit) {
            return false;
        }
        self.attributed.gold[unit] = self.attributed.gold[unit].saturating_add(amount).max(0);
        true
    }

    pub fn declare_victory(&mut self, player: u8) {
        if self.winner < 0 && (player as usize) < MAX_PLAYERS {
            self.winner = self.team[player as usize] as i32;
        }
    }

    pub fn declare_defeat(&mut self, _player: u8) {}
}
