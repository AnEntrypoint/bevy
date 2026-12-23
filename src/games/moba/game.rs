use jayzee_engine::attributes::{assist_radius_milli, deny_xp_pct, xp_bounty};
use jayzee_engine::combat::strike::{dist2, is_structure};
use jayzee_engine::combat::targeting::{can_target, hostile};
use jayzee_engine::data::types::{Item, Unit, NO_INDEX};
use jayzee_engine::diplomacy::CONTROLLER_COMPUTER;
use jayzee_engine::facing::{angle_of, FULL_TURN};
use jayzee_engine::inventory::{self, INV_SLOTS, STASH_SLOTS};
use jayzee_engine::native_hooks::{sight_of, visible_to};
use jayzee_engine::replay_commands::Command;
use jayzee_engine::spell::{spell_type_valid, SPELL_KIND_MASK, STAT_COUNT, S_ARMOR, S_ARMOR_X100, TMOD_SLOTS};
use jayzee_engine::status::{self, SLOW, SLOW_NONE, STATUS_NAMES};
use jayzee_engine::world::{EngineWorld, ABILITY_SLOTS, BUFF_SLOTS};
use jayzee_engine::{acquire, aggro, chase, combat, fixed, movement, orders, spawn_groups, timed_life};

pub use jayzee_engine::seam::{Fx, OutEvent as Out};

use super::rules::MobaRules;
use super::seat_colours;

pub const TICKS: i64 = 16;
pub const WHOLE: i64 = 65_536;
pub const NEUTRAL: u8 = 255;
pub const PLAYERS: u8 = 16;

const ANCIENT_BIT: i64 = 2048;
const MAX_DAMAGE: i64 = 32_767;
const MAX_RAISED_HP: i64 = 30_000;
const MAX_UNIT_SCALE: i64 = 1000;
const PACK_TIMED_STAT_KEY: i32 = -1;
const RANDOM_BITS: u32 = 53;
const PERCENT: i64 = 100;
const BOONS: [&str; 5] = ["invisibility", "spell_immunity", "invulnerable", "physical_immunity", "death_prevention"];
const DEGREES: i64 = 360;

pub struct Game<'a> {
    pub w: &'a mut EngineWorld,
    pub r: &'a mut MobaRules,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Death {
    pub victim: usize,
    pub victim_player: u8,
    pub killer: Option<usize>,
    pub killer_player: Option<u8>,
    pub bounty: i64,
    pub killer_attributed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemTarget {
    Unit(usize),
    Prop(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CastRequest {
    pub unit: usize,
    pub slot: usize,
    pub ability: String,
    pub index: usize,
    pub target: Option<usize>,
    pub x: i64,
    pub y: i64,
    pub item: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkillInfo {
    pub rank: i64,
    pub max: i64,
    pub gate: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbilityRow {
    pub slot: usize,
    pub index: usize,
    pub name: String,
    pub cooldown: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemRow {
    pub slot: usize,
    pub name: String,
    pub count: i64,
    pub owner: Option<u8>,
    pub index: usize,
    pub cooldown: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemInfo {
    pub index: usize,
    pub name: String,
    pub cost: i64,
    pub flags: i64,
    pub stock_max: i64,
    pub components: Vec<String>,
    pub recipe: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroundRow {
    pub id: u32,
    pub name: String,
    pub count: i64,
    pub x: i64,
    pub y: i64,
    pub owner: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Weapon {
    pub damage: i64,
    pub range: i64,
    pub period: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strike {
    pub target: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrderRow {
    pub kind: u8,
    pub x: i64,
    pub y: i64,
    pub target: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChaseRow {
    pub target: i64,
    pub kind: i64,
    pub x: i64,
    pub y: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PropRow {
    pub id: u32,
    pub x: i64,
    pub y: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeRow {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub alive: bool,
    pub until: i64,
    pub blocker: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AbilityInfo {
    pub name: String,
    pub cooldown: i64,
    pub energy: i64,
    pub target: i64,
    pub filter: i64,
    pub flags: i64,
    pub range: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitInfo {
    pub name: String,
    pub model: String,
    pub health: i64,
    pub speed: i64,
    pub armor: i64,
    pub sight: i64,
    pub bounty: i64,
    pub melee: bool,
    pub filter: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockRow {
    pub target: usize,
    pub caster: usize,
    pub ability: String,
}

pub fn milli(v: i64) -> i64 {
    (v * WHOLE).div_euclid(1000)
}

pub fn isqrt(v: i64) -> i64 {
    movement::isqrt(v)
}

pub fn direction(x0: i64, y0: i64, x1: i64, y1: i64) -> (f64, f64) {
    let (dx, dy) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let length = (dx * dx + dy * dy).sqrt();
    if length > 0.0 { (dx / length, dy / length) } else { (1.0, 0.0) }
}

pub fn ticks_of(seconds: f64) -> u32 {
    (seconds.max(0.0) * TICKS as f64).round().min(f64::from(u32::MAX)) as u32
}

fn fit(v: i64) -> Option<i32> {
    i32::try_from(v).ok()
}

fn point(x: i64, y: i64) -> Option<(i32, i32)> {
    Some((fit(x)?, fit(y)?))
}

fn status_index(name: &str) -> Option<usize> {
    STATUS_NAMES.iter().position(|&known| known == name)
}

fn target_id(target: Option<usize>) -> Option<i32> {
    match target {
        None => Some(-1),
        Some(unit) => i32::try_from(unit).ok(),
    }
}

fn heading_of(degrees: i64) -> Option<i32> {
    i32::try_from(degrees.rem_euclid(DEGREES) * i64::from(FULL_TURN) / DEGREES).ok()
}

impl Game<'_> {
    fn known(&self, unit: usize) -> bool {
        unit < self.w.n
    }

    fn value_of(&self, list: &[i32], unit: usize) -> i64 {
        if self.known(unit) { list.get(unit).copied().map_or(0, i64::from) } else { 0 }
    }

    fn tally_of(&self, list: &[u32], unit: usize) -> i64 {
        if self.known(unit) { list.get(unit).copied().map_or(0, i64::from) } else { 0 }
    }

    fn kind_index(&self, unit: usize) -> Option<usize> {
        if !self.known(unit) {
            return None;
        }
        usize::try_from(*self.w.type_of.get(unit)?).ok().filter(|&kind| kind < self.w.cat.units.len())
    }

    fn unit_def(&self, unit: usize) -> Option<&Unit> {
        self.w.cat.units.get(self.kind_index(unit)?)
    }

    fn item_def(&self, kind: u32) -> Option<(usize, &Item)> {
        let index = (kind as usize).checked_sub(1)?;
        Some((index, self.w.cat.items.get(index)?))
    }

    fn unit_target(&self, target: i32) -> Option<usize> {
        usize::try_from(target).ok()
    }

    fn note(&mut self, cmd: &Command) {
        self.r.issued.push(cmd.encode());
    }

    fn emit(&mut self, cmd: Command) -> bool {
        self.note(&cmd);
        cmd.apply(self.w)
    }

    fn queue(&mut self, cmd: Command) {
        self.r.queued.push(cmd);
    }

    pub fn ticks(&self) -> i64 {
        i64::from(self.w.ticks)
    }

    pub fn time(&self) -> f64 {
        f64::from(self.w.ticks) / TICKS as f64
    }

    pub fn unit_count(&self) -> usize {
        self.w.n
    }

    pub fn units_made(&self) -> usize {
        self.w.units_made()
    }

    pub fn alive(&self, unit: usize) -> bool {
        self.known(unit) && self.w.alive[unit] != 0
    }

    pub fn position(&self, unit: usize) -> (i64, i64) {
        (self.value_of(&self.w.pos_x, unit), self.value_of(&self.w.pos_y, unit))
    }

    pub fn hp(&self, unit: usize) -> i64 {
        self.value_of(&self.w.hp, unit)
    }

    pub fn max_hp(&self, unit: usize) -> i64 {
        self.value_of(&self.w.hp_max, unit)
    }

    pub fn owner(&self, unit: usize) -> u8 {
        if self.known(unit) { self.w.player[unit] } else { NEUTRAL }
    }

    pub fn unit_kind(&self, unit: usize) -> String {
        self.kind_index(unit).map_or_else(String::new, |kind| self.kind_name(kind))
    }

    pub fn kind_name(&self, kind: usize) -> String {
        self.w.cat.units.get(kind).map_or_else(String::new, |def| self.w.cat.name(def.name).to_owned())
    }

    pub fn unit_index(&self, name: &str) -> Option<usize> {
        self.w.cat.unit_index(name)
    }

    pub fn units(&self, player: Option<u8>) -> Vec<usize> {
        (0..self.w.n).filter(|&u| self.w.alive[u] != 0 && player.is_none_or(|p| self.w.player[u] == p)).collect()
    }

    pub fn units_near(&self, x: i64, y: i64, radius: i64) -> Vec<usize> {
        let (Some((x, y)), Some(radius)) = (point(x, y), fit(radius)) else { return Vec::new() };
        let reach = i64::from(radius) * i64::from(radius);
        (0..self.w.n).filter(|&u| self.w.alive[u] != 0 && dist2(self.w.pos_x[u], self.w.pos_y[u], x, y) <= reach).collect()
    }

    pub fn within(&self, unit: usize, x: i64, y: i64, reach_milli: i64) -> bool {
        let (Some((x, y)), Some(reach)) = (point(x, y), fit(reach_milli)) else { return false };
        self.known(unit) && orders::queue::within_reach(self.w, unit, x, y, reach)
    }

    pub fn hostile(&self, a: u8, b: u8) -> bool {
        hostile(self.w, a, b)
    }

    pub fn team(&self, player: u8) -> i64 {
        self.w.team_of(player).map_or(-1, i64::from)
    }

    pub fn is_structure(&self, unit: usize) -> bool {
        self.known(unit) && is_structure(self.w, unit)
    }

    pub fn is_ancient(&self, unit: usize) -> bool {
        self.filter_bits(unit) & ANCIENT_BIT != 0
    }

    pub fn is_attributed(&self, unit: usize) -> bool {
        self.w.is_attributed(unit)
    }

    pub fn is_hero(&self, unit: usize) -> bool {
        self.w.is_attributed(unit)
    }

    pub fn is_summoned(&self, unit: usize) -> bool {
        timed_life::is_summoned(self.w, unit)
    }

    pub fn is_illusion(&self, unit: usize) -> bool {
        self.known(unit) && status::is_illusion(self.w, unit)
    }

    pub fn is_night(&self) -> bool {
        self.w.night
    }

    pub fn is_spawn_group_unit(&self, unit: usize) -> bool {
        self.known(unit) && spawn_groups::is_spawn_group_unit(self.w, unit)
    }

    pub fn filter_bits(&self, unit: usize) -> i64 {
        if self.known(unit) { i64::from(self.w.filter_bits(unit)) } else { 0 }
    }

    pub fn meets_filter(&self, unit: usize, filter: i64) -> bool {
        self.known(unit) && u32::try_from(filter).is_ok_and(|filter| self.w.meets_filter(unit, filter))
    }

    pub fn counter(&self, unit: usize, name: &str) -> i64 {
        if self.known(unit) { self.w.counter(unit, name) } else { 0 }
    }

    pub fn status_left(&self, unit: usize, status: &str) -> i64 {
        match status_index(status) {
            Some(kind) if self.known(unit) => i64::from(status::status_left(self.w, unit, kind)),
            _ => 0,
        }
    }

    pub fn skill_rank(&self, unit: usize, slot: usize) -> i64 {
        if self.known(unit) && slot < ABILITY_SLOTS { i64::from(self.w.ability_rank(unit, slot)) } else { 0 }
    }

    pub fn skill_gate(&self, unit: usize, slot: usize) -> Option<i64> {
        if !self.known(unit) || slot >= ABILITY_SLOTS {
            return None;
        }
        self.w.next_rank_gate(unit, slot).map(i64::from)
    }

    pub fn skill_info(&self, unit: usize, slot: usize) -> Option<SkillInfo> {
        if !self.known(unit) || slot >= ABILITY_SLOTS {
            return None;
        }
        let tree = self.w.rank_tree(unit, slot)?;
        Some(SkillInfo { rank: self.skill_rank(unit, slot), max: i64::from(tree.max_rank), gate: self.skill_gate(unit, slot) })
    }

    pub fn unit_abilities(&self, unit: usize) -> Vec<AbilityRow> {
        if !self.known(unit) {
            return Vec::new();
        }
        let row = |slot: usize| {
            let index = self.w.ability_in_slot(unit, slot)?;
            let def = self.w.cat.abilities.get(index)?;
            Some(AbilityRow { slot, index, name: self.w.cat.name(def.name).to_owned(), cooldown: self.unit_cooldown(unit, slot) })
        };
        (0..ABILITY_SLOTS).filter_map(row).collect()
    }

    pub fn slot_of(&self, unit: usize, ability: &str) -> Option<usize> {
        if self.known(unit) { self.w.ability_slot(unit, ability) } else { None }
    }

    pub fn rank_of(&self, unit: usize, ability: &str) -> i64 {
        self.slot_of(unit, ability).map_or(0, |slot| self.skill_rank(unit, slot))
    }

    pub fn unit_items(&self, unit: usize) -> Vec<ItemRow> {
        if !self.known(unit) {
            return Vec::new();
        }
        let row = |slot: usize| {
            let (kind, count) = inventory::inventory_slot(self.w, unit, slot);
            let (index, def) = self.item_def(kind)?;
            Some(ItemRow {
                slot,
                name: self.w.cat.name(def.name).to_owned(),
                count: i64::from(count),
                owner: inventory::item_owner(self.w, unit, slot).and_then(|p| u8::try_from(p).ok()),
                index,
                cooldown: i64::from(self.w.item_cooldown(unit, slot)),
            })
        };
        (0..INV_SLOTS).filter_map(row).collect()
    }

    pub fn unit_stash(&self, unit: usize) -> Vec<ItemRow> {
        if !self.known(unit) {
            return Vec::new();
        }
        let row = |slot: usize| {
            let (kind, count) = inventory::stash_slot(self.w, unit, slot);
            let (index, def) = self.item_def(kind)?;
            Some(ItemRow { slot, name: self.w.cat.name(def.name).to_owned(), count: i64::from(count), owner: None, index, cooldown: 0 })
        };
        (0..STASH_SLOTS).filter_map(row).collect()
    }

    pub fn item_info(&self, name: &str) -> Option<ItemInfo> {
        let index = self.w.cat.item_index(name)?;
        let def = self.w.cat.items.get(index)?;
        let named = |part: u16| self.w.cat.items.get(usize::from(part)).map(|item| self.w.cat.name(item.name).to_owned());
        Some(ItemInfo {
            index,
            name: name.to_owned(),
            cost: i64::from(def.cost),
            flags: i64::from(def.flags),
            stock_max: i64::from(def.stock_max),
            components: def.components.iter().filter(|&&part| part != NO_INDEX).filter_map(|&part| named(part)).collect(),
            recipe: name.starts_with("item_recipe"),
        })
    }

    pub fn unit_item_gen(&self, unit: usize) -> i64 {
        if self.known(unit) { i64::from(inventory::item_generation(self.w, unit)) } else { 0 }
    }

    pub fn item_gen_total(&self) -> i64 {
        i64::from(self.w.item_generation_total)
    }

    pub fn item_lock_left(&self, unit: usize, slot: usize) -> i64 {
        if self.known(unit) { i64::from(inventory::item_lock_left(self.w, unit, slot)) } else { 0 }
    }

    pub fn item_bonus(&self, unit: usize, stat: &str) -> i64 {
        if self.known(unit) { i64::from(inventory::item_bonus(self.w, unit, stat)) } else { 0 }
    }

    pub fn ground_items(&self) -> Vec<GroundRow> {
        let row = |drop: &jayzee_engine::ground::GroundItem| {
            let (_, def) = self.item_def(drop.kind)?;
            Some(GroundRow {
                id: drop.id,
                name: self.w.cat.name(def.name).to_owned(),
                count: i64::from(drop.count),
                x: i64::from(drop.x),
                y: i64::from(drop.y),
                owner: drop.owner.checked_sub(1),
            })
        };
        self.w.ground.items.iter().filter_map(row).collect()
    }

    pub fn mana(&self, unit: usize) -> i64 {
        self.value_of(&self.w.energy, unit)
    }

    pub fn max_mana(&self, unit: usize) -> i64 {
        if self.known(unit) { i64::from(self.w.unit_max_mana(unit)) } else { 0 }
    }

    pub fn magic_base(&self, unit: usize) -> i64 {
        self.attr_field(unit, "mr").unwrap_or(0)
    }

    pub fn armour_of(&self, unit: usize) -> i64 {
        if !self.known(unit) {
            return 0;
        }
        let whole = fixed::from_int(status::stat(self.w, unit, S_ARMOR));
        let hundredths = status::stat(self.w, unit, S_ARMOR_X100).wrapping_mul(fixed::ONE) / PERCENT as i32;
        i64::from(self.w.armor[unit].wrapping_add(whole).wrapping_add(hundredths))
    }

    pub fn response_of(&self, unit: usize) -> i64 {
        if self.known(unit) { i64::from(self.w.response[unit]) } else { 0 }
    }

    pub fn shield_of(&self, unit: usize) -> i64 {
        self.value_of(&self.w.shield, unit)
    }

    pub fn stat_value(&self, unit: usize, code: usize) -> i64 {
        if self.known(unit) && code < STAT_COUNT { i64::from(status::stat(self.w, unit, code)) } else { 0 }
    }

    pub fn attr_field(&self, unit: usize, name: &str) -> Option<i64> {
        if self.known(unit) { self.w.attr_field(unit, name).map(i64::from) } else { None }
    }

    pub fn xp(&self, unit: usize) -> i64 {
        i64::from(self.w.xp(unit))
    }

    pub fn xp_curve(&self) -> Vec<i64> {
        self.w.xp_curve().iter().map(|&at| i64::from(at)).collect()
    }

    pub fn level_of(&self, unit: usize) -> i64 {
        let xp = self.w.xp(unit);
        self.w.xp_curve().iter().take_while(|&&at| at <= xp).count() as i64
    }

    pub fn character_level(&self, unit: usize) -> i64 {
        self.level_of(unit) + 1
    }

    pub fn xp_bounty(&self, unit: usize) -> i64 {
        self.kind_index(unit).map_or(0, |kind| i64::from(xp_bounty(&self.w.cat, kind as u32)))
    }

    pub fn deny_xp_pct(&self, unit: usize) -> i64 {
        self.kind_index(unit).map_or(0, |kind| i64::from(deny_xp_pct(&self.w.cat, kind as u32)))
    }

    pub fn assist_radius_milli(&self, unit: usize) -> i64 {
        self.kind_index(unit).map_or(0, |kind| i64::from(assist_radius_milli(&self.w.cat, kind as u32)))
    }

    pub fn upgrade_bits(&self, unit: usize) -> i64 {
        self.value_of(&self.w.spell.upg, unit)
    }

    pub fn deaths_of(&self, unit: usize) -> i64 {
        self.tally_of(&self.w.unit_deaths, unit)
    }

    pub fn credits_of(&self, unit: usize) -> i64 {
        self.tally_of(&self.w.unit_credits, unit)
    }

    pub fn gold(&self, player: u8) -> i64 {
        if player < PLAYERS { i64::from(self.w.gold(player)) } else { 0 }
    }

    pub fn unit_gold(&self, unit: usize) -> i64 {
        if self.is_attributed(unit) { self.value_of(&self.w.attributed.gold, unit) } else { 0 }
    }

    pub fn weapon(&self, unit: usize) -> Option<Weapon> {
        self.known(unit).then(|| Weapon {
            damage: i64::from(self.w.damage[unit]),
            range: i64::from(self.w.range_q[unit]),
            period: i64::from(self.w.period[unit]),
        })
    }

    pub fn strike_of(&self, unit: usize) -> Strike {
        let target = if self.known(unit) { self.unit_target(self.w.strike_target[unit]) } else { None };
        Strike { target }
    }

    pub fn strike_reach(&self, unit: usize, range: i64) -> Vec<(usize, i64)> {
        if !self.known(unit) {
            return Vec::new();
        }
        let range = range.clamp(0, i64::from(i32::MAX));
        let reach = range * range;
        let (x, y) = (self.w.pos_x[unit], self.w.pos_y[unit]);
        (0..self.w.n)
            .map(|other| (other, dist2(self.w.pos_x[other], self.w.pos_y[other], x, y)))
            .filter(|&(other, far)| far <= reach && self.can_target(unit, other))
            .collect()
    }

    pub fn strikes_on_move(&self, unit: usize) -> bool {
        self.known(unit) && combat::issue::strikes_on_move(self.w, unit)
    }

    pub fn can_strike(&self, unit: usize, target: usize) -> bool {
        self.known(unit) && self.known(target) && self.w.can_strike(unit, target)
    }

    pub fn can_target(&self, unit: usize, target: usize) -> bool {
        if !self.known(unit) || !self.known(target) {
            return false;
        }
        let player = self.w.player[unit];
        let (visible, detected) = sight_of(self.w, player, target);
        can_target(self.w, unit, target, visible, detected)
    }

    pub fn strike_lands(&self, target: usize) -> bool {
        self.known(target) && self.w.strike_lands(target)
    }

    pub fn aggro_target(&self, unit: usize) -> Option<usize> {
        if self.known(unit) { self.unit_target(aggro::aggro_target(self.w, unit)) } else { None }
    }

    pub fn attack_order(&self, unit: usize) -> Option<usize> {
        if self.known(unit) { self.unit_target(self.w.attack_order[unit]) } else { None }
    }

    pub fn order_of(&self, unit: usize) -> OrderRow {
        if !self.known(unit) {
            return OrderRow { kind: 0, x: 0, y: 0, target: None };
        }
        OrderRow {
            kind: self.w.order_kind[unit],
            x: i64::from(self.w.tgt_x[unit]),
            y: i64::from(self.w.tgt_y[unit]),
            target: self.unit_target(self.w.follow_target[unit]),
        }
    }

    pub fn chase_get(&self, unit: usize) -> Option<ChaseRow> {
        if !self.known(unit) {
            return None;
        }
        let (target, kind, x, y) = chase::chase_get(self.w, unit);
        (target >= 0).then(|| ChaseRow { target: i64::from(target), kind: i64::from(kind), x: i64::from(x), y: i64::from(y) })
    }

    pub fn holds_fire(&self, unit: usize) -> bool {
        self.known(unit) && self.w.hold_fire[unit] != 0
    }

    pub fn acquire_of(&self, unit: usize) -> i64 {
        if self.known(unit) { i64::from(acquire::acquire_of(self.w, unit)) } else { 0 }
    }

    pub fn unit_speed(&self, unit: usize) -> i64 {
        self.value_of(&self.w.speed, unit)
    }

    pub fn type_speed(&self, unit: usize) -> i64 {
        self.unit_def(unit).map_or(0, |def| i64::from(def.speed))
    }

    pub fn unit_heading(&self, unit: usize) -> i64 {
        self.value_of(&self.w.heading, unit)
    }

    pub fn bearing(&self, dx: i64, dy: i64) -> Option<i64> {
        angle_of(dx, dy).map(i64::from)
    }

    pub fn unit_scale(&self, unit: usize) -> i64 {
        i64::from(self.w.unit_scale(unit))
    }

    pub fn unit_miss_chance(&self, unit: usize) -> i64 {
        self.kind_index(unit).and_then(|kind| self.w.cat.unit_ext.get(kind)).map_or(0, |ext| i64::from(ext.miss_chance))
    }

    pub fn unit_cooldown(&self, unit: usize, slot: usize) -> i64 {
        if !self.known(unit) || slot >= ABILITY_SLOTS {
            return -1;
        }
        i64::from(self.w.abil_cd[unit * ABILITY_SLOTS + slot])
    }

    pub fn channel_left(&self, unit: usize) -> i64 {
        self.value_of(&self.w.channel_left, unit)
    }

    pub fn cast_in_range(&self, unit: usize, ability_index: usize, x: i64, y: i64) -> bool {
        point(x, y).is_some_and(|(x, y)| self.w.cast_in_range(unit, ability_index, x, y))
    }

    pub fn cast_point(&self, unit: usize) -> (i64, i64) {
        let (_, x, y) = self.w.last_cast_of(unit);
        (i64::from(x), i64::from(y))
    }

    pub fn cast_target(&self, unit: usize) -> Option<usize> {
        self.unit_target(self.w.last_cast_of(unit).0)
    }

    pub fn visible_to(&self, caster: usize, target: usize) -> bool {
        self.known(caster) && self.known(target) && visible_to(self.w, self.w.player[caster], target)
    }

    pub fn walkable(&self, x: i64, y: i64) -> bool {
        point(x, y).is_some_and(|(x, y)| self.w.grid.walkable(x >> 16, y >> 16))
    }

    pub fn map_size(&self) -> (i64, i64) {
        (self.w.grid.w as i64 * WHOLE, self.w.grid.h as i64 * WHOLE)
    }

    pub fn seat_start(&self, player: u8) -> Option<(i64, i64)> {
        self.w.cat.starts.iter().find(|start| start.player == player).map(|start| (i64::from(start.x), i64::from(start.y)))
    }

    pub fn heavy_hit_age(&self, unit: usize) -> Option<i64> {
        self.w.heavy_hit_age(unit).map(i64::from)
    }

    pub fn recent_hitters(&self, unit: usize, window: i64) -> Vec<usize> {
        u32::try_from(window).map_or_else(|_| Vec::new(), |window| self.w.recent_hitters(unit, window))
    }

    pub fn taunter(&self, unit: usize) -> Option<usize> {
        if self.known(unit) { self.w.taunter_of(unit) } else { None }
    }

    pub fn class_override(&self, unit: usize) -> Option<i64> {
        if self.known(unit) { aggro::class_override_of(self.w, unit).map(i64::from) } else { None }
    }

    pub fn unit_buffs(&self, unit: usize) -> Vec<(i64, i64)> {
        if !self.known(unit) {
            return Vec::new();
        }
        (unit * BUFF_SLOTS..(unit + 1) * BUFF_SLOTS)
            .filter(|&at| self.w.buff_left[at] > 0)
            .map(|at| (i64::from(self.w.buff_kind[at]), i64::from(self.w.buff_left[at])))
            .collect()
    }

    pub fn is_buffed(&self, unit: usize) -> bool {
        let spell = &self.w.spell;
        self.known(unit)
            && ((unit * TMOD_SLOTS..(unit + 1) * TMOD_SLOTS).any(|at| spell.tmod_code[at] >= 0 && spell.tmod_amt[at] > 0)
                || BOONS.iter().any(|boon| self.status_left(unit, boon) > 0)
                || !self.unit_buffs(unit).is_empty())
    }

    fn prop_row(prop: &jayzee_engine::data::types::Prop) -> PropRow {
        PropRow { id: prop.id, x: i64::from(prop.x) * WHOLE / 1000, y: i64::from(prop.y) * WHOLE / 1000 }
    }

    pub fn props(&self, kind: &str) -> Vec<PropRow> {
        let named = |at: u16| self.w.cat.names.prop_kinds.get(usize::from(at)).is_some_and(|name| name == kind);
        self.w.props.iter().filter(|prop| named(prop.kind)).map(Self::prop_row).collect()
    }

    pub fn props_near(&self, unit: usize, reach_milli: i64) -> Vec<PropRow> {
        let Some(reach) = fit(reach_milli).filter(|_| self.known(unit)) else { return Vec::new() };
        let reach = i64::from(fixed::from_milli(reach));
        let (x, y) = (self.w.pos_x[unit], self.w.pos_y[unit]);
        let near = |prop: &&jayzee_engine::data::types::Prop| dist2(fixed::from_milli(prop.x), fixed::from_milli(prop.y), x, y) <= reach * reach;
        self.w.props.iter().filter(near).map(Self::prop_row).collect()
    }

    pub fn tree_info(&self, id: u32) -> Option<TreeRow> {
        self.w.obstacles().get(id as usize).map(|tree| TreeRow {
            x: i64::from(tree.x0),
            y: i64::from(tree.y0),
            w: i64::from(tree.w),
            h: i64::from(tree.h),
            alive: tree.alive,
            until: i64::from(tree.until),
            blocker: tree.temp,
        })
    }

    pub fn tree_count(&self) -> i64 {
        self.w.obstacles().len() as i64
    }

    pub fn trees_near(&self, x: i64, y: i64, radius: i64) -> Vec<u32> {
        match (point(x, y), fit(radius)) {
            (Some((x, y)), Some(radius)) => self.w.trees_near(x, y, radius),
            _ => Vec::new(),
        }
    }

    pub fn rule(&self, key: &str) -> i64 {
        self.w.attributed.rule(key).map_or(0, i64::from)
    }

    pub fn ability_info(&self, index: usize) -> Option<AbilityInfo> {
        let def = self.w.cat.abilities.get(index)?;
        let ext = self.w.ext_of(index);
        Some(AbilityInfo {
            name: self.w.cat.name(def.name).to_owned(),
            cooldown: i64::from(def.cooldown),
            energy: i64::from(def.energy),
            target: i64::from(def.target),
            filter: i64::from(def.filter),
            flags: i64::from(ext.flags),
            range: i64::from(ext.cast_range),
        })
    }

    pub fn ability_index(&self, name: &str) -> Option<usize> {
        self.w.ability_named(name)
    }

    fn info_of_kind(&self, kind: usize) -> Option<UnitInfo> {
        let def = self.w.cat.units.get(kind)?;
        let ext = self.w.cat.unit_ext.get(kind);
        Some(UnitInfo {
            name: self.w.cat.name(def.name).to_owned(),
            model: self.w.cat.name(def.model).to_owned(),
            health: i64::from(def.health),
            speed: i64::from(def.speed),
            armor: i64::from(def.armor),
            sight: i64::from(def.sight),
            bounty: ext.map_or(0, |ext| i64::from(ext.bounty)),
            melee: ext.is_some_and(|ext| ext.melee),
            filter: i64::from(def.filter),
        })
    }

    pub fn unit_info(&self, kind: &str) -> Option<UnitInfo> {
        self.info_of_kind(self.w.cat.unit_index(kind)?)
    }

    pub fn unit_kinds(&self) -> Vec<UnitInfo> {
        (0..self.w.cat.units.len()).filter_map(|kind| self.info_of_kind(kind)).collect()
    }

    pub fn winner(&self) -> Option<i64> {
        self.w.winner().map(i64::from)
    }

    pub fn is_computer(&self, player: u8) -> bool {
        player < PLAYERS && self.w.controller(player) == CONTROLLER_COMPUTER
    }

    pub fn player_name(&self, player: u8) -> String {
        seat_colours::name_of(player)
    }

    pub fn player_colour(&self, player: u8) -> String {
        seat_colours::colour_text(player)
    }

    pub fn setting(&self, player: u8, key: &str) -> i64 {
        self.r.settings.get(&player).and_then(|values| values.get(key)).copied().unwrap_or(0)
    }

    pub fn set_setting(&mut self, player: u8, key: &str, value: i64) {
        self.r.settings.entry(player).or_default().insert(key.to_owned(), value);
    }

    pub fn var(&self, name: &str) -> Option<i64> {
        self.r.vars.get(name).copied()
    }

    pub fn set_var(&mut self, name: &str, value: i64) {
        self.r.vars.insert(name.to_owned(), value);
    }

    pub fn set_counter(&mut self, unit: usize, name: &str, value: i64) {
        if self.known(unit) {
            self.emit(Command::SetCounter { unit, name: name.to_owned(), value });
        }
    }

    pub fn set_hp(&mut self, unit: usize, hp: i64) -> bool {
        fit(hp).is_some_and(|hp| self.w.set_hp_within(unit, hp))
    }

    pub fn set_mana(&mut self, unit: usize, mana: i64) -> bool {
        fit(mana).is_some_and(|mana| self.w.set_mana_within(unit, mana))
    }

    pub fn raise_max_hp(&mut self, unit: usize, whole: i64) -> bool {
        if !self.alive(unit) {
            return false;
        }
        let floor = (whole.clamp(0, MAX_RAISED_HP) as i32).saturating_mul(fixed::ONE);
        let (hp, max) = (self.w.hp[unit], self.w.hp_max[unit]);
        floor > max && self.w.set_health(unit, hp + (floor - max), floor)
    }

    pub fn add_stat(&mut self, unit: usize, code: usize, delta: i64) {
        if let (true, Some(delta)) = (self.known(unit) && code < STAT_COUNT, fit(delta)) {
            self.w.add_stat_bonus(unit, code, delta);
        }
    }

    pub fn apply_status(&mut self, unit: usize, status: &str, ticks: i64) {
        if let (true, Some(kind), Some(ticks)) = (self.known(unit), status_index(status), fit(ticks)) {
            self.w.grant_status(unit, kind, ticks, SLOW_NONE);
        }
    }

    pub fn apply_slow(&mut self, unit: usize, ticks: i64, multiplier: i64) {
        if let (true, Some(ticks), Some(multiplier)) = (self.known(unit), fit(ticks), fit(multiplier)) {
            self.w.grant_status(unit, SLOW, ticks, multiplier);
        }
    }

    pub fn clear_status(&mut self, unit: usize, status: &str) {
        if let (true, Some(kind)) = (self.known(unit), status_index(status)) {
            self.w.clear_status(unit, kind);
        }
    }

    pub fn clear_dots(&mut self, unit: usize) {
        if self.known(unit) {
            self.w.clear_dots(unit);
        }
    }

    pub fn clear_timed_mods(&mut self, unit: usize, buffs: i64) {
        if self.known(unit) {
            self.w.clear_timed_mods(unit, buffs != 0);
        }
    }

    pub fn set_status_flags(&mut self, status: &str, bits: i64) -> bool {
        match (status_index(status), fit(bits)) {
            (Some(kind), Some(bits)) => self.emit(Command::SetStatusFlags { kind, bits }),
            _ => false,
        }
    }

    pub fn set_stat_bounds(&mut self, code: usize, lo: i64, hi: i64) -> bool {
        point(lo, hi).is_some_and(|(lo, hi)| self.emit(Command::SetStatBounds { code, lo, hi }))
    }

    pub fn spell_damage(&mut self, source: usize, target: usize, amount: i64, dtype: i64) -> bool {
        if !self.known(source) || !self.known(target) || !(0..=MAX_DAMAGE).contains(&amount) {
            return false;
        }
        let Some(dtype) = fit(dtype).filter(|&v| (1..=3).contains(&(v & SPELL_KIND_MASK)) && spell_type_valid(v)) else { return false };
        self.w.spell_damage(source as i32, target, amount as i32, dtype)
    }

    pub fn teleport(&mut self, unit: usize, x: i64, y: i64) -> bool {
        match point(x, y) {
            Some((x, y)) if self.alive(unit) => self.emit(Command::Teleport { unit, x, y }),
            _ => false,
        }
    }

    pub fn spawn(&mut self, player: u8, kind: &str, x: i64, y: i64) -> Option<usize> {
        let kind = self.w.cat.unit_index(kind)?;
        self.spawn_kind(player, kind, x, y)
    }

    pub fn spawn_kind(&mut self, player: u8, kind: usize, x: i64, y: i64) -> Option<usize> {
        let ((x, y), kind) = (point(x, y)?, u32::try_from(kind).ok()?);
        self.note(&Command::SpawnFor { player, kind, x, y });
        self.w.spawn_for(player, kind, x, y)
    }

    pub fn spawn_neutral(&mut self, kind: &str, x: i64, y: i64, facing: Option<i64>) -> Option<usize> {
        let unit = self.spawn(NEUTRAL, kind, x, y)?;
        if let Some(heading) = facing.and_then(heading_of) {
            self.emit(Command::SetHeading { unit, heading });
        }
        Some(unit)
    }

    pub fn timed_spawn(&mut self, caster: usize, kind: usize, life: i64, x: i64, y: i64) -> Option<usize> {
        if !self.known(caster) || life < 0 {
            return None;
        }
        let (x, y) = point(x, y)?;
        self.w.timed_spawn_effect(caster, i32::try_from(kind).ok()?, fit(life)?, x, y)
    }

    pub fn spawn_image(&mut self, caster: usize, x: i64, y: i64, life: i64, out: i64, inc: i64) -> Option<usize> {
        if !self.known(caster) {
            return None;
        }
        let ((x, y), life, (out, inc)) = (point(x, y)?, fit(life)?, point(out, inc)?);
        self.note(&Command::SpawnImage { caster, x, y, life, out, inc });
        self.w.spawn_image(caster, x, y, life, out, inc)
    }

    pub fn morph(&mut self, unit: usize, kind: &str) -> bool {
        match self.w.cat.unit_index(kind) {
            Some(kind) if self.known(unit) => self.w.morph(unit, kind as u32),
            _ => false,
        }
    }

    pub fn revive_at(&mut self, unit: usize, x: i64, y: i64) -> bool {
        let Some((x, y)) = point(x, y) else { return false };
        let revived = self.known(unit) && !self.alive(unit) && self.is_attributed(unit) && self.w.revive_at_point(unit, x, y);
        if revived {
            self.end_hiding(unit);
            super::revival::returned(self, unit);
        }
        revived
    }

    pub fn hide_unit(&mut self, unit: usize) -> bool {
        let hid = self.alive(unit) && self.emit(Command::Remove { unit });
        if hid && self.r.live {
            self.r.hidden.insert(unit);
        }
        hid
    }

    pub fn end_hiding(&mut self, unit: usize) {
        self.r.hidden.remove(&unit);
    }

    pub fn is_fallen(&self, unit: usize) -> bool {
        !self.alive(unit) && !self.r.hidden.contains(&unit)
    }

    pub fn unhide_unit(&mut self, unit: usize, x: i64, y: i64) -> bool {
        match point(x, y) {
            Some((x, y)) if self.known(unit) => {
                self.end_hiding(unit);
                let back = self.emit(Command::Revive { unit, x, y });
                if back {
                    self.r.m.heroes.fallen.remove(&unit);
                }
                back
            }
            _ => false,
        }
    }

    pub fn enroll(&mut self, unit: usize, x: i64, y: i64) {
        if let (true, Some((x, y))) = (self.known(unit), point(x, y)) {
            self.w.enroll_attributed(unit, x, y);
        }
    }

    pub fn set_owner_now(&mut self, unit: usize, player: u8) -> bool {
        self.alive(unit) && player < PLAYERS && self.emit(Command::SetOwner { unit, player })
    }

    pub fn set_team(&mut self, player: u8, team: i64) {
        if let (true, Some(team)) = (player < PLAYERS, u8::try_from(team).ok().filter(|&team| team < PLAYERS)) {
            self.queue(Command::SetTeam { player, team });
        }
    }

    pub fn set_skill_rank(&mut self, unit: usize, slot: usize, rank: i64) -> Option<i64> {
        if !self.known(unit) || slot >= ABILITY_SLOTS {
            return None;
        }
        let rank = u8::try_from(rank).ok()?;
        self.note(&Command::SetSkillRank { unit, slot, rank });
        self.w.set_skill_rank(unit, slot, rank).map(i64::from)
    }

    pub fn start_cooldown(&mut self, unit: usize, slot: usize, ticks: i64) {
        if let (true, Some(ticks)) = (self.known(unit) && slot < ABILITY_SLOTS, fit(ticks.max(0))) {
            self.w.set_ability_cooldown(unit, slot, ticks);
        }
    }

    pub fn set_ability_cooldown(&mut self, unit: usize, slot: usize, ticks: i64) {
        if self.alive(unit) {
            self.emit(Command::SetAbilityCooldown { unit, slot, ticks: ticks.clamp(0, i64::from(i32::MAX)) as i32 });
        }
    }

    pub fn consume_item_charge(&mut self, unit: usize, slot: usize) -> bool {
        let held = self.known(unit) && slot < INV_SLOTS && inventory::inventory_slot(self.w, unit, slot).0 != 0;
        if held {
            self.w.consume_item_charge(unit, slot);
        }
        held
    }

    pub fn set_upgrade_bit(&mut self, unit: usize, bit: i64, on: bool) -> bool {
        match u32::try_from(bit) {
            Ok(bit) if self.known(unit) => self.emit(Command::SetUpgradeBit { unit, bit, on }),
            _ => false,
        }
    }

    pub fn apply_research(&mut self, name: &str, unit: usize) -> bool {
        self.known(unit) && self.emit(Command::ApplyResearch { name: name.to_owned(), unit })
    }

    pub fn refresh_attr_stats(&mut self, unit: usize) {
        if self.known(unit) {
            self.w.refresh_attr_stats(unit);
        }
    }

    pub fn set_healing(&mut self, unit: usize, hp_per_s: i64) {
        if let (Ok(unit), Some(hp_per_s)) = (u32::try_from(unit), fit(hp_per_s).filter(|&v| v >= 0)) {
            self.queue(Command::Healing { unit, hp_per_s });
        }
    }

    pub fn set_damage_reduction(&mut self, unit: usize, pct: i64) {
        if let (Ok(unit), Some(pct)) = (u32::try_from(unit), u8::try_from(pct).ok().filter(|&pct| i64::from(pct) <= PERCENT)) {
            self.queue(Command::Reduction { unit, pct });
        }
    }

    fn emit_for(&mut self, unit: usize, value: i64, make: impl FnOnce(i32) -> Command) {
        if let (true, Some(value)) = (self.known(unit), fit(value)) {
            self.emit(make(value));
        }
    }

    pub fn set_miss_chance(&mut self, unit: usize, chance: i64) {
        self.emit_for(unit, chance, |chance| Command::SetMissChance { unit, chance });
    }

    pub fn set_armour_scale(&mut self, unit: usize, scale: i64) {
        self.emit_for(unit, scale, |scale| Command::SetArmourScale { unit, scale });
    }

    pub fn set_damage_keep(&mut self, unit: usize, pct: i64) {
        self.emit_for(unit, pct, |pct| Command::SetDamageKeep { unit, pct });
    }

    pub fn set_magic_keep(&mut self, unit: usize, pct: i64) {
        self.emit_for(unit, pct, |pct| Command::SetMagicKeep { unit, pct });
    }

    pub fn set_response_keep(&mut self, unit: usize, pct: i64) {
        self.emit_for(unit, pct, |pct| Command::SetResponseKeep { unit, pct });
    }

    pub fn set_speed_bounds(&mut self, unit: usize, floor: i64, cap: i64) {
        if let (true, Some((floor, cap))) = (self.known(unit), point(floor, cap)) {
            self.emit(Command::SetSpeedBounds { unit, floor, cap });
        }
    }

    pub fn set_spell_block(&mut self, unit: usize, ticks: i64) {
        if let (true, Ok(ticks)) = (self.known(unit), u32::try_from(ticks)) {
            self.emit(Command::SetSpellBlock { unit, ticks });
        }
    }

    pub fn take_blocks(&mut self) -> Vec<BlockRow> {
        self.note(&Command::TakeBlocks {});
        let blocks = self.w.take_blocks();
        let named = |index: usize| self.w.cat.abilities.get(index).map_or_else(String::new, |def| self.w.cat.name(def.name).to_owned());
        blocks.into_iter().map(|(target, caster, index)| BlockRow { target, caster, ability: named(index) }).collect()
    }

    pub fn set_flying(&mut self, unit: usize, on: bool) {
        if self.known(unit) {
            self.emit(Command::SetFlying { unit, on });
        }
    }

    pub fn set_hold_fire(&mut self, unit: usize, on: bool) -> bool {
        self.known(unit) && self.emit(Command::SetHoldFire { unit, on })
    }

    pub fn set_strike_on_move(&mut self, unit: usize, on: bool) -> bool {
        self.known(unit) && self.emit(Command::SetStrikeOnMove { unit, on })
    }

    pub fn set_attack_hold(&mut self, unit: usize, hold: bool) {
        self.queue(Command::SetHoldOverride { unit, hold: Some(hold) });
    }

    pub fn set_base_period(&mut self, unit: usize, ticks: i64) -> i64 {
        let before = self.value_of(&self.w.period, unit);
        if let (true, Some(ticks)) = (self.alive(unit), fit(ticks)) {
            self.emit(Command::SetBasePeriod { unit, ticks });
        }
        before
    }

    pub fn set_turn_rate(&mut self, unit: usize, deg: i64) -> bool {
        match fit(deg) {
            Some(deg) if self.known(unit) => self.emit(Command::SetTurnRate { unit, deg }),
            _ => false,
        }
    }

    pub fn set_unit_scale(&mut self, unit: usize, percent: i64) {
        if let (true, Some(percent)) = (self.known(unit), u16::try_from(percent).ok().filter(|&p| i64::from(p) <= MAX_UNIT_SCALE)) {
            self.queue(Command::SetUnitScale { unit, percent });
        }
    }

    pub fn set_aggro(&mut self, unit: usize, target: usize, hold: i64) {
        if self.known(unit) && self.known(target) {
            self.emit(Command::SetAggro { unit, target, hold: u32::try_from(hold).unwrap_or(0) });
        }
    }

    pub fn chase_set(&mut self, unit: usize, target: i64, kind: i64, x: i64, y: i64) {
        let target = if target < 0 { Some(-1) } else { fit(target).filter(|&t| self.known(t as usize)) };
        if let (true, Some(target), Ok(kind), Some((x, y))) = (self.known(unit), target, u8::try_from(kind), point(x, y)) {
            self.emit(Command::ChaseSet { unit, target, kind, x, y });
        }
    }

    pub fn set_xp_rate(&mut self, player: u8, percent: i64) {
        if let (true, Ok(percent)) = (player < PLAYERS, u16::try_from(percent)) {
            self.queue(Command::SetXpRate { player: usize::from(player), percent });
        }
    }

    pub fn set_clock(&mut self, night: bool, phase: i64, day: i64, night_len: i64) {
        if let (Ok(phase), Ok(day), Ok(night_len)) = (u32::try_from(phase), u32::try_from(day), u32::try_from(night_len)) {
            self.emit(Command::SetClock { night, cycle: [phase, day, night_len] });
        }
    }

    pub fn issue_order(&mut self, unit: usize, kind: u8, x: i64, y: i64) -> bool {
        match point(x, y) {
            Some((x, y)) if self.known(unit) => self.emit(Command::Kind { unit, kind, x, y }),
            _ => false,
        }
    }

    pub fn queue_order(&mut self, unit: usize, kind: u8, x: i64, y: i64, target: i64) -> bool {
        match (point(x, y), fit(target)) {
            (Some((x, y)), Some(target)) if self.known(unit) => self.w.queue_order(unit, kind, x, y, target).is_ok(),
            _ => false,
        }
    }

    pub fn queue_clear(&mut self, unit: usize) -> bool {
        self.known(unit) && self.w.queue_clear(unit)
    }

    pub fn attack_move(&mut self, unit: usize, x: i64, y: i64) {
        if let (true, Some((x, y))) = (self.alive(unit), point(x, y)) {
            self.queue(Command::AttackMove { unit: unit as u32, x, y });
        }
    }

    pub fn join_spawn_group(&mut self, unit: usize) -> bool {
        self.known(unit) && self.emit(Command::JoinSpawnGroup { unit })
    }

    pub fn take_recent_hitters(&mut self, unit: usize, window: i64) -> Vec<usize> {
        u32::try_from(window).map_or_else(|_| Vec::new(), |window| self.w.take_recent_hitters(unit, window))
    }

    pub fn add_kill(&mut self, unit: usize, n: i64) {
        if let (true, Ok(n)) = (self.known(unit), u32::try_from(n)) {
            self.w.add_kill(unit, n);
        }
    }

    pub fn add_credit(&mut self, unit: usize, n: i64) {
        if let (true, Ok(n)) = (self.known(unit), u32::try_from(n)) {
            self.w.add_credit(unit, n);
        }
    }

    pub fn tree_add(&mut self, cx: i64, cy: i64, w: i64, h: i64, prop: i64) -> Option<u32> {
        let ((x0, y0), (w, h), prop) = (point(cx, cy)?, point(w, h)?, fit(prop)?);
        self.note(&Command::TreeAdd { x0, y0, w, h, prop });
        self.w.add_tree(x0, y0, w, h, prop).ok()
    }

    pub fn tree_kill(&mut self, id: u32, seconds: f64) -> bool {
        self.emit(Command::TreeKill { id, ticks: ticks_of(seconds) })
    }

    pub fn blocker_add(&mut self, cx: i64, cy: i64, w: i64, h: i64, seconds: f64) -> Option<u32> {
        let ((x0, y0), (w, h), ticks) = (point(cx, cy)?, point(w, h)?, ticks_of(seconds));
        self.note(&Command::BlockerAdd { x0, y0, w, h, ticks });
        self.w.add_blocker(x0, y0, w, h, ticks).ok()
    }

    pub fn blocker_remove(&mut self, id: u32) -> bool {
        self.emit(Command::RemoveBlocker { id })
    }

    pub fn set_move_tree_rule(&mut self, half: i64, seconds: f64) {
        if let Some(half) = fit(half) {
            self.emit(Command::SetMoveTreeRule { half, ticks: ticks_of(seconds) });
        }
    }

    pub fn set_tree_guard(&mut self, radius: i64) {
        if let Some(radius) = fit(radius) {
            self.emit(Command::SetTreeGuard { radius });
        }
    }

    pub fn random(&mut self, n: i64) -> i64 {
        if n < 1 {
            return 0;
        }
        self.note(&Command::RandomBits {});
        let bits = self.w.random_bits();
        ((u128::from(bits) * n as u128) >> RANDOM_BITS) as i64
    }

    pub fn declare(&mut self, side: u8) {
        if side < PLAYERS {
            self.emit(Command::DeclareSide { side });
        }
    }

    pub fn timer(&mut self, name: &str, delay_s: f64, repeat_s: Option<f64>, action: fn(&mut Game)) {
        let clock = if self.r.loading { 0 } else { self.ticks() };
        self.r.timers.set(name, clock, i64::from(ticks_of(delay_s)), repeat_s.map(|s| i64::from(ticks_of(s))), action);
    }

    pub fn cancel_timer(&mut self, name: &str) {
        self.r.timers.cancel(name);
    }

    pub fn cmd_order(&mut self, unit: usize, x: i64, y: i64) {
        if let (true, Some((x, y))) = (self.alive(unit), point(x, y)) {
            self.queue(Command::Order { unit, x, y });
        }
    }

    pub fn cmd_hold(&mut self, unit: usize) {
        if self.alive(unit) {
            self.queue(Command::Hold { unit });
        }
    }

    pub fn cmd_follow(&mut self, unit: usize, target: usize) {
        if self.alive(unit) && self.alive(target) {
            self.queue(Command::Follow { unit, target });
        }
    }

    pub fn cmd_attack(&mut self, unit: usize, target: usize) {
        if self.alive(unit) && self.alive(target) {
            self.queue(Command::Attack { unit, target });
        }
    }

    pub fn cmd_cast(&mut self, unit: usize, slot: usize, target: Option<usize>, x: i64, y: i64) {
        if let (true, Some(target), Some((x, y))) = (self.alive(unit) && slot < ABILITY_SLOTS, target_id(target), point(x, y)) {
            self.queue(Command::Cast { unit, slot, target, x, y });
        }
    }

    pub fn cmd_use_item(&mut self, unit: usize, slot: usize, target: Option<usize>, x: i64, y: i64) {
        if let (true, Some(target), Some((x, y))) = (self.alive(unit) && slot < INV_SLOTS, target_id(target), point(x, y)) {
            self.queue(Command::UseItem { unit, slot, target, x, y });
        }
    }

    pub fn cmd_buy(&mut self, unit: usize, item: &str) {
        if let (true, Some(item)) = (self.alive(unit), self.w.cat.item_index(item)) {
            self.queue(Command::Buy { unit, item });
        }
    }

    pub fn cmd_sell(&mut self, unit: usize, slot: usize) {
        if self.alive(unit) && slot < INV_SLOTS {
            self.queue(Command::Sell { unit, slot });
        }
    }

    pub fn cmd_skill_up(&mut self, unit: usize, slot: usize) {
        if self.alive(unit) && slot < ABILITY_SLOTS {
            self.queue(Command::SkillUp { unit, slot });
        }
    }

    pub fn cmd_unstash(&mut self, unit: usize, slot: usize) {
        if self.alive(unit) && slot < STASH_SLOTS {
            self.queue(Command::Unstash { unit, slot });
        }
    }

    pub fn cmd_stash_item(&mut self, unit: usize, slot: usize) {
        if self.alive(unit) && slot < INV_SLOTS {
            self.queue(Command::StashItem { unit, slot });
        }
    }

    pub fn cmd_pack_stash(&mut self, unit: usize) {
        if self.alive(unit) {
            self.queue(Command::PackStash { unit });
        }
    }

    pub fn cmd_move_item(&mut self, unit: usize, from: usize, to: usize) {
        if self.alive(unit) && from < INV_SLOTS && to < INV_SLOTS {
            self.queue(Command::MoveItem { unit, from, to });
        }
    }

    fn item_and_count(&self, item: &str, count: i64) -> Option<(usize, u32)> {
        Some((self.w.cat.item_index(item)?, u32::try_from(count).ok().filter(|&count| count > 0)?))
    }

    pub fn cmd_give_item(&mut self, unit: usize, item: &str, count: i64) {
        if let (true, Some((item, count))) = (self.alive(unit), self.item_and_count(item, count)) {
            self.queue(Command::GiveItem { unit, item, count });
        }
    }

    pub fn cmd_replace_item(&mut self, unit: usize, slot: usize, item: &str, count: i64) {
        if let (true, Some((item, count))) = (self.alive(unit) && slot < INV_SLOTS, self.item_and_count(item, count)) {
            self.queue(Command::ReplaceItem { unit, slot, item, count });
        }
    }

    pub fn cmd_set_item_charges(&mut self, unit: usize, slot: usize, count: i64) {
        if let (true, Ok(count)) = (self.alive(unit) && slot < INV_SLOTS, u32::try_from(count)) {
            self.queue(Command::SetItemCharges { unit, slot, count });
        }
    }

    pub fn cmd_set_item_owner(&mut self, unit: usize, slot: usize, player: u8) {
        if self.alive(unit) && slot < INV_SLOTS && player < PLAYERS {
            self.queue(Command::SetItemOwner { unit, slot, player: usize::from(player) });
        }
    }

    pub fn cmd_drop_ground(&mut self, item: &str, count: i64, x: i64, y: i64) {
        if let (Some((item, count)), Some((x, y))) = (self.item_and_count(item, count), point(x, y)) {
            self.queue(Command::DropGround { item, count, x, y });
        }
    }

    pub fn cmd_drop_item(&mut self, unit: usize, slot: usize, x: i64, y: i64) {
        if let (true, Some((x, y))) = (self.alive(unit) && slot < INV_SLOTS, point(x, y)) {
            self.queue(Command::DropUnitItem { unit, slot, x, y });
        }
    }

    pub fn cmd_pickup_item(&mut self, unit: usize, id: u32) {
        if self.alive(unit) {
            self.queue(Command::PickupGround { unit, id });
        }
    }

    pub fn cmd_remove_ground(&mut self, id: u32) {
        self.queue(Command::RemoveGround { id });
    }

    pub fn cmd_add_gold(&mut self, player: u8, amount: i64) {
        if let (true, Some(amount)) = (player < PLAYERS, fit(amount)) {
            self.queue(Command::AddGold { player, amount });
        }
    }

    pub fn cmd_add_unit_gold(&mut self, unit: usize, amount: i64) {
        if let (true, Some(amount)) = (self.alive(unit), fit(amount)) {
            self.queue(Command::AddUnitGold { unit, amount });
        }
    }

    pub fn cmd_add_xp(&mut self, unit: usize, amount: i64) {
        if let (true, Ok(amount)) = (self.alive(unit), u32::try_from(amount)) {
            self.queue(Command::AddXp { unit, amount });
        }
    }

    pub fn cmd_add_stat(&mut self, unit: usize, code: usize, delta: i64) {
        if let (true, Some(delta)) = (self.alive(unit), fit(delta)) {
            self.queue(Command::AddStat { unit, code, delta });
        }
    }

    pub fn cmd_timed_stat(&mut self, unit: usize, code: usize, delta: i64, ticks: i64) {
        if let (true, Some(delta), Some(ticks)) = (self.alive(unit), fit(delta), fit(ticks).filter(|&ticks| ticks > 0)) {
            self.queue(Command::TimedStat { unit, code, delta, ticks, key: PACK_TIMED_STAT_KEY });
        }
    }

    pub fn cmd_spawn(&mut self, kind: &str, x: i64, y: i64, owner: u8) {
        if let (Some(index), Some((x, y))) = (self.w.cat.unit_index(kind), point(x, y)) {
            self.queue(Command::Spawn { handle: 0, index: index as u32, x, y, owner, route: 0 });
        }
    }

    pub fn cmd_remove(&mut self, unit: usize) {
        if self.alive(unit) {
            self.queue(Command::Remove { unit });
        }
    }

    pub fn cmd_set_owner(&mut self, unit: usize, player: u8) {
        if self.alive(unit) && player < PLAYERS {
            self.queue(Command::SetOwner { unit, player });
        }
    }

    pub fn cmd_set_respawn(&mut self, unit: usize, delay_s: Option<i64>) {
        let delay_s = match delay_s.map(u32::try_from) {
            None => None,
            Some(Ok(delay_s)) => Some(delay_s),
            Some(Err(_)) => return,
        };
        if self.known(unit) {
            self.queue(Command::SetRespawnDelay { unit, delay_s });
        }
    }

    pub fn cmd_respawn_as(&mut self, unit: usize, kind: &str, facing: Option<i64>) {
        if let (true, Some(kind)) = (self.known(unit), self.w.cat.unit_index(kind)) {
            self.queue(Command::RespawnAs { unit, kind: kind as u32, heading: facing.and_then(heading_of) });
        }
    }

    pub fn cmd_set_home(&mut self, unit: usize, x: i64, y: i64) {
        if let (true, Some((x, y))) = (self.known(unit), point(x, y)) {
            self.queue(Command::SetHome { unit, x, y });
        }
    }

    pub fn cmd_strike(&mut self, unit: usize, target: usize) {
        if let Ok(target) = i32::try_from(target) {
            self.queue(Command::SetStrike { unit, target });
        }
    }

    pub fn cmd_save_order(&mut self, unit: usize, x: i64, y: i64) {
        if let (true, Some((x, y))) = (self.alive(unit), point(x, y)) {
            self.queue(Command::SaveOrder { unit, x, y });
        }
    }

    pub fn cmd_restore_order(&mut self, unit: usize) {
        if self.alive(unit) {
            self.queue(Command::RestoreOrder { unit });
        }
    }

    pub fn message(&mut self, to: Option<u8>, text: &str, seconds: f64) {
        self.r.out.push(Out::Message { to, text: text.to_owned(), seconds });
    }

    pub fn sound(&mut self, name: &str, to: Option<u8>) {
        self.r.out.push(Out::Sound { to, name: name.to_owned(), at: None });
    }

    pub fn sound_from(&mut self, unit: usize, name: &str, to: Option<u8>) {
        let at = Some(self.position(unit));
        self.r.out.push(Out::Sound { to, name: name.to_owned(), at });
    }

    pub fn effect(&mut self, fx: Fx) {
        self.r.out.push(Out::Effect(fx));
    }

    pub fn ui_event(&mut self, name: &str, player: Option<u8>, x: i64, y: i64, text: &str) {
        self.r.out.push(Out::Event { name: name.to_owned(), player, x, y, text: text.to_owned() });
    }

    pub fn camera(&mut self, player: u8, x: i64, y: i64, zoom: f64, seconds: f64) {
        self.r.out.push(Out::Camera { player, x, y, zoom, seconds });
    }
}
