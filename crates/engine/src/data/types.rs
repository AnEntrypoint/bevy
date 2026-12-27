use super::super::fixed;
use super::super::inventory::{ITEM_COMPONENTS, ITEM_STAT_COUNT};
pub const NO_INDEX: u16 = u16::MAX;
pub const FILTER_AIR: u32 = 1 << 1;
pub const FILTER_STRUCTURE: u32 = 1 << 6;
pub const FILTER_WORKER: u32 = 1 << 9;
pub const CELL_MILLI: i32 = 1000;
pub const XP_CURVE_LEN: usize = 24;
pub const SKILL_RANKS: usize = 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct Name {
    pub offset: u32,
    pub len: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Effect {
    pub kind: u16,
    pub p0: i32,
    pub p1: i32,
    pub p2: i32,
    pub p3: i32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skill {
    pub ultimate: bool,
    pub max_rank: u8,
    pub gates: [i32; SKILL_RANKS],
    pub damage: [i32; SKILL_RANKS],
    pub cooldown: [i32; SKILL_RANKS],
    pub energy: [i32; SKILL_RANKS],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Ability {
    pub name: Name,
    pub flags: u16,
    pub cooldown: i32,
    pub energy: i32,
    pub target: u8,
    pub effect_count: u8,
    pub effect_first: u32,
    pub projectile_speed: i32,
    pub initial_cooldown: i32,
    pub filter: u16,
    pub skill: Option<Skill>,
}

impl Ability {
    pub fn is_projectile(&self) -> bool {
        self.flags & 1 != 0
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Unit {
    pub name: Name,
    pub model: Name,
    pub flags: u16,
    pub health: i32,
    pub speed: i32,
    pub radius: i32,
    pub resource_a: i32,
    pub gas: i32,
    pub build_ticks: i32,
    pub abil_first: u32,
    pub abil_count: u16,
    pub capacity: u16,
    pub filter: u32,
    pub shield: i32,
    pub armor: i32,
    pub weapon_damage: i32,
    pub weapon_range: i32,
    pub weapon_period: i32,
    pub sight: i32,
    pub product: u16,
    pub response: u8,
    pub resource_kind: u8,
    pub harvest_amount: i32,
}

impl Unit {
    pub fn has_weapon(&self) -> bool {
        self.flags & 1 != 0
    }

    pub fn is_air(&self) -> bool {
        self.filter & FILTER_AIR != 0
    }

    pub fn is_worker(&self) -> bool {
        self.filter & FILTER_WORKER != 0
    }

    pub fn is_structure(&self) -> bool {
        self.filter & FILTER_STRUCTURE != 0
    }

    pub fn product_index(&self) -> Option<usize> {
        if self.product == NO_INDEX {
            None
        } else {
            Some(self.product as usize)
        }
    }
}

pub const FULL_CIRCLE_DEG: u16 = 360;
pub const DEFAULT_FACING_DEG: u16 = 270;

#[derive(Clone, Copy, Debug, Default)]
pub struct Placement {
    pub unit: usize,
    pub player: u8,
    pub x: i32,
    pub y: i32,
    pub facing: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Behaviour {
    pub name: Name,
    pub trigger: u8,
    pub action: u8,
    pub param: i32,
    pub ability: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Idle,
    Attacked,
    Spawned,
    AbilityReady,
    Destroyed,
}

impl Trigger {
    pub fn from_code(code: u8) -> Option<Trigger> {
        match code {
            0 => Some(Trigger::Idle),
            1 => Some(Trigger::Attacked),
            2 => Some(Trigger::Spawned),
            3 => Some(Trigger::AbilityReady),
            4 => Some(Trigger::Destroyed),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Trigger::Idle => "idle",
            Trigger::Attacked => "attacked",
            Trigger::Spawned => "spawned",
            Trigger::AbilityReady => "ability_ready",
            Trigger::Destroyed => "destroyed",
        }
    }
}

impl Behaviour {
    pub fn trigger_kind(&self) -> Option<Trigger> {
        Trigger::from_code(self.trigger)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Regen {
    pub shield_per_tick: i32,
    pub delay: i32,
    pub hp_per_tick: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Start {
    pub player: u8,
    pub team: u8,
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tune {
    pub structure_scan_cells: u8,
    pub teleport_ring_points: u8,
    pub teleport_ring_steps: u8,
    pub best_only: u64,
    pub xp_curve: Vec<u32>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Econ {
    pub workers_per_mineral: u8,
    pub workers_per_extractor: u8,
    pub patches_per_base: u8,
    pub extractors_per_base: u8,
    pub gas_per_trip: i32,
    pub opening_resource_a: i32,
    pub opening_gas: i32,
    pub opening_workers: u16,
    pub capacity_base: u16,
    pub capacity_max: u16,
    pub resource_a_per_patch: i32,
    pub gas_per_geyser: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct UnitExt {
    pub capacity_provided: u16,
    pub transport: u16,
    pub size: u8,
    pub damage_type: u8,
    pub cloak: u8,
    pub detector_radius: i32,
    pub miss_chance: i32,
    pub burrow_ticks: i32,
    pub rally_x: i32,
    pub rally_y: i32,
    pub bounty: i32,
    pub deny_pct: u8,
    pub deny_xp_pct: u8,
    pub player_controlled: bool,
    pub melee: bool,
    pub form: bool,
    pub xp_bounty: i32,
    pub assist_radius: i32,
    pub acquire: u32,
    pub night_sight: i32,
    pub attack_point: u16,
    pub missile_speed: u16,
    pub bounty_min: i32,
    pub bounty_max: i32,
    pub attack_backswing: u16,
    pub missile_homing: bool,
    pub missile_arc: u8,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Channel {
    pub channelled: bool,
    pub duration: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Research {
    pub name: Name,
    pub building: u16,
    pub time: i32,
    pub resource_a: i32,
    pub gas: i32,
    pub effect: u32,
    pub applies_mask: u32,
    pub to_new: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Prereq {
    pub target_kind: u8,
    pub requirement_kind: u8,
    pub target: u16,
    pub requirement: u16,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DamageFactor {
    pub damage_type: u8,
    pub size: u8,
    pub factor: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Prop {
    pub id: u32,
    pub kind: u16,
    pub x: i32,
    pub y: i32,
    pub rotation: i32,
    pub scale: i32,
}

pub fn cell_of(world: i32) -> i32 {
    fixed::to_int(world)
}

#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub name: Name,
    pub cost: i32,
    pub stats: [i32; ITEM_STAT_COUNT],
    pub ability: u16,
    pub aura: u16,
    pub components: [u16; ITEM_COMPONENTS],
    pub flags: u16,
    pub tier: u8,
    pub tags: u8,
    pub charges: u16,
    pub stack_max: u16,
    pub stock_max: u8,
    pub stock_initial: u8,
    pub stock_time_s: u16,
    pub stock_start_s: u16,
}

impl Default for Item {
    fn default() -> Self {
        Item {
            name: Name::default(),
            cost: 0,
            stats: [0; ITEM_STAT_COUNT],
            ability: 0,
            aura: NO_INDEX,
            components: [0; ITEM_COMPONENTS],
            flags: 0,
            tier: 0,
            tags: 0,
            charges: 0,
            stack_max: 0,
            stock_max: 0,
            stock_initial: 0,
            stock_time_s: 0,
            stock_start_s: 0,
        }
    }
}

pub const TRIGGER_IDLE: u8 = 0;
pub const TRIGGER_ATTACKED: u8 = 1;
pub const TRIGGER_SPAWNED: u8 = 2;
pub const TRIGGER_ABILITY_READY: u8 = 3;
pub const TRIGGER_DESTROYED: u8 = 4;
pub const ACTION_USE_ABILITY: u8 = 1;
